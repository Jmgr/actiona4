use std::{mem, rc::Rc};

use color_eyre::Result;
use gpui_kit::AsyncWindowContext;
use x11rb::{
    properties::{WmSizeHints, WmSizeHintsSpecification},
    protocol::xproto::{
        Atom, AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask,
        MapState,
    },
    rust_connection::RustConnection,
};

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        frame_extents: b"_NET_FRAME_EXTENTS" as &[u8],
        state: b"_NET_WM_STATE",
        maximized_horizontal: b"_NET_WM_STATE_MAXIMIZED_HORZ",
        maximized_vertical: b"_NET_WM_STATE_MAXIMIZED_VERT",
        fullscreen: b"_NET_WM_STATE_FULLSCREEN",
    }
}

pub struct Window {
    connection: RustConnection,
    id: u32,
    root: u32,
    atoms: Atoms,
}

impl Window {
    pub fn connect(id: u32) -> Result<Self> {
        let (connection, _) = x11rb::connect(None)?;
        let atoms = Atoms::new(&connection)?;
        let root = connection.get_geometry(id)?.reply()?.root;
        let atoms = atoms.reply()?;
        Ok(Self {
            connection,
            id,
            root,
            atoms,
        })
    }

    pub fn move_to(&self, x: i32, y: i32) -> Result<()> {
        let request = self.move_request(x, y)?;
        self.move_frame(&request)
    }

    fn move_frame(&self, request: &ConfigureWindowAux) -> Result<()> {
        self.connection
            .configure_window(self.id, request)?
            .check()?;
        Ok(())
    }

    fn move_request(&self, x: i32, y: i32) -> Result<ConfigureWindowAux> {
        // Read the decorations while the window manager still owns the frame.
        let reply = self
            .connection
            .get_property(
                false,
                self.id,
                self.atoms.frame_extents,
                AtomEnum::CARDINAL,
                0,
                4,
            )?
            .reply()?;
        frame_position(x, y, reply.value32().into_iter().flatten())
    }

    fn origin(&self) -> Result<(i32, i32)> {
        let origin = self
            .connection
            .translate_coordinates(self.id, self.root, 0, 0)?
            .reply()?;
        Ok((origin.dst_x.into(), origin.dst_y.into()))
    }

    fn apply_states(&self, states: &[Atom]) -> Result<()> {
        // _NET_WM_STATE_ADD takes up to two properties per message.
        for pair in states.chunks(2) {
            let data = [1, pair[0], pair.get(1).copied().unwrap_or_default(), 1, 0];
            self.connection
                .send_event(
                    false,
                    self.root,
                    EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                    ClientMessageEvent::new(32, self.id, self.atoms.state, data),
                )?
                .check()?;
        }
        Ok(())
    }

    pub fn hide(self, cx: AsyncWindowContext) -> Result<Option<Hidden>> {
        let attributes = self.connection.get_window_attributes(self.id)?.reply()?;
        if attributes.map_state != MapState::VIEWABLE {
            return Ok(None);
        }

        // Unmapping withdraws the window. Save its frame origin in root
        // pixels and its placement before the window manager discards them.
        let atoms = &self.atoms;
        let state = self.connection.get_property(
            false,
            self.id,
            atoms.state,
            AtomEnum::ATOM,
            0,
            u32::MAX,
        )?;
        let (x, y) = self.origin()?;
        let position = self.move_request(x, y)?;
        let state = state.reply()?;
        let placement = [
            atoms.maximized_horizontal,
            atoms.maximized_vertical,
            atoms.fullscreen,
        ];
        let states = state
            .value32()
            .into_iter()
            .flatten()
            .filter(|atom| placement.contains(atom))
            .collect();

        // Round trip before capture, also releasing the implicit button grab.
        self.connection.unmap_window(self.id)?.check()?;
        Ok(Some(Hidden {
            cx,
            window: Rc::new(self),
            position,
            states,
        }))
    }
}

// With GPUI's default north-west gravity, ConfigureWindow positions the
// outer frame. _NET_FRAME_EXTENTS lists left, right, top and bottom.
// Mutter can apply the zero size fields in a position-only
// _NET_MOVERESIZE_WINDOW message. Omit those fields entirely.
fn frame_position(
    x: i32,
    y: i32,
    mut extents: impl Iterator<Item = u32>,
) -> Result<ConfigureWindowAux> {
    let left = i32::try_from(extents.next().unwrap_or_default())?;
    let top = i32::try_from(extents.nth(1).unwrap_or_default())?;
    Ok(ConfigureWindowAux::new()
        .x(x.saturating_sub(left))
        .y(y.saturating_sub(top)))
}

pub struct Hidden {
    cx: AsyncWindowContext,
    window: Rc<Window>,
    position: ConfigureWindowAux,
    states: Vec<Atom>,
}

impl Hidden {
    fn restore(&mut self) -> Result<()> {
        let window = &self.window;
        let connection = &window.connection;
        if !self.states.is_empty()
            && let Err(error) = self.keep_normal_position()
        {
            eprintln!("Failed to restore position hints ({error})");
        }
        connection.map_window(window.id)?.check()?;
        if self.states.is_empty() {
            return window.move_frame(&self.position);
        }
        // Mutter can discard state requests sent before it manages the
        // remapped window. Reapply them on its first frame.
        let window = Rc::clone(window);
        let states = mem::take(&mut self.states);
        self.cx
            .spawn(async move |cx| {
                cx.on_next_frame(move |_, _| {
                    if let Err(error) = window.apply_states(&states) {
                        eprintln!("Failed to restore window state ({error})");
                    }
                });
            })
            .detach();
        Ok(())
    }

    fn keep_normal_position(&self) -> Result<()> {
        let window = &self.window;
        let connection = &window.connection;
        // Openbox restores normal bounds on withdrawal. Keep that position
        // for when the user unmaximizes the editor.
        let mut hints = WmSizeHints::get_normal_hints(connection, window.id)?
            .reply()?
            .unwrap_or_default();
        let (x, y) = window.origin()?;
        hints.position = Some((WmSizeHintsSpecification::UserSpecified, x, y));
        hints.set_normal_hints(connection, window.id)?.check()?;
        Ok(())
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        if let Err(error) = self.restore() {
            eprintln!("Failed to restore window after position picking ({error})");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::frame_position;

    #[test]
    fn restoring_a_position_never_requests_a_resize() {
        let request = frame_position(89, 93, [0, 0, 37, 0].into_iter()).unwrap();
        assert_eq!((request.x, request.y), (Some(89), Some(56)));
        assert_eq!((request.width, request.height), (None, None));

        let request = frame_position(-614, 78, [1, 1, 22, 5].into_iter()).unwrap();
        assert_eq!((request.x, request.y), (Some(-615), Some(56)));

        let request = frame_position(20, 40, [].into_iter()).unwrap();
        assert_eq!((request.x, request.y), (Some(20), Some(40)));
    }
}

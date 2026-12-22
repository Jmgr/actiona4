use std::time::Duration;

use color_eyre::{Result, eyre::OptionExt};
use tokio::{
    select,
    time::{MissedTickBehavior, interval},
};
use tokio_util::sync::CancellationToken;
use types::{Point, point};
use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        xproto::{ConnectionExt, EventMask, GrabMode, GrabStatus, KeyButMask, ModMask},
    },
    rust_connection::RustConnection,
};

mod lens;

use self::lens::Lens;
use super::Sample;

const XC_CROSSHAIR: u16 = 34;

pub async fn pick(stop: &CancellationToken) -> Result<Option<Point>> {
    let (pointer, initial) = Pointer::start()?;
    let mut position = match initial {
        Sample::Cancelled => return Ok(None),
        Sample::Released(point) => return Ok(Some(point)),
        Sample::Held(point) => point,
    };
    let mut lens = Lens::new(&pointer.connection, pointer.screen)?;
    let mut input = interval(Duration::from_millis(5));
    let mut refresh = interval(Duration::from_millis(16));
    input.set_missed_tick_behavior(MissedTickBehavior::Skip);
    refresh.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        select! {
            biased;
            () = stop.cancelled() => return Ok(None),
            _ = input.tick() => match pointer.sample()? {
                Sample::Held(point) => position = point,
                Sample::Released(point) => return Ok(Some(point)),
                Sample::Cancelled => return Ok(None),
            },
            _ = refresh.tick() => lens.draw(position)?,
        }
    }
}

// Closing this dedicated connection releases both grabs, including on error.
struct Pointer {
    screen: usize,
    connection: RustConnection,
    root: u32,
    escape: u8,
}

impl Pointer {
    fn start() -> Result<(Self, Sample)> {
        let (connection, screen) = x11rb::connect(None)?;
        let setup = connection.setup();
        let root = setup.roots[screen].root;
        let mapping = connection
            .get_keyboard_mapping(setup.min_keycode, setup.max_keycode - setup.min_keycode + 1)?
            .reply()?;
        let escape = mapping
            .keysyms
            .chunks(usize::from(mapping.keysyms_per_keycode))
            .position(|keys| keys.contains(&0xff1b))
            .ok_or_eyre("Escape key not mapped")?;
        let escape = setup.min_keycode + u8::try_from(escape)?;
        // Leave all other keys, including the emergency stop shortcut, alone.
        let _ = connection
            .grab_key(
                false,
                root,
                ModMask::default(),
                escape,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )?
            .check();
        // The server draws the target as soon as the grab succeeds. The cursor
        // is separate from the desktop pixels read by the magnifier.
        let font = connection.generate_id()?;
        connection.open_font(font, b"cursor")?;
        let cursor = connection.generate_id()?;
        connection
            .create_glyph_cursor(
                cursor,
                font,
                font,
                XC_CROSSHAIR,
                XC_CROSSHAIR + 1,
                0,
                0,
                0,
                u16::MAX,
                u16::MAX,
                u16::MAX,
            )?
            .check()?;
        let grab = connection
            .grab_pointer(
                false,
                root,
                EventMask::BUTTON_RELEASE,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
                x11rb::NONE,
                cursor,
                x11rb::CURRENT_TIME,
            )?
            .reply()?;
        let pointer = Self {
            screen,
            connection,
            root,
            escape,
        };
        if grab.status != GrabStatus::SUCCESS {
            return Ok((pointer, Sample::Cancelled));
        }
        let initial = pointer.sample()?;
        Ok((pointer, initial))
    }

    fn sample(&self) -> Result<Sample> {
        // A passive Escape grab may be unavailable or masked by Num Lock.
        let keys = self.connection.query_keymap()?;
        let state = self.connection.query_pointer(self.root)?.reply()?;
        let keys = keys.reply()?.keys;
        if keys[usize::from(self.escape / 8)] & (1 << (self.escape % 8)) != 0 {
            return Ok(Sample::Cancelled);
        }
        while let Some(event) = self.connection.poll_for_event()? {
            match event {
                Event::KeyPress(key) if key.detail == self.escape => {
                    return Ok(Sample::Cancelled);
                }
                Event::ButtonRelease(button) if button.detail == 1 => {
                    return Ok(Sample::Released(point(button.root_x, button.root_y)));
                }
                _ => {}
            }
        }
        if !state.same_screen {
            return Ok(Sample::Cancelled);
        }
        let position = point(state.root_x, state.root_y);
        Ok(if state.mask.contains(KeyButMask::BUTTON1) {
            Sample::Held(position)
        } else {
            // Release preceded acquisition of the grab.
            Sample::Released(position)
        })
    }
}

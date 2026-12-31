use gpui_kit::{
    App, Div, Pixels, SharedString, Size, Styled as _, TextStyle, WindowTextSystem,
    base::StyledExt as _, component::ActiveTheme as _, div, px, size,
};

pub const BUTTON_WIDTH: Pixels = px(84.);
pub const BODY_PADDING: Pixels = px(18.);
const FOOTER_HEIGHT: Pixels = px(56.);

#[derive(Clone, Copy)]
pub struct Layout {
    pub initial: Size<Pixels>,
    pub minimum: Size<Pixels>,
    pub resizable: bool,
}

impl Layout {
    pub fn new(content: Size<Pixels>, min_width: Pixels, cx: &App) -> Self {
        let minimum = size(min_width, px(128.));
        let available = cx
            .primary_display()
            .map_or(size(px(1024.), px(768.)), |display| {
                display.visible_bounds().size
            });
        let width = content
            .width
            .clamp(min_width, (available.width * 0.8).max(min_width));
        let desired_height = content.height + BODY_PADDING * 2. + FOOTER_HEIGHT;
        let height = desired_height.clamp(
            minimum.height,
            (available.height * 0.75).max(minimum.height),
        );
        Self {
            initial: size(width.ceil(), height.ceil()),
            minimum,
            resizable: content.width > width || desired_height > height,
        }
    }
}

pub fn surface(cx: &App) -> gpui_kit::Hsla {
    if cx.theme().is_dark() {
        cx.theme().muted
    } else {
        cx.theme().background
    }
}

pub fn footer(cx: &App) -> Div {
    div()
        .h_flex()
        .flex_none()
        .items_center()
        .justify_end()
        .gap_2()
        .h(FOOTER_HEIGHT)
        .px(px(14.))
        .border_t_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background.blend(cx.theme().muted.opacity(0.55)))
}

/// Measure before opening so the window is centered at its final size.
pub struct Measure {
    system: WindowTextSystem,
    style: TextStyle,
}

impl Measure {
    pub fn new(family: SharedString, cx: &App) -> Self {
        Self {
            system: WindowTextSystem::new(cx.text_system().clone()),
            style: TextStyle {
                font_family: family,
                ..Default::default()
            },
        }
    }

    pub fn text(&self, value: &str, width: Pixels) -> Size<Pixels> {
        let mut extent = size(px(0.), px(0.));
        let run = self.style.to_run(value.len());
        if let Ok(lines) = self.system.shape_text(
            value.to_owned().into(),
            px(15.),
            &[run],
            Some(width),
            Some(40),
        ) {
            for line in lines {
                extent.width = extent.width.max(line.width());
                extent.height += line.size(px(25.)).height;
            }
        }
        extent
    }
}

// GPUI's X11 backend currently ignores WindowOptions::is_resizable.
// Keep the window manager's title bar and constrain the client size.
#[cfg(target_os = "linux")]
pub fn fix_x11_size(window: &gpui_kit::Window) -> color_eyre::Result<()> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::{properties::WmSizeHints, protocol::xproto::ConnectionExt as _};

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return Ok(());
    };
    let RawWindowHandle::Xcb(handle) = handle.as_raw() else {
        return Ok(());
    };
    let id = handle.window.get();
    let (connection, _) = x11rb::connect(None)?;
    let geometry = connection.get_geometry(id)?.reply()?;
    let mut hints = WmSizeHints::get_normal_hints(&connection, id)?
        .reply()?
        .unwrap_or_default();
    hints.min_size = Some((geometry.width.into(), geometry.height.into()));
    hints.max_size = hints.min_size;
    hints.set_normal_hints(&connection, id)?.check()?;
    Ok(())
}

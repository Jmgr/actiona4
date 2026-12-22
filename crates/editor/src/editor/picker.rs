#[cfg(windows)]
use std::ffi::c_void;

use color_eyre::{
    Result,
    eyre::{OptionExt, eyre},
};
use execution::{InteractiveRequest, InteractiveResult};
use gpui_kit::{App, Global, MouseButton, MouseDownEvent, WeakEntity, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
#[cfg(windows)]
use windows::Win32::Foundation::HWND;

use super::Editor;
#[cfg(unix)]
use crate::x11::{self, Hidden};

// A parameters panel can be docked in a different window from its editor.
struct Picker(WeakEntity<Editor>);
impl Global for Picker {}

pub(super) fn set_available(editor: WeakEntity<Editor>, available: bool, cx: &mut App) {
    if available != is_available(cx) {
        if available {
            cx.set_global(Picker(editor));
        } else {
            cx.remove_global::<Picker>();
        }
        cx.refresh_windows();
    }
}

pub fn is_available(cx: &App) -> bool {
    cx.has_global::<Picker>()
}

// XWayland can provide both an Xcb handle and a connected selection extension.
// Neither gives the picker access to the whole Wayland desktop.
pub fn on_wayland(window: &Window) -> bool {
    use std::env;

    cfg!(unix)
        && (HasWindowHandle::window_handle(window)
            .is_ok_and(|handle| matches!(handle.as_raw(), RawWindowHandle::Wayland(_)))
            || wayland_session(
                env::var("XDG_SESSION_TYPE").ok().as_deref(),
                env::var_os("WAYLAND_DISPLAY").is_some(),
            ))
}

fn wayland_session(session: Option<&str>, wayland_display: bool) -> bool {
    match session {
        Some("wayland") => true,
        Some("x11") => false,
        _ => wayland_display,
    }
}

pub fn pick(
    event: &MouseDownEvent,
    window: &mut Window,
    cx: &mut App,
    on_position: impl FnOnce(types::Point, &mut Window, &mut App) + 'static,
) {
    if event.button != MouseButton::Left {
        return;
    }
    window.prevent_default();
    cx.stop_propagation();
    let pick = match start(window, cx) {
        Ok(pick) => pick,
        Err(error) => {
            eprintln!("Cannot start position picker ({error:#})");
            return;
        }
    };
    window
        .spawn(cx, async move |cx| match pick.await {
            Ok(InteractiveResult::CursorPosition(point)) => {
                let _ = cx.update(|window, cx| on_position(point, window, cx));
            }
            Ok(InteractiveResult::Cancelled) => {}
            Ok(InteractiveResult::Failed(message)) => {
                eprintln!("Position picker failed ({message})");
            }
            Err(error) => eprintln!("Position picker failed ({error:#})"),
        })
        .detach();
}

fn start(
    window: &Window,
    cx: &mut App,
) -> Result<impl Future<Output = Result<InteractiveResult>> + use<>> {
    let editor = cx
        .try_global::<Picker>()
        .and_then(|picker| picker.0.upgrade())
        .ok_or_eyre("picker unavailable")?;
    let mut hidden = Vec::new();
    for handle in cx.windows() {
        if handle.window_id() != window.window_handle().window_id() {
            hidden.push(
                handle
                    .update(cx, |_, other, cx| hide(other, cx))
                    .map_err(|error| eyre!("{error}"))??,
            );
        }
    }
    hidden.push(hide(window, cx)?);
    let task = editor
        .read(cx)
        .manager
        .submit(InteractiveRequest::PickPosition)?;
    Ok(async move {
        let result = task.wait().await;
        // Restore even if the request failed, its field disappeared or the task was dropped.
        drop(hidden);
        result
    })
}

fn hide(window: &Window, cx: &App) -> Result<Option<Hidden>> {
    #[cfg(windows)]
    let _ = cx;
    let native = HasWindowHandle::window_handle(window).map_err(|error| eyre!("{error}"))?;
    match native.as_raw() {
        #[cfg(unix)]
        RawWindowHandle::Xcb(handle) => {
            x11::Window::connect(handle.window.get())?.hide(window.to_async(cx))
        }
        #[cfg(windows)]
        RawWindowHandle::Win32(handle) => {
            use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
            let hwnd = HWND(handle.hwnd.get() as *mut c_void);
            // SAFETY: GPUI owns the window on this thread. ShowWindow returns
            // whether it was visible, so only restore windows we actually hid.
            Ok(unsafe { ShowWindow(hwnd, SW_HIDE) }
                .as_bool()
                .then(|| Hidden(hwnd)))
        }
        _ => Err(eyre!("unsupported window system for position picking")),
    }
}

#[cfg(windows)]
struct Hidden(HWND);

#[cfg(windows)]
impl Drop for Hidden {
    fn drop(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::{SW_SHOW, ShowWindow};
        // SAFETY: runs on the same GPUI thread that hid this window.
        let _ = unsafe { ShowWindow(self.0, SW_SHOW) };
    }
}

#[cfg(test)]
mod tests {
    use super::wayland_session;

    #[test]
    fn wayland_session_includes_xwayland_even_without_a_wayland_window() {
        assert!(wayland_session(Some("wayland"), false));
        assert!(wayland_session(None, true));
        assert!(wayland_session(Some("unknown"), true));
        assert!(!wayland_session(Some("x11"), true));
        assert!(!wayland_session(None, false));
    }
}

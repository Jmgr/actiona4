//! A press starts in the editor. Track the original button until release,
//! including while the selection UI is being prepared.
use types::Point;

#[cfg(windows)]
mod windows;
#[cfg(not(windows))]
mod x11;

#[cfg(windows)]
pub use windows::pick;
#[cfg(not(windows))]
pub use x11::pick;

enum Sample {
    Held(Point),
    Released(Point),
    Cancelled,
}

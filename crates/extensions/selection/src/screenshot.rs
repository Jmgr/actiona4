use color_eyre::Result;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use types::Size;

pub struct Screenshot {
    pub size: Size,
    pub rgba: Vec<u8>,
}

pub async fn capture_screenshot() -> Result<Screenshot> {
    let stop = CancellationToken::new();
    let _guard = stop.clone().drop_guard();
    let screen = ::screenshot::Screen::new(TaskTracker::new(), stop).await?;
    let capture = screen.capture_full_screen().await?;
    Ok(Screenshot {
        size: capture.size,
        rgba: capture.into_rgba(),
    })
}

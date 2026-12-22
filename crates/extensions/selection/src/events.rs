use tokio::sync::oneshot;
use types::{Point, Rect};

use crate::screenshot::Screenshot;

pub enum AppEvent {
    SelectRect {
        screenshot: Screenshot,
        response: oneshot::Sender<Option<Rect>>,
    },
    SelectPosition {
        held: Option<Point>,
        screenshot: Screenshot,
        response: oneshot::Sender<Option<Point>>,
    },
    /// Physical desktop coordinates, including negative monitor origins.
    CursorMoved(Point),
    PositionFinished(Option<Point>),
    Shutdown,
}

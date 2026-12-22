use macros::rpc_protocol;
use types::{Point, Rect};
use uuid::Uuid;

#[rpc_protocol]
#[derive(Debug)]
pub trait SelectionProtocol {
    #[host_call]
    async fn select_rect() -> Option<Rect>;

    #[host_call]
    async fn select_position() -> Option<Point>;

    /// Follow the left button already held by the editor.
    #[host_call]
    async fn pick_position(id: Uuid) -> Option<Point>;

    #[host_call]
    async fn cancel_pick(id: Uuid);
}

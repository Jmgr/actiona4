use gpui_kit::{CursorStyle, Div, ParentElement as _, Pixels, Point, Styled as _, canvas, px};

pub fn place_action_drag_preview(preview: Div, offset: Point<Pixels>, copying: bool) -> Div {
    let cursor = if copying {
        CursorStyle::DragCopy
    } else {
        CursorStyle::ClosedHand
    };
    preview
        // GPUI positions the drag view at the pointer minus the grab offset.
        .relative()
        .left(offset.x + px(12.))
        .top(offset.y + px(8.))
        .child(
            canvas(
                |_, _, _| (),
                move |_, (), window, _| window.set_window_cursor_style(cursor),
            )
            .absolute()
            .size_full(),
        )
}

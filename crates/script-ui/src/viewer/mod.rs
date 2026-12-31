mod save;

use std::sync::Arc;

use color_eyre::Result;
use extension::protocols::{pixels::RgbaPixels, ui::ShowContent};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Bounds, ClipboardItem, Context, Entity, FocusHandle,
    Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement as _, Pixels, Point, PromptButton, PromptLevel,
    Render, RenderImage, ScrollEvent, Size, Styled as _, Task, Window,
    base::StyledExt as _,
    component::{
        ActiveTheme as _, Disableable as _, ElementExt as _,
        button::{Button, ButtonVariants as _},
        input::{Textarea, TextareaState},
    },
    div, img, point, px, size,
};
use image::Frame;

use crate::dialog::{BODY_PADDING, BUTTON_WIDTH, Layout, Measure, footer, surface};

pub fn open(title: String, content: ShowContent, cx: &mut App) -> Result<AnyWindowHandle> {
    let layout = match &content {
        ShowContent::Text(text) => {
            let measure = Measure::new(cx.theme().mono_font_family.clone(), cx);
            let extent = measure.text(text, px(640.));
            let mut layout = Layout::new(
                size(extent.width + px(56.), extent.height + px(8.)),
                px(300.),
                cx,
            );
            layout.resizable |= extent.height > px(50.);
            layout
        }
        ShowContent::Image(image) => {
            let mut layout = Layout::new(
                size(
                    px(image.width() as f32) + px(28.),
                    px(image.height() as f32),
                ),
                px(640.),
                cx,
            );
            layout.resizable = true;
            layout
        }
    };
    crate::open_window(title, layout, cx, move |window, cx| {
        cx.new(|cx| Viewer::new(content, window, cx))
    })
}

pub fn render_image(pixels: RgbaPixels) -> Arc<RenderImage> {
    let mut buffer = image::RgbaImage::from(pixels);
    // GPUI caches decoded frames in BGRA order.
    for pixel in buffer.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(buffer)]))
}

enum Content {
    Text(Entity<TextareaState>),
    Image(Picture),
}

struct Viewer {
    focus: FocusHandle,
    content: Content,
    saving: Option<Task<()>>,
}

impl Viewer {
    fn new(content: ShowContent, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        focus.focus(window, cx);
        let content = match content {
            ShowContent::Text(text) => {
                let input = cx.new(|cx| TextareaState::new(window, cx).default_value(text));
                Content::Text(input)
            }
            ShowContent::Image(pixels) => Content::Image(Picture::new(pixels)),
        };
        Self {
            focus,
            content,
            saving: None,
        }
    }

    fn save_as(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Content::Image(image) = &self.content else {
            return;
        };
        if self.saving.is_some() {
            return;
        }

        let data = Arc::clone(&image.data);
        self.saving = Some(cx.spawn_in(window, async move |viewer, cx| {
            let result = save::save_as(data, cx).await;
            let _ = viewer.update_in(cx, |viewer, window, cx| {
                viewer.saving = None;
                cx.notify();
                if let Err(error) = result {
                    let tr = cx.global::<crate::Translations>();
                    drop(window.prompt(
                        PromptLevel::Critical,
                        &tr.text("ui-save-failed"),
                        Some(&error.to_string()),
                        &[PromptButton::ok(tr.text("common-ok"))],
                        cx,
                    ));
                }
            });
        }));
        cx.notify();
    }

    fn change_zoom(&mut self, zoom: Zoom, cx: &mut Context<Self>) {
        if let Content::Image(image) = &mut self.content {
            image.zoom(zoom);
            cx.notify();
        }
    }

    fn image_view(image: &Picture, cx: &Context<Self>) -> impl IntoElement + use<> {
        let viewer = cx.entity();
        let bounds = image.bounds();
        div()
            .id("image")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(cx.theme().background)
            .on_prepaint(move |bounds, window, cx| {
                viewer.update(cx, |view, cx| {
                    if let Content::Image(image) = &mut view.content
                        && image.resize(bounds.size, window.scale_factor())
                    {
                        cx.notify();
                    }
                });
            })
            .on_scroll(cx.listener(|viewer, event: &ScrollEvent, _, cx| {
                let delta = event.delta.pixel_delta(px(16.)).y;
                if delta != px(0.) {
                    viewer.change_zoom(
                        Zoom::Step(if delta > px(0.) { 1.15 } else { 1. / 1.15 }),
                        cx,
                    );
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|viewer, event: &MouseDownEvent, _, _| {
                    if let Content::Image(image) = &mut viewer.content {
                        image.drag = Some(event.position);
                    }
                }),
            )
            .on_mouse_move(cx.listener(|viewer, event: &MouseMoveEvent, _, cx| {
                if let Content::Image(image) = &mut viewer.content {
                    if event.pressed_button == Some(MouseButton::Left) {
                        if let Some(last) = image.drag.replace(event.position) {
                            image.pan += event.position - last;
                            image.clamp_pan();
                            cx.notify();
                        }
                    } else {
                        image.drag = None;
                    }
                }
            }))
            .child(
                img(Arc::clone(&image.data))
                    .absolute()
                    .left(bounds.origin.x)
                    .top(bounds.origin.y)
                    .w(bounds.size.width)
                    .h(bounds.size.height),
            )
    }
}

impl Render for Viewer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tr = cx.global::<crate::Translations>();
        let mut controls = footer(cx).text_sm();
        let body = match &self.content {
            Content::Text(input) => {
                let state = input.clone();
                controls = controls.child(
                    Button::new("copy")
                        .min_w(BUTTON_WIDTH)
                        .outline()
                        .label(tr.text("ui-copy"))
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(
                                state.read(cx).value().to_string(),
                            ));
                        }),
                );
                controls = controls.child(div().flex_1());
                Textarea::new(input)
                    .readonly(true)
                    .appearance(false)
                    .bordered(false)
                    .size_full()
                    .font_family(cx.theme().mono_font_family.clone())
                    .into_any_element()
            }
            Content::Image(image) => {
                for (id, label, zoom) in [
                    ("fit", tr.text("ui-fit"), Zoom::Fit),
                    ("out", "−".into(), Zoom::Step(0.8)),
                    ("original", "100%".into(), Zoom::Original),
                    ("in", "+".into(), Zoom::Step(1.25)),
                ] {
                    controls =
                        controls.child(Button::new(id).outline().label(label).on_click(
                            cx.listener(move |view, _, _, cx| view.change_zoom(zoom, cx)),
                        ));
                }
                controls = controls.child(format!(
                    "{} × {}  ·  {:.0}%",
                    image.width,
                    image.height,
                    image.scale() * 100.
                ));
                controls = controls.child(div().flex_1()).child(
                    Button::new("save-as")
                        .outline()
                        .min_w(BUTTON_WIDTH)
                        .label(tr.text("ui-save-as"))
                        .disabled(self.saving.is_some())
                        .on_click(cx.listener(|viewer, _, window, cx| viewer.save_as(window, cx))),
                );
                Self::image_view(image, cx).into_any_element()
            }
        };
        div()
            .v_flex()
            .size_full()
            .bg(surface(cx))
            .text_color(cx.theme().foreground)
            .capture_key_down(cx.listener(|viewer, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "a" if event.keystroke.modifiers.control => {
                        let Content::Text(input) = &viewer.content else {
                            return;
                        };
                        input.focus_handle(cx).focus(window, cx);
                        input.update(cx, |state, cx| state.select_all(window, cx));
                    }
                    "s" if event.keystroke.modifiers.control
                        && matches!(viewer.content, Content::Image(_)) =>
                    {
                        viewer.save_as(window, cx);
                    }
                    "tab" => {
                        if event.keystroke.modifiers.shift {
                            window.focus_prev(cx);
                        } else {
                            window.focus_next(cx);
                        }
                    }
                    "escape" => window.remove_window(),
                    "enter" => {
                        let in_text = matches!(&viewer.content,
                            Content::Text(input) if input.focus_handle(cx).is_focused(window)
                        );
                        if !viewer.focus.is_focused(window) && !in_text {
                            return;
                        }
                        window.remove_window();
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .px(px(14.))
                    .py(BODY_PADDING)
                    .child(body),
            )
            .child(
                controls.child(
                    Button::new("ok")
                        .track_focus(&self.focus)
                        .min_w(BUTTON_WIDTH)
                        .info()
                        .outline()
                        .label(tr.text("common-ok"))
                        .on_click(|_, window, _| window.remove_window()),
                ),
            )
    }
}

#[derive(Clone, Copy)]
enum Zoom {
    Fit,
    Original,
    Step(f32),
}

struct Picture {
    data: Arc<RenderImage>,
    width: u32,
    height: u32,
    viewport: Size<Pixels>,
    dpi: f32,
    zoom: Option<f32>,
    pan: Point<Pixels>,
    drag: Option<Point<Pixels>>,
}

impl Picture {
    fn new(pixels: RgbaPixels) -> Self {
        let (width, height) = pixels.dimensions();
        Self {
            data: render_image(pixels),
            width,
            height,
            viewport: Size::default(),
            dpi: 1.,
            zoom: None,
            pan: Point::default(),
            drag: None,
        }
    }

    fn scale(&self) -> f32 {
        self.zoom.unwrap_or_else(|| {
            let width = f32::from(self.viewport.width) / self.width.max(1) as f32;
            let height = f32::from(self.viewport.height) / self.height.max(1) as f32;
            (width.min(height) * self.dpi).min(1.)
        })
    }

    fn resize(&mut self, viewport: Size<Pixels>, dpi: f32) -> bool {
        if self.viewport == viewport && (self.dpi - dpi).abs() < f32::EPSILON {
            return false;
        }
        self.viewport = viewport;
        self.dpi = dpi;
        self.clamp_pan();
        true
    }

    fn zoom(&mut self, zoom: Zoom) {
        let old = self.scale();
        self.zoom = match zoom {
            Zoom::Fit => None,
            Zoom::Original => Some(1.),
            Zoom::Step(factor) => Some((old * factor).clamp(0.001, 32.)),
        };
        self.pan = if matches!(zoom, Zoom::Step(_)) && old > 0. {
            self.pan * (self.scale() / old)
        } else {
            Point::default()
        };
        self.clamp_pan();
    }

    fn bounds(&self) -> Bounds<Pixels> {
        let scale = self.scale() / self.dpi;
        let extent = size(
            px(self.width as f32 * scale),
            px(self.height as f32 * scale),
        );
        let origin = point(
            (self.viewport.width - extent.width) * 0.5,
            (self.viewport.height - extent.height) * 0.5,
        );
        Bounds::new(origin + self.pan, extent)
    }

    fn clamp_pan(&mut self) {
        let extent = self.bounds().size;
        let x = ((extent.width - self.viewport.width) * 0.5).max(px(0.));
        let y = ((extent.height - self.viewport.height) * 0.5).max(px(0.));
        self.pan.x = self.pan.x.clamp(-x, x);
        self.pan.y = self.pan.y.clamp(-y, y);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use gpui_kit::{TestAppContext, VisualTestContext, test::TestWindowExt as _};
    use image::{Rgba, RgbaImage};

    use super::*;

    #[test]
    fn fit_and_original_size_account_for_device_pixels() {
        let pixels = RgbaImage::from_pixel(800, 400, Rgba([22, 33, 44, 99]));
        let mut picture = Picture::new(pixels.into());
        assert_eq!(&picture.data.as_bytes(0).unwrap()[..4], &[44, 33, 22, 99]);
        picture.resize(size(px(200.), px(200.)), 2.);
        assert_eq!(picture.bounds().size, size(px(200.), px(100.)));
        picture.zoom(Zoom::Original);
        assert_eq!(picture.bounds().size, size(px(400.), px(200.)));
        picture.pan = point(px(150.), px(150.));
        picture.clamp_pan();
        assert_eq!(picture.pan, point(px(100.), px(0.)));
        picture.zoom(Zoom::Step(1.25));
        assert_eq!(picture.bounds().size, size(px(500.), px(250.)));
        picture.zoom(Zoom::Fit);
        assert_eq!(picture.bounds().origin, point(px(0.), px(50.)));
        picture.resize(size(px(400.), px(400.)), 1.);
        assert_eq!(picture.bounds().size, size(px(400.), px(200.)));
    }

    #[gpui_kit::test]
    fn save_as_preserves_original_pixels_and_keeps_viewer_open(cx: &TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let pixels = RgbaImage::from_fn(32, 24, |x, y| {
            Rgba([u8::try_from(x).unwrap(), u8::try_from(y).unwrap(), 201, 98])
        });
        let handle = cx.update(|cx| {
            crate::init_test(cx);
            open("Test".into(), ShowContent::Image(pixels.clone().into()), cx).unwrap()
        });
        let mut window = VisualTestContext::from_window(handle, cx);
        window.run_until_parked();
        window.update(|window, cx| {
            window.click("in", cx);
            window.click("save-as", cx);
        });
        window.run_until_parked();
        assert!(cx.did_prompt_for_new_path());
        cx.simulate_new_path_selection(|_| None);
        window.run_until_parked();
        assert!(!cx.has_pending_prompt());

        window.simulate_keystrokes("ctrl-s ctrl-s");
        cx.simulate_new_path_selection(|_| Some(dir.path().join("original")));
        window.run_until_parked();
        assert!(!cx.did_prompt_for_new_path());
        let saved = image::open(dir.path().join("original.png")).unwrap();
        assert_eq!(saved.to_rgba8(), pixels);
        cx.update(|cx| assert_eq!(cx.windows().len(), 1));

        window.simulate_keystrokes("ctrl-s");
        cx.simulate_new_path_selection(|_| Some(dir.path().join("original")));
        window.run_until_parked();
        assert!(cx.did_prompt_for_new_path());
        cx.simulate_new_path_selection(|_| Some(dir.path().join("photo.jpg")));
        window.run_until_parked();
        let jpeg = fs::read(dir.path().join("photo.jpg")).unwrap();
        assert_eq!(
            image::guess_format(&jpeg).unwrap(),
            image::ImageFormat::Jpeg
        );

        let invalid = dir.path().join("keep.txt");
        fs::write(&invalid, "existing").unwrap();
        window.simulate_keystrokes("ctrl-s");
        cx.simulate_new_path_selection(|_| Some(invalid.clone()));
        window.run_until_parked();
        assert!(cx.has_pending_prompt());
        assert_eq!(fs::read_to_string(invalid).unwrap(), "existing");
    }

    #[gpui_kit::test]
    fn copy_and_dismiss_independent_viewers(cx: &TestAppContext) {
        let (first, second) = cx.update(|cx| {
            crate::init_test(cx);
            let text = || ShowContent::Text("First\nSecond".into());
            (
                open("Test".into(), text(), cx).unwrap(),
                open("Test".into(), text(), cx).unwrap(),
            )
        });
        let mut window = VisualTestContext::from_window(second, cx);
        window.run_until_parked();
        window.update(|window, _| assert!(window.try_find("save-as").is_none()));
        window.simulate_keystrokes("ctrl-a ctrl-c");
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().unwrap(),
            "First\nSecond"
        );
        window.simulate_keystrokes("escape");
        cx.update(|cx| assert_eq!(cx.windows().len(), 1));
        let mut window = VisualTestContext::from_window(first, cx);
        window.simulate_keystrokes("enter");
        cx.update(|cx| assert!(cx.windows().is_empty()));
    }
}

//! A small override-redirect window leaves the actual desktop visible. Even
//! while the editor is animating away, no frame is frozen behind the target.
use std::ops::Range;

use color_eyre::Result;
use satint::SaturatingInto;
use types::Point;
use winit::dpi::PhysicalPosition;
use x11rb::{
    connection::Connection,
    protocol::xproto::{
        ConfigureWindowAux, ConnectionExt as _, CreateGCAux, CreateWindowAux, ImageFormat,
        PropMode, Screen, WindowClass,
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use crate::{
    app::paint_crosshair,
    magnifier::{
        DEFAULT_ZOOM, MAGNIFIER_BOX_SIZE, MAGNIFIER_OFFSET, MAGNIFIER_WIDTH as WIDTH,
        compute_magnifier_origin,
    },
    text::draw_text,
};

const HEIGHT: u16 = WIDTH + 24;
const SIDE: usize = WIDTH as usize;
const STRIDE: usize = 4 * SIDE;
const SAMPLE: u16 = WIDTH / DEFAULT_ZOOM + 1;

pub struct Lens<'a> {
    connection: &'a RustConnection,
    screen: &'a Screen,
    window: u32,
    gc: u32,
    frame: Vec<u8>,
    last: Option<Point>,
}

impl<'a> Lens<'a> {
    pub fn new(connection: &'a RustConnection, screen: usize) -> Result<Self> {
        let screen = &connection.setup().roots[screen];
        let window = connection.generate_id()?;
        connection
            .create_window(
                screen.root_depth,
                window,
                screen.root,
                0,
                0,
                WIDTH,
                HEIGHT,
                1,
                WindowClass::INPUT_OUTPUT,
                screen.root_visual,
                &CreateWindowAux::new()
                    .override_redirect(1)
                    .border_pixel(screen.white_pixel)
                    .background_pixel(screen.black_pixel),
            )?
            .check()?;
        // WM_NAME with type STRING is Latin-1. Use the UTF-8 window name for translated titles.
        let name = connection.intern_atom(false, b"_NET_WM_NAME")?;
        let utf8 = connection.intern_atom(false, b"UTF8_STRING")?;
        connection.change_property8(
            PropMode::REPLACE,
            window,
            name.reply()?.atom,
            utf8.reply()?.atom,
            i18n::COMMON.text("selection-title").as_bytes(),
        )?;
        let gc = connection.generate_id()?;
        connection.create_gc(gc, window, &CreateGCAux::default())?;
        Ok(Self {
            connection,
            screen,
            window,
            gc,
            frame: vec![0; STRIDE * usize::from(HEIGHT)],
            last: None,
        })
    }

    pub fn draw(&mut self, position: Point) -> Result<()> {
        let width = self.screen.width_in_pixels;
        let height = self.screen.height_in_pixels;
        let x = position.x.into_inner();
        let y = position.y.into_inner();
        let conn = self.connection;
        if self.last != Some(position) {
            let [left, top] = compute_magnifier_origin(
                [x as f32, y as f32],
                [
                    f32::from(width),
                    f32::from(height.saturating_sub(HEIGHT - WIDTH)),
                ],
                MAGNIFIER_BOX_SIZE,
                MAGNIFIER_OFFSET,
            );
            let left: i32 = left.saturating_into();
            let top: i32 = top.saturating_into();
            conn.configure_window(self.window, &ConfigureWindowAux::new().x(left).y(top))?;
            if self.last.is_none() {
                conn.map_window(self.window)?;
            }
            self.last = Some(position);
        }

        // Move the lens away before reading the pixels. Clamp the source rect
        // at the screen edges, keeping the crosshair on the selected pixel.
        let left = sample_start(x, width);
        let top = sample_start(y, height);
        let image = conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                self.screen.root,
                left.try_into()?,
                top.try_into()?,
                SAMPLE,
                SAMPLE,
                u32::MAX,
            )?
            .reply()?;
        paint(&mut self.frame, &image.data, x - left, y - top, position);
        conn.put_image(
            ImageFormat::Z_PIXMAP,
            self.window,
            self.gc,
            WIDTH,
            HEIGHT,
            0,
            0,
            0,
            self.screen.root_depth,
            &self.frame,
        )?;
        conn.flush()?;
        Ok(())
    }
}

fn paint(frame: &mut [u8], sample: &[u8], x: i32, y: i32, position: Point) {
    frame.fill(0);
    let center = f64::from(WIDTH / 2);
    let pixels = frame.as_chunks_mut::<4>().0;
    for (row, source) in (0..SAMPLE).zip(sample.chunks_exact(usize::from(SAMPLE) * 4)) {
        let rows = scaled_range(row, y);
        if rows.is_empty() {
            continue;
        }
        let first = rows.start * SIDE;
        let line = &mut pixels[first..first + SIDE];
        for (column, pixel) in (0..SAMPLE).zip(source.as_chunks::<4>().0) {
            line[scaled_range(column, x)].fill(*pixel);
        }
        for line in rows.skip(1) {
            pixels.copy_within(first..first + SIDE, line * SIDE);
        }
    }
    // X11 ZPixmap uses the server's native BGRX byte order here.
    paint_crosshair(
        frame,
        WIDTH.into(),
        WIDTH.into(),
        PhysicalPosition::new(center, center),
        [0, 0, 255, 255],
    );
    draw_text(
        frame,
        WIDTH.into(),
        HEIGHT.into(),
        5,
        i32::from(WIDTH) + 4,
        &format!("X:{}  Y:{}", position.x, position.y),
        [255; 4],
    );
}

fn sample_start(coordinate: i32, length: u16) -> i32 {
    (coordinate - i32::from(SAMPLE / 2)).clamp(0, i32::from(length.saturating_sub(SAMPLE)))
}

// Keep the sampled pixel centered, clipping at the two edges of the lens.
fn scaled_range(source: u16, cursor: i32) -> Range<usize> {
    let zoom = i32::from(DEFAULT_ZOOM);
    let start = i32::from((WIDTH - DEFAULT_ZOOM) / 2) + (i32::from(source) - cursor) * zoom;
    let clip = |v: i32| -> usize { v.clamp(0, i32::from(WIDTH)).saturating_into() };
    clip(start)..clip(start + zoom)
}

#[cfg(test)]
mod tests {
    use color_eyre::eyre::ensure;
    use types::point;

    use super::*;

    #[test]
    #[ignore = "requires an isolated Xvfb desktop"]
    fn stationary_lens_reflects_a_window_disappearing() -> Result<()> {
        let (connection, index) = x11rb::connect(None)?;
        let screen = &connection.setup().roots[index];
        let mut lens = Lens::new(&connection, index)?;
        let mut center = || -> Result<[u8; 3]> {
            lens.draw(point(40, 40))?;
            let offset = STRIDE * SIDE / 2 + SIDE / 2 * 4;
            Ok(lens.frame[offset..offset + 3].try_into()?)
        };
        let background = center()?;
        let editor = connection.generate_id()?;
        connection.create_window(
            screen.root_depth,
            editor,
            screen.root,
            0,
            0,
            80,
            80,
            0,
            WindowClass::INPUT_OUTPUT,
            screen.root_visual,
            &CreateWindowAux::new()
                .override_redirect(1)
                .background_pixel(screen.white_pixel),
        )?;
        connection.map_window(editor)?;
        ensure!(
            center()? != background,
            "the test window should cover the sample"
        );
        connection.unmap_window(editor)?;
        ensure!(center()? == background, "the lens kept the hidden window");
        Ok(())
    }

    #[test]
    fn lens_tracks_the_exact_pixel_even_at_desktop_edges() {
        let mut frame = vec![0; STRIDE * usize::from(HEIGHT)];
        let mut sample = vec![0; usize::from(SAMPLE).pow(2) * 4];
        for (x, y) in [(0, 0), (219, 40), (1279, 899), (0, 899), (1279, 0)] {
            let left = sample_start(x, 1280);
            let top = sample_start(y, 900);
            let index = usize::try_from((y - top) * i32::from(SAMPLE) + x - left).unwrap();
            sample.fill(0);
            sample.as_chunks_mut::<4>().0[index] = [11, 22, 33, 255];
            paint(&mut frame, &sample, x - left, y - top, point(x, y));
            let center = (SIDE / 2) * (SIDE + 1);
            assert_eq!(frame.as_chunks::<4>().0[center], [11, 22, 33, 255]);
        }
    }
}

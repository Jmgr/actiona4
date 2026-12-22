//! A press starts in another process. Start tracking before capture or GPU
//! setup, and keep the release coordinate even if the overlay is still opening.
use std::time::Duration;

use ::windows::Win32::{
    Foundation::POINT,
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON},
        WindowsAndMessaging::{GetPhysicalCursorPos, GetSystemMetrics, SM_SWAPBUTTON},
    },
};
use color_eyre::{Result, eyre::eyre};
use tokio::{select, sync::oneshot, time::interval};
use tokio_util::sync::CancellationToken;
use types::{Point, point};
use winit::event_loop::EventLoopProxy;

use super::Sample;
use crate::{events::AppEvent, screenshot::capture_screenshot};

pub async fn pick(
    proxy: &EventLoopProxy<AppEvent>,
    stop: &CancellationToken,
) -> Result<Option<Point>> {
    let send = |event| {
        proxy
            .send_event(event)
            .map_err(|_| eyre!("selection event loop stopped"))
    };
    let (pointer, initial) = Pointer::start()?;
    let (response, mut selection) = oneshot::channel();
    let mut response = Some(response);
    let mut tick = interval(Duration::from_millis(5));
    let capture = capture_screenshot();
    tokio::pin!(capture);
    let mut last = match initial {
        Sample::Cancelled => return Ok(None),
        Sample::Released(point) => return Ok(Some(point)),
        Sample::Held(point) => point,
    };
    let result = loop {
        select! {
            biased;
            () = stop.cancelled() => break Ok(None),
            result = &mut selection => return Ok(result?),
            _ = tick.tick() => match pointer.sample() {
                Ok(Sample::Held(point)) => {
                    if last != point && response.is_none() {
                        send(AppEvent::CursorMoved(point))?;
                    }
                    last = point;
                }
                Ok(Sample::Released(point)) => break Ok(Some(point)),
                Ok(Sample::Cancelled) => break Ok(None),
                Err(error) => break Err(error),
            },
            screenshot = &mut capture, if response.is_some() => {
                send(AppEvent::SelectPosition {
                    screenshot: screenshot?,
                    response: response.take().expect("pending capture"),
                    held: Some(last),
                })?;
            }
        }
    };

    if response.is_some() {
        return result;
    }
    send(AppEvent::PositionFinished(
        result.as_ref().ok().copied().flatten(),
    ))?;
    let selected = selection.await?;
    result.map(|_| selected)
}

struct Pointer(i32);

impl Pointer {
    fn start() -> Result<(Self, Sample)> {
        // SAFETY: these system queries take only scalar identifiers.
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let button = if swapped { VK_RBUTTON } else { VK_LBUTTON };
        let pointer = Self(i32::from(button.0));
        let initial = pointer.sample()?;
        Ok((pointer, initial))
    }

    fn sample(&self) -> Result<Sample> {
        let mut position = POINT::default();
        // SAFETY: the point is writable and the key codes are valid. Use physical
        // pixels across monitors even when their DPI settings differ.
        unsafe {
            if GetAsyncKeyState(i32::from(VK_ESCAPE.0)) < 0 {
                return Ok(Sample::Cancelled);
            }
            GetPhysicalCursorPos(&raw mut position)?;
            let position = point(position.x, position.y);
            Ok(if GetAsyncKeyState(self.0) < 0 {
                Sample::Held(position)
            } else {
                Sample::Released(position)
            })
        }
    }
}

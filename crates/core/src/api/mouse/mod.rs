use std::{
    fmt::{self, Debug, Display},
    sync::Arc,
    time::{Duration, Instant},
};

use color_eyre::{Result, eyre::eyre};
use defaults::mouse as mouse_defaults;
use derive_more::Display;
use enigo::Enigo;
use indexmap::IndexSet;
use macros::{FromJsObject, FromSerde, IntoSerde, options};
use noiselib::{perlin::perlin_noise_1d, uniform::UniformRandomGen};
use num_traits::ToPrimitive;
use parking_lot::Mutex;
use platform::MouseImplTrait;
use serde::{Deserialize, Serialize};
use strum::EnumIter;
use tokio::{select, time::sleep};
use tokio_util::sync::CancellationToken;
use tracing::{error, info, instrument};
use tween::FixedTweener;
use types::point;

use crate::{
    api::{
        js::duration::JsDuration,
        point::{js::JsPointLike, random_point_in_circle},
    },
    error::CommonError,
    runtime::{
        events::{MouseButtonEvent, MouseMoveEvent, MouseScrollEvent},
        shared_rng::SharedRng,
    },
    types::{display::DisplayFields, input::Direction, tween::TweenPoint},
};

mod click_triggers;
pub mod js;
pub(crate) mod platform;
mod scroll_triggers;

pub use enigo::Coordinate;
pub use js::{JsAxis, JsButtonDirection, JsTween};
#[cfg(windows)]
use platform::win::MouseImpl;
#[cfg(unix)]
use platform::x11::MouseImpl;

use super::point::Point;
use crate::runtime::Runtime;

/// Mouse button.
///
/// ```ts
/// await mouse.click({ button: Button.Right });
/// const pressed = await mouse.isPressed(Button.Left);
/// ```
///
/// @expand
#[derive(
    Clone,
    Copy,
    Debug,
    Deserialize,
    Display,
    EnumIter,
    Eq,
    FromSerde,
    Hash,
    IntoSerde,
    PartialEq,
    Serialize,
)]
pub enum Button {
    /// Left button
    /// `Button.Left`
    Left,

    /// Middle button
    /// `Button.Middle`
    Middle,

    /// Right button
    /// `Button.Right`
    Right,

    /// Back button
    /// `Button.Back`
    Back,

    /// Forward button
    /// `Button.Forward`
    Forward,
}

impl From<Button> for enigo::Button {
    fn from(value: Button) -> Self {
        use Button::*;

        match value {
            Left => Self::Left,
            Middle => Self::Middle,
            Right => Self::Right,
            Back => Self::Back,
            Forward => Self::Forward,
        }
    }
}

#[derive(
    Clone,
    Copy,
    Debug,
    Deserialize,
    Display,
    EnumIter,
    Eq,
    FromSerde,
    IntoSerde,
    PartialEq,
    Serialize,
)]
/// Scroll axis direction.
///
/// ```ts
/// mouse.scroll(3, Axis.Vertical);
/// mouse.scroll(-1, Axis.Horizontal);
/// ```
///
/// @expand
pub enum Axis {
    /// `Axis.Horizontal`
    Horizontal,
    /// `Axis.Vertical`
    Vertical,
}

impl From<Axis> for enigo::Axis {
    fn from(value: Axis) -> Self {
        use Axis::*;

        match value {
            Horizontal => Self::Horizontal,
            Vertical => Self::Vertical,
        }
    }
}

/// Tweening functions for smooth mouse movement.
///
/// ```ts
/// // Move with a bounce effect
/// await mouse.move(500, 300, { tween: Tween.BounceOut });
///
/// // Move with linear interpolation (no easing)
/// await mouse.move(100, 100, { tween: Tween.Linear });
/// ```
#[derive(
    Clone,
    Copy,
    Debug,
    Deserialize,
    Display,
    EnumIter,
    Eq,
    FromSerde,
    Hash,
    IntoSerde,
    PartialEq,
    Serialize,
)]
pub enum Tween {
    /// Starts slowly, then accelerates with an overshoot.
    /// `Tween.BackIn`
    BackIn,
    /// Starts and ends with an overshoot, accelerating in between.
    /// `Tween.BackInOut`
    BackInOut,
    /// Starts quickly, then decelerates with an overshoot.
    /// `Tween.BackOut`
    BackOut,

    /// Starts by bouncing off the start point.
    /// `Tween.BounceIn`
    BounceIn,
    /// Bounces at both the start and end points.
    /// `Tween.BounceInOut`
    BounceInOut,
    /// Ends with a bounce effect.
    /// `Tween.BounceOut`
    BounceOut,

    /// Starts slowly and accelerates in a circular motion.
    /// `Tween.CircIn`
    CircIn,
    /// Starts and ends slowly with a circular motion.
    /// `Tween.CircInOut`
    CircInOut,
    /// Ends slowly with a circular motion.
    /// `Tween.CircOut`
    CircOut,

    /// Starts slowly and accelerates cubically.
    /// `Tween.CubicIn`
    CubicIn,
    /// Starts and ends slowly with a cubic acceleration.
    /// `Tween.CubicInOut`
    CubicInOut,
    /// Ends slowly with a cubic deceleration.
    /// `Tween.CubicOut`
    CubicOut,

    /// Starts with an elastic effect, overshooting the target.
    /// `Tween.ElasticIn`
    ElasticIn,
    /// Starts and ends with an elastic effect.
    /// `Tween.ElasticInOut`
    ElasticInOut,
    /// Ends with an elastic effect, overshooting the target.
    /// `Tween.ElasticOut`
    ElasticOut,

    /// Starts slowly and accelerates exponentially.
    /// `Tween.ExpoIn`
    ExpoIn,
    /// Starts and ends slowly with an exponential acceleration.
    /// `Tween.ExpoInOut`
    ExpoInOut,
    /// Ends slowly with an exponential deceleration.
    /// `Tween.ExpoOut`
    ExpoOut,

    /// A linear tween with no acceleration or deceleration.
    /// `Tween.Linear`
    Linear,

    /// Starts slowly and accelerates quadratically.
    /// `Tween.QuadIn`
    QuadIn,
    /// Starts and ends slowly with a quadratic acceleration.
    /// `Tween.QuadInOut`
    QuadInOut,
    /// Ends slowly with a quadratic deceleration.
    /// `Tween.QuadOut`
    QuadOut,

    /// Starts slowly and accelerates quartically.
    /// `Tween.QuartIn`
    QuartIn,
    /// Starts and ends slowly with a quartic acceleration.
    /// `Tween.QuartInOut`
    QuartInOut,
    /// Ends slowly with a quartic deceleration.
    /// `Tween.QuartOut`
    QuartOut,

    /// Starts slowly and accelerates quintically.
    /// `Tween.QuintIn`
    QuintIn,
    /// Starts and ends slowly with a quintic acceleration.
    /// `Tween.QuintInOut`
    QuintInOut,
    /// Ends slowly with a quintic deceleration.
    /// `Tween.QuintOut`
    QuintOut,

    /// Starts slowly and accelerates sinusoidally.
    /// `Tween.SineIn`
    SineIn,
    /// Starts and ends slowly with a sinusoidal acceleration.
    /// `Tween.SineInOut`
    SineInOut,
    /// Ends slowly with a sinusoidal deceleration.
    /// `Tween.SineOut`
    SineOut,
}

impl Tween {
    fn into_tween<Value: tween::TweenValue>(self) -> Box<dyn tween::Tween<Value> + Send> {
        use Tween::*;

        match self {
            Linear => Box::new(tween::Linear),
            BackIn => Box::new(tween::BackIn),
            BackInOut => Box::new(tween::BackInOut),
            BackOut => Box::new(tween::BackOut),
            BounceIn => Box::new(tween::BounceIn),
            BounceInOut => Box::new(tween::BounceInOut),
            BounceOut => Box::new(tween::BounceOut),
            CircIn => Box::new(tween::CircIn),
            CircInOut => Box::new(tween::CircInOut),
            CircOut => Box::new(tween::CircOut),
            CubicIn => Box::new(tween::CubicIn),
            CubicInOut => Box::new(tween::CubicInOut),
            CubicOut => Box::new(tween::CubicOut),
            ElasticIn => Box::new(tween::ElasticIn),
            ElasticInOut => Box::new(tween::ElasticInOut),
            ElasticOut => Box::new(tween::ElasticOut),
            ExpoIn => Box::new(tween::ExpoIn),
            ExpoInOut => Box::new(tween::ExpoInOut),
            ExpoOut => Box::new(tween::ExpoOut),
            QuadIn => Box::new(tween::QuadIn),
            QuadInOut => Box::new(tween::QuadInOut),
            QuadOut => Box::new(tween::QuadOut),
            QuartIn => Box::new(tween::QuartIn),
            QuartInOut => Box::new(tween::QuartInOut),
            QuartOut => Box::new(tween::QuartOut),
            QuintIn => Box::new(tween::QuintIn),
            QuintInOut => Box::new(tween::QuintInOut),
            QuintOut => Box::new(tween::QuintOut),
            SineIn => Box::new(tween::SineIn),
            SineInOut => Box::new(tween::SineInOut),
            SineOut => Box::new(tween::SineOut),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ButtonConditions {
    pub button: Option<Button>,
    pub direction: Option<Direction>,
}

#[derive(Clone, Debug, Default)]
pub struct ScrollConditions {
    pub axis: Option<Axis>,
}

#[derive(Clone, Debug)]
pub struct Mouse {
    enigo: Arc<Mutex<Enigo>>,
    implementation: MouseImpl,
    pressed_buttons: Arc<Mutex<IndexSet<Button>>>,
    runtime: Arc<Runtime>,
}

impl Display for Mouse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        DisplayFields::default().finish(f)
    }
}

impl Mouse {
    #[instrument(skip_all)]
    pub async fn new(runtime: Arc<Runtime>) -> Result<Self> {
        Ok(Self {
            enigo: runtime.enigo(),
            implementation: MouseImpl::new(runtime.clone()).await?,
            pressed_buttons: Arc::new(Mutex::new(IndexSet::default())),
            runtime,
        })
    }

    pub fn check_platform(&self) -> color_eyre::Result<()> {
        self.runtime.require_not_wayland()
    }

    #[instrument(skip(self))]
    pub fn is_pressed(&self, button: Button) -> Result<bool> {
        self.runtime.require_not_wayland()?;
        self.implementation.is_button_pressed(button)
    }

    #[instrument(skip(self, cancellation_token))]
    pub async fn wait_for_button(
        &self,
        conditions: ButtonConditions,
        cancellation_token: CancellationToken,
    ) -> Result<MouseButtonEvent> {
        self.runtime.require_not_wayland()?;
        self.implementation
            .wait_for_button(conditions, cancellation_token)
            .await
    }

    #[instrument(skip(self, cancellation_token))]
    pub async fn wait_for_scroll(
        &self,
        conditions: ScrollConditions,
        cancellation_token: CancellationToken,
    ) -> Result<MouseScrollEvent> {
        self.runtime.require_not_wayland()?;
        let guard = self.runtime.mouse_scroll();
        let mut receiver = guard.subscribe();
        let runtime_cancellation_token = self.runtime.cancellation_token();

        loop {
            let event = select! {
                () = runtime_cancellation_token.cancelled() => { break; }
                () = cancellation_token.cancelled() => { break; }
                event = receiver.recv() => { event }
            };

            let Ok(event) = event else {
                break;
            };

            if event.is_injected {
                continue;
            }

            if conditions.axis.is_none_or(|axis| axis == event.axis) {
                return Ok(event);
            }
        }

        Err(CommonError::Cancelled.into())
    }

    #[instrument(skip(self, cancellation_token))]
    pub async fn wait_for_movement(&self, cancellation_token: CancellationToken) -> Result<Point> {
        self.runtime.require_not_wayland()?;
        let guard = self.runtime.mouse_move();
        let mut receiver = guard.subscribe();
        let runtime_cancellation_token = self.runtime.cancellation_token();

        loop {
            let changed = select! {
                () = runtime_cancellation_token.cancelled() => { break; }
                () = cancellation_token.cancelled() => { break; }
                result = receiver.changed() => { result }
            };

            if changed.is_err() {
                break;
            }

            let MouseMoveEvent {
                position,
                is_injected,
            } = receiver.borrow_and_update().clone();

            if !is_injected {
                return Ok(position);
            }
        }

        Err(CommonError::Cancelled.into())
    }

    #[instrument(skip(self))]
    pub fn scroll(&self, length: i32, axis: Axis) -> Result<()> {
        use enigo::Mouse;

        self.runtime.require_not_wayland()?;
        Ok(self.enigo.lock().scroll(length, axis.into())?)
    }

    #[instrument(skip(self))]
    pub fn set_position(&self, position: Point, coordinate: Coordinate) -> Result<()> {
        self.runtime.require_not_wayland()?;
        self.implementation.set_position(position, coordinate)
    }

    #[instrument(skip(self))]
    pub fn position(&self) -> Result<Point> {
        self.runtime.require_not_wayland()?;
        self.implementation.position()
    }

    #[instrument(skip(self, cancellation_token))]
    pub async fn measure_speed(
        &self,
        duration: Duration,
        cancellation_token: CancellationToken,
    ) -> Result<f64> {
        self.runtime.require_not_wayland()?;
        let mut last_position = self.position()?;
        let mut last_time = Instant::now();

        let mut total_distance = 0.0;
        let mut sample_count = 0;

        let start_time = Instant::now();

        while start_time.elapsed() < duration {
            select! {
                () = cancellation_token.cancelled() => { return Err(CommonError::Cancelled.into()) },
                () = sleep(Duration::from_millis(10)) => {},
            }

            let current_position = self.position()?;
            let current_time = Instant::now();

            let delta_time = current_time.duration_since(last_time).as_secs_f32();
            let distance = last_position.distance_to(current_position);

            if delta_time > 0.0 {
                total_distance += distance;
                sample_count += 1;
            }

            last_position = current_position;
            last_time = current_time;
        }

        Ok(if sample_count > 0 {
            total_distance / duration.as_secs_f64()
        } else {
            0.0
        })
    }
}

/// Options for smooth mouse movement.
///
/// ```ts
/// await mouse.move(500, 300, {
///   speed: 1000,
///   tween: Tween.SineOut,
///   targetRandomness: 5
/// });
/// ```
#[options]
#[derive(Clone, Copy, Debug, FromJsObject)]
pub struct MoveOptions {
    /// Movement speed in pixels per second.
    #[default(mouse_defaults::MOVE_SPEED, ts = "2000")]
    pub speed: f64,

    /// Easing function used for the movement.
    #[default(Tween::SineOut)]
    pub tween: Tween,

    /// Scale of the Perlin noise applied to the movement path.
    #[default(mouse_defaults::PERLIN_SCALE, ts = "50")]
    pub perlin_scale: f64,

    /// Amplitude of the Perlin noise applied to the movement path.
    #[default(mouse_defaults::PERLIN_AMPLITUDE, ts = "5")]
    pub perlin_amplitude: f64,

    /// Random offset applied to the target position, in pixels.
    #[default(mouse_defaults::TARGET_RANDOMNESS, ts = "0")]
    pub target_randomness: f64,

    /// Interval in seconds
    #[default(mouse_defaults::MOVE_INTERVAL.into(), ts = "0.01")]
    pub interval: JsDuration,
}

fn sigmoid(x: f64) -> f64 {
    1. / (1. + (-x).exp())
}

impl Mouse {
    #[instrument(skip(self, cancellation_token))]
    pub async fn move_(
        &self,
        mut target_position: Point,
        cancellation_token: CancellationToken,
        options: MoveOptions,
        rng: SharedRng,
    ) -> Result<()> {
        self.runtime.require_not_wayland()?;
        if options.target_randomness > 0. {
            target_position =
                random_point_in_circle(target_position, options.target_randomness, &rng);
        }

        let start_position = self.position()?;
        let distance = start_position.distance_to(target_position);

        let duration = if options.speed < 0. {
            return Err(eyre!("speed must be greater than zero"));
        } else {
            Duration::try_from_secs_f64(distance / options.speed)
                .map_err(|_| eyre!("invalid speed: {}", options.speed))?
        };

        if options.interval.0.is_zero() {
            return Err(eyre!("interval cannot be zero"));
        }

        let mut perlin_rng = UniformRandomGen::new(rng.next_u32());
        let perlin_seed = rng.next_u32();

        let duration = duration.as_secs_f64();

        if duration < 0. {
            self.set_position(target_position, Coordinate::Abs)?;

            return Ok(());
        }

        let mut tween = FixedTweener::new(
            TweenPoint::from(start_position),
            TweenPoint::from(target_position),
            duration,
            options.tween.into_tween(),
            options.interval.0.as_secs_f64(),
        );

        let (direction_x, direction_y) = (target_position - start_position).normalize();
        let (perpendicular_x, perpendicular_y) = (-direction_y, direction_x);

        while !tween.is_finished() {
            let time = tween.current_time;
            let progress = (time / duration).min(1.0);

            let eased_progress = sigmoid(progress.mul_add(12., -6.));

            let noise_factor = eased_progress * options.perlin_scale;
            let noise = perlin_noise_1d(
                &mut perlin_rng,
                noise_factor.to_f32().unwrap_or_default(),
                perlin_seed,
            )
            .to_f64()
            .unwrap_or_default()
                * options.perlin_amplitude;

            let damping_factor = 1.0 - eased_progress.powi(3); // More easing as it approaches the end

            // Apply perpendicular noise
            let (noise_offset_x, noise_offset_y) = (
                perpendicular_x * noise * damping_factor,
                perpendicular_y * noise * damping_factor,
            );

            let tween_position: Point = tween.move_next().into();
            let position = tween_position + point(noise_offset_x, noise_offset_y);

            self.set_position(position, Coordinate::Abs)?;

            select! {
                () = cancellation_token.cancelled() => {
                    return Ok(());
                },
                () = sleep(options.interval.0) => {},
            }
        }

        self.set_position(target_position, Coordinate::Abs)?;

        Ok(())
    }
}

/// Options for clicking a mouse button.
///
/// ```ts
/// // Right-click 3 times with 100ms interval
/// await mouse.click({ button: Button.Right, amount: 3, interval: 0.1 });
/// ```
/// @extends PressOptions
#[options]
#[derive(Clone, Copy, Debug, FromJsObject)]
pub struct ClickOptions {
    /// @skip
    pub press: PressOptions,

    /// Number of times to click.
    #[default(mouse_defaults::CLICK_AMOUNT, ts = "1")]
    pub amount: i32,

    /// Delay between consecutive clicks, in seconds.
    #[default(mouse_defaults::CLICK_INTERVAL.into(), ts = "0")]
    pub interval: JsDuration,

    /// How long to hold each click, in seconds.
    #[default(mouse_defaults::CLICK_DURATION.into(), ts = "0")]
    pub duration: JsDuration,
}

impl Mouse {
    #[instrument(skip(self, cancellation_token))]
    pub async fn click(
        &self,
        options: ClickOptions,
        cancellation_token: CancellationToken,
    ) -> Result<()> {
        use enigo::Mouse;

        self.runtime.require_not_wayland()?;
        let coordinate = if options.press.relative_position {
            Coordinate::Rel
        } else {
            Coordinate::Abs
        };

        if let Some(position) = &options.press.position {
            self.set_position(position.0, coordinate)?;
        }

        for i in 0..options.amount {
            if options.duration.0.is_zero() {
                self.enigo
                    .lock()
                    .button(options.press.button.into(), enigo::Direction::Click)?;
            } else {
                let contains = {
                    let lock = self.pressed_buttons.lock();
                    lock.contains(&options.press.button)
                };

                if contains {
                    info!(
                        "button {} is already pressed, ignoring",
                        options.press.button
                    );
                } else {
                    self.enigo
                        .lock()
                        .button(options.press.button.into(), enigo::Direction::Press)?;
                }
                select! {
                    () = cancellation_token.cancelled() => {
                        // Release the button before cancelling
                        let release = self.enigo.lock().button(options.press.button.into(), enigo::Direction::Release);
                        if let Err(error) = release {
                            error!(%error, "failed to release mouse button on cancellation");
                        }
                        return Err(CommonError::Cancelled.into());
                    },
                    () = sleep(options.duration.0) => {},
                }
                self.enigo
                    .lock()
                    .button(options.press.button.into(), enigo::Direction::Release)?;
            }

            info!("removing {} from the pressed buttons", options.press.button);

            {
                let mut lock = self.pressed_buttons.lock();
                lock.shift_remove(&options.press.button);
            }

            if !options.interval.0.is_zero() && i + 1 < options.amount {
                select! {
                    () = cancellation_token.cancelled() => { return Err(CommonError::Cancelled.into()) },
                    () = sleep(options.interval.0) => {},
                }
            }
        }

        Ok(())
    }
}

/// Options for double-clicking a mouse button.
///
/// ```ts
/// // Double-click with a custom delay between clicks
/// await mouse.doubleClick({ delay: 0.1 });
/// ```
/// @extends ClickOptions
#[options]
#[derive(Clone, Copy, Debug, FromJsObject)]
pub struct DoubleClickOptions {
    /// @skip
    pub click: ClickOptions,

    /// Delay between the two clicks, in seconds.
    #[default(mouse_defaults::DOUBLE_CLICK_DELAY.into(), ts = "0.25")]
    pub delay: JsDuration,
}

impl Mouse {
    #[instrument(skip(self, cancellation_token))]
    pub async fn double_click(
        &self,
        options: DoubleClickOptions,
        cancellation_token: CancellationToken,
    ) -> Result<()> {
        self.runtime.require_not_wayland()?;
        self.click(options.click, cancellation_token.clone())
            .await?;
        select! {
            () = cancellation_token.cancelled() => { return Err(CommonError::Cancelled.into()) },
            () = sleep(options.delay.0) => {},
        }
        self.click(options.click, cancellation_token).await?;

        Ok(())
    }
}

/// Options for pressing (and holding) a mouse button.
///
/// ```ts
/// // Press the right button at a specific position
/// mouse.press({ button: Button.Right, position: new Point(100, 200) });
///
/// // Press at coordinates using PointLike shorthand
/// mouse.press({ button: Button.Left, position: {x: 50, y: 100} });
/// ```
#[options]
#[derive(Clone, Copy, Debug, FromJsObject)]
pub struct PressOptions {
    /// Mouse button to press.
    #[default(Button::Left)]
    pub button: Button,

    /// Position to move the cursor to before pressing.
    pub position: Option<JsPointLike>,

    /// Whether the position is relative to the current cursor position.
    pub relative_position: bool,
}

impl Mouse {
    #[instrument(skip(self))]
    pub fn press(&self, options: PressOptions) -> Result<()> {
        use enigo::Mouse;

        self.runtime.require_not_wayland()?;
        let contains = {
            let lock = self.pressed_buttons.lock();
            lock.contains(&options.button)
        };

        if contains {
            info!("button {} is already pressed, ignoring", options.button);

            return Ok(());
        }

        let coordinate = if options.relative_position {
            Coordinate::Rel
        } else {
            Coordinate::Abs
        };

        if let Some(position) = &options.position {
            self.set_position(position.0, coordinate)?;
        }

        self.enigo
            .lock()
            .button(options.button.into(), enigo::Direction::Press)?;

        info!("adding {} to the pressed buttons", options.button);

        {
            let mut lock = self.pressed_buttons.lock();
            lock.insert(options.button);
        }

        Ok(())
    }

    #[instrument(skip(self))]
    pub fn release(&self, button: Option<Button>) -> Result<()> {
        use enigo::Mouse;

        self.runtime.require_not_wayland()?;
        let button = if let Some(button) = button {
            let contains = {
                let lock = self.pressed_buttons.lock();
                lock.contains(&button)
            };

            if !contains {
                info!("button {button} is not pressed, ignoring");

                return Ok(());
            }

            button
        } else {
            let last_pressed_button = {
                let mut lock = self.pressed_buttons.lock();
                lock.pop()
            };

            if let Some(last_pressed_button) = last_pressed_button {
                info!("releasing last pressed button, {last_pressed_button}");

                last_pressed_button
            } else {
                info!("no pressed button, ignoring");

                return Ok(());
            }
        };

        self.enigo
            .lock()
            .button(button.into(), enigo::Direction::Release)?;

        info!("removing {} from the pressed buttons", button);

        {
            let mut lock = self.pressed_buttons.lock();
            lock.shift_remove(&button);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tokio_util::sync::CancellationToken;

    use super::{Mouse, Tween};
    use crate::{
        api::{
            mouse::{ButtonConditions, MoveOptions},
            point::point,
        },
        runtime::{Runtime, shared_rng::SharedRng},
    };

    #[test]
    #[ignore]
    fn position() {
        Runtime::test(|runtime| async {
            let mouse = Arc::new(Mouse::new(runtime).await.unwrap());
            let cancellation_token = CancellationToken::new();
            let rng = SharedRng::default();

            for target in [point(5000, 1000), point(7000, 800), point(4000, 1200)] {
                mouse
                    .move_(
                        target,
                        cancellation_token.clone(),
                        MoveOptions {
                            speed: 2000.,
                            tween: Tween::SineOut,
                            perlin_scale: 50.,
                            perlin_amplitude: 5.,
                            target_randomness: 10.,
                            ..Default::default()
                        },
                        rng.clone(),
                    )
                    .await
                    .unwrap();
            }
        });
    }

    #[test]
    #[ignore]
    fn wait_for_button() {
        Runtime::test(async |runtime| {
            let mouse = Arc::new(Mouse::new(runtime).await.unwrap());

            println!("Press any mouse button");
            let button = mouse
                .wait_for_button(
                    ButtonConditions {
                        button: None,
                        direction: None,
                    },
                    CancellationToken::new(),
                )
                .await
                .unwrap();
            println!("Done: {button:?}");
        });
    }
}

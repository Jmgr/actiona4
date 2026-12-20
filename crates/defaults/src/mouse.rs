//! Defaults for mouse actions.

use std::time::Duration;

pub const CLICK_AMOUNT: i32 = 1;
pub const CLICK_INTERVAL: Duration = Duration::ZERO;
pub const CLICK_DURATION: Duration = Duration::ZERO;
pub const DOUBLE_CLICK_DELAY: Duration = Duration::from_millis(250);
pub const MOVE_SPEED: f64 = 2000.0;
pub const PERLIN_SCALE: f64 = 50.0;
pub const PERLIN_AMPLITUDE: f64 = 5.0;
pub const TARGET_RANDOMNESS: f64 = 0.0;
pub const MOVE_INTERVAL: Duration = Duration::from_millis(10);

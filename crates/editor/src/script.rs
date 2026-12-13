use display_info::DisplayInfo;
use file_format::script::{Metadata, MonitorInfo};
use types::{point, rect, size};
use updater::collect_environment;

use crate::built_info;

pub fn save_metadata() -> Metadata {
    let monitors = DisplayInfo::all()
        .unwrap_or_default()
        .into_iter()
        .map(|display| MonitorInfo {
            rect: rect(
                point(display.x, display.y),
                size(display.width, display.height),
            ),
            scale_factor: (display.scale_factor.is_finite() && display.scale_factor > 0.0)
                .then_some(display.scale_factor),
            is_primary: display.is_primary,
        })
        .collect();

    Metadata {
        program: format!("actiona-{}", built_info::PKG_NAME),
        version: built_info::PKG_VERSION.to_owned(),
        environment: collect_environment(),
        monitors,
    }
}

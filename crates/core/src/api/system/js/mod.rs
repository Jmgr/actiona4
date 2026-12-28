#![allow(clippy::needless_pass_by_value)]

use std::path::Path;

use human_units::{
    FormatSize,
    si::{Frequency, Prefix},
};
use macros::{js_class, js_methods};
use rquickjs::{
    Ctx, Exception, JsLifetime, Result,
    atom::PredefinedAtom,
    class::{Trace, Tracer},
    prelude::{Func, Opt},
};
use tokio_util::task::TaskTracker;
use tracing::instrument;

use crate::{
    IntoJsResult,
    api::{
        js::classes::{SingletonClass, register_host_class, registration_target},
        system::{
            System,
            js::{
                cpu::JsCpu, hardware::JsHardware, memory::JsMemory, network::JsNetwork, os::JsOs,
                processes::JsProcesses, storage::JsStorage,
            },
        },
    },
    platform_info,
    runtime::WithUserData,
    types::display::display_with_type,
};

pub mod cpu;
pub mod hardware;
pub mod memory;
pub mod network;
pub mod os;
pub mod processes;
pub mod storage;

/// System information and power/session operations.
///
/// ```ts
/// const cpuUsage = await system.cpu.usage();
/// const memory = await system.memory.usage();
///
/// println(formatPercent(cpuUsage), formatBytes(memory.used));
/// ```
///
/// ```ts
/// const interfaces = await system.network.listInterfaces();
/// println(`interfaces: ${interfaces.length}`);
/// ```
/// @singleton
#[derive(Debug, JsLifetime)]
#[js_class]
pub struct JsSystem {
    inner: System,
}

impl SingletonClass<'_> for JsSystem {
    fn register_dependencies(ctx: &Ctx<'_>) -> Result<()> {
        register_host_class::<JsCpu>(ctx)?;
        register_host_class::<JsHardware>(ctx)?;
        register_host_class::<JsMemory>(ctx)?;
        register_host_class::<JsNetwork>(ctx)?;
        register_host_class::<JsOs>(ctx)?;
        register_host_class::<JsProcesses>(ctx)?;
        register_host_class::<JsStorage>(ctx)?;

        let target = registration_target(ctx);
        target.set("formatFrequency", Func::from(format_frequency))?;
        target.set("formatPercent", Func::from(format_percent))?;
        target.set("formatBytes", Func::from(format_bytes))?;
        Ok(())
    }
}

impl<'js> Trace<'js> for JsSystem {
    fn trace<'a>(&self, _tracer: Tracer<'a, 'js>) {}
}

impl JsSystem {
    /// @skip
    #[instrument(skip_all)]
    pub async fn new(task_tracker: TaskTracker) -> super::Result<Self> {
        Ok(Self {
            inner: System::new(task_tracker).await?,
        })
    }
}

#[js_methods]
impl JsSystem {
    /// Cpu information
    #[get]
    #[must_use]
    pub fn cpu(&self) -> JsCpu {
        JsCpu::new(self.inner.cpu())
    }

    /// Hardware information
    #[get]
    #[must_use]
    pub fn hardware(&self) -> JsHardware {
        JsHardware::new(self.inner.hardware())
    }

    /// Memory information
    #[get]
    #[must_use]
    pub fn memory(&self) -> JsMemory {
        JsMemory::new(self.inner.memory())
    }

    /// Network information
    #[get]
    #[must_use]
    pub fn network(&self) -> JsNetwork {
        JsNetwork::new(self.inner.network())
    }

    /// Os information
    #[get]
    #[must_use]
    pub fn os(&self) -> JsOs {
        JsOs::new(self.inner.os())
    }

    /// Current platform: `"x11"`, `"xwayland"`, `"wayland"`, or `"windows"`
    #[get]
    #[must_use]
    pub fn platform(&self, ctx: Ctx<'_>) -> String {
        ctx.user_data().platform().to_string()
    }

    /// Returns true if the current OS is Linux
    #[prop]
    #[must_use]
    pub const fn is_linux() -> bool {
        platform_info::is_linux()
    }

    /// Returns true if the current OS is a Unix
    #[prop]
    #[must_use]
    pub const fn is_unix() -> bool {
        platform_info::is_unix()
    }

    /// Returns true if the current OS is Windows
    #[prop]
    #[must_use]
    pub const fn is_windows() -> bool {
        platform_info::is_windows()
    }

    /// Processes information
    #[get]
    #[must_use]
    pub fn processes(&self) -> JsProcesses {
        JsProcesses::new(self.inner.processes())
    }

    /// Storage information
    #[get]
    #[must_use]
    pub fn storage(&self) -> JsStorage {
        JsStorage::new(self.inner.storage())
    }

    pub fn shutdown(&self, ctx: Ctx<'_>, force: Opt<bool>) -> Result<()> {
        let force = force.unwrap_or_default();

        System::shutdown(force).into_js_result(&ctx)?;

        Ok(())
    }

    pub fn reboot(&self, ctx: Ctx<'_>, force: Opt<bool>) -> Result<()> {
        let force = force.unwrap_or_default();

        System::reboot(force).into_js_result(&ctx)?;

        Ok(())
    }

    pub fn logout(&self, ctx: Ctx<'_>, force: Opt<bool>) -> Result<()> {
        let force = force.unwrap_or_default();

        System::logout(force).into_js_result(&ctx)?;

        Ok(())
    }

    pub fn hibernate(&self, ctx: Ctx<'_>) -> Result<()> {
        System::hibernate().into_js_result(&ctx)?;

        Ok(())
    }

    pub fn sleep(&self, ctx: Ctx<'_>) -> Result<()> {
        System::sleep().into_js_result(&ctx)?;

        Ok(())
    }

    /// Opens a file, folder or URL with the default application or the program specified by `withApp`.
    /// Include the URL scheme. Returns without waiting for the application to close.
    /// ```ts
    /// system.open("https://example.com");
    /// system.open("mailto:hello@example.com");
    /// ```
    pub fn open(&self, ctx: Ctx<'_>, path: String, with_app: Opt<Option<String>>) -> Result<()> {
        System::open(path.as_ref(), with_app.0.flatten().as_deref()).into_js_result(&ctx)?;

        Ok(())
    }

    /// Opens a file or folder in the default application or the program specified by `withApp`.
    /// Returns without waiting for the application to close.
    /// ```ts
    /// const path = `${standardPaths.home}/preview.png`;
    /// await vars.image.save(path);
    /// system.openPath(path);
    /// ```
    pub fn open_path(
        &self,
        ctx: Ctx<'_>,
        path: String,
        with_app: Opt<Option<String>>,
    ) -> Result<()> {
        // Opt accepts an omitted argument and Option accepts an explicit undefined.
        System::open_path(Path::new(&path), with_app.0.flatten().as_deref())
            .into_js_result(&ctx)?;

        Ok(())
    }

    /// Returns a string representation of the `system` singleton.
    #[qjs(rename = PredefinedAtom::ToString)]
    #[must_use]
    pub fn to_string_js(&self) -> String {
        display_with_type("System", &self.inner)
    }
}

/// Formats a frequency value in Hz using SI prefixes.
///
/// ```ts
/// formatFrequency(40000);    // "40 kHz"
/// formatFrequency(3400000);  // "3.4 MHz"
/// ```
pub fn format_frequency(ctx: Ctx<'_>, frequency: u64) -> Result<String> {
    Ok(Frequency::try_with_si_prefix(frequency, Prefix::None)
        .map_err(|_| Exception::throw_range(&ctx, "out of range"))?
        .to_string())
}

/// Formats a percentage value and appends `%`.
///
/// ```ts
/// formatPercent(50);          // "50%"
/// formatPercent(50.005);      // "50.01%"
/// formatPercent(12.3456, 1);  // "12.3%"
/// ```
pub fn format_percent(ctx: Ctx<'_>, percent: f64, precision: Opt<u32>) -> Result<String> {
    let precision = precision
        .0
        .unwrap_or(2)
        .try_into()
        .map_err(|_| Exception::throw_range(&ctx, "out of range"))?;

    let mut s = format!("{percent:.precision$}");
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_owned();
    }

    Ok(format!("{s}%"))
}

/// Formats a byte size using human-readable units.
///
/// ```ts
/// formatBytes(42000);        // "42 kB"
/// formatBytes(1048576);      // "1.05 MB"
/// ```
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    bytes.format_size().to_string()
}

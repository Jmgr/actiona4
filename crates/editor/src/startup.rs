#[cfg(any(test, target_os = "linux"))]
use std::path::Path;
use std::{ffi::OsString, path::PathBuf};

use color_eyre::{
    Result,
    eyre::{bail, eyre},
};

pub enum Mode {
    Editor(Option<PathBuf>),
    ScriptUi(String),
    #[cfg(target_os = "linux")]
    Text(PathBuf),
}

pub fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Mode> {
    let Some(first) = args.next() else {
        return Ok(Mode::Editor(None));
    };
    if first == "--script-ui" {
        let key = args
            .next()
            .and_then(|key| key.into_string().ok())
            .filter(|key| !key.is_empty() && args.next().is_none())
            .ok_or_else(|| eyre!("Expected one script UI connection key"))?;
        return Ok(Mode::ScriptUi(key));
    }
    let path = PathBuf::from(if first == "--" {
        args.next()
            .ok_or_else(|| eyre!("Expected a document path"))?
    } else {
        first
    });
    if args.next().is_some() {
        bail!("Expected a single document path");
    }
    let extension = path.extension().unwrap_or_default();
    if extension.eq_ignore_ascii_case("actiona") {
        return Ok(Mode::Editor(Some(path)));
    }
    #[cfg(target_os = "linux")]
    if extension.eq_ignore_ascii_case("ts") || extension.eq_ignore_ascii_case("js") {
        return Ok(Mode::Text(path));
    }
    bail!("Unsupported document: {}", path.display())
}

/// Ask for a text editor explicitly. A file's own MIME handler may run scripts.
#[cfg(target_os = "linux")]
pub fn open_text(path: &Path) -> Result<()> {
    use gio::prelude::AppInfoExt as _;

    if !path.is_file() {
        bail!("Expected an existing text file: {}", path.display());
    }
    let editor = gio::AppInfo::default_for_type("text/plain", false)
        .ok_or_else(|| eyre!("No default text editor is configured"))?;
    editor.launch(&[gio::File::for_path(path)], None::<&gio::AppLaunchContext>)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::iter;

    use super::*;

    #[test]
    fn script_ui_requires_exactly_one_key() {
        for args in [
            &["--script-ui"][..],
            &["--script-ui", ""],
            &["--script-ui", "key", "extra"],
        ] {
            assert!(parse(args.iter().map(OsString::from)).is_err());
        }
        assert!(
            matches!(parse(["--script-ui", "key"].map(OsString::from).into_iter()).unwrap(),
            Mode::ScriptUi(key) if key == "key")
        );
    }

    #[test]
    fn documents_open_for_editing() {
        assert!(matches!(parse(iter::empty()).unwrap(), Mode::Editor(None)));
        assert!(
            matches!(parse(["--", "-a b.ACTIONA"].map(OsString::from).into_iter()).unwrap(),
            Mode::Editor(Some(path)) if path == Path::new("-a b.ACTIONA"))
        );
        assert!(parse(iter::once("unknown".into())).is_err());
        #[cfg(target_os = "linux")]
        for name in ["script.ts", "script.JS"] {
            assert!(matches!(
                parse(iter::once(name.into())).unwrap(),
                Mode::Text(_)
            ));
        }
    }
}

use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "xtask", version, about = "Workspace automation tasks")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Build signed Actiona AppImage (Linux only).
    #[cfg(unix)]
    AppImage,
    /// Build unsigned Actiona AppImage (Linux only).
    #[cfg(unix)]
    AppImageNoSign,
    /// Check that the Actiona AppImage initializes in a clean container (Linux only, needs Docker).
    #[cfg(unix)]
    AppImageSmokeTest,
    /// Generate rustdoc JSON and TypeScript declaration files.
    Doc,
    /// Lint and type-check end-to-end TypeScript scripts and shared declarations.
    LintTs,
    /// Cross-compile the workspace for Windows and run clippy on it (Linux only).
    #[cfg(unix)]
    LintWindows,
    /// Report release binary sizes before and after stripping temporary copies.
    #[cfg(unix)]
    ReleaseSize,
    /// Generate Breakpad symbol files (.sym) and strip release binaries.
    Symbols,
    /// Symbolicate a crash dump archive or loose minidump using the release symbol files.
    Symbolicate {
        /// Path to the .zip archive or .dmp file to analyse.
        dump: PathBuf,
    },
    #[cfg(windows)]
    /// Build the Actiona installer with Inno Setup.
    Installer,
    #[cfg(windows)]
    /// Build the Actiona installer without signing.
    InstallerNoSign,
    #[cfg(windows)]
    /// Install the unsigned Actiona installer and run end-to-end tests.
    InstallerE2e,
    #[cfg(windows)]
    /// Build Actiona zip archive.
    Archive,
    #[cfg(windows)]
    /// Build unsigned Actiona zip archive.
    ArchiveNoSign,
    #[cfg(windows)]
    /// Sign the packaged release executables with signtool.
    SignBinaries,
}

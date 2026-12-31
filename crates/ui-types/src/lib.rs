//! Shared UI descriptions and results for native dialogs and script windows.

mod message_box;

pub use message_box::{
    ButtonLabels, MessageBoxButtons, MessageBoxFormat, MessageBoxIcon, MessageBoxOptions,
    MessageBoxResult,
};

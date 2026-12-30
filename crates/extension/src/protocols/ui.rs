use std::collections::BTreeMap;

use macros::rpc_protocol;
use serde::{Deserialize, Serialize};
use ui_types::{MessageBoxFormat, MessageBoxOptions, MessageBoxResult};
use uuid::Uuid;

use super::pixels::RgbaPixels;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum WindowDescription {
    MessageBox(MessageBoxOptions<MessageBody>),
    Show { title: String, content: ShowContent },
}

/// Only the images referenced by the message cross the wire.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct MessageBody {
    pub format: MessageBoxFormat,
    pub source: String,
    pub images: BTreeMap<String, RgbaPixels>,
}

/// An owned snapshot. No script objects, paths or callbacks cross the wire.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum ShowContent {
    Text(String),
    Image(RgbaPixels),
}

#[rpc_protocol]
#[derive(Debug)]
pub trait UiProtocol {
    /// Returns as soon as the window is created.
    #[host_call]
    async fn open(id: Uuid, description: WindowDescription) -> Result<(), String>;

    #[host_call]
    async fn close(id: Uuid);

    /// Dismissal is independent of the creation RPC's deadline.
    #[extension_call]
    async fn dismissed(id: Uuid, result: MessageBoxResult);
}

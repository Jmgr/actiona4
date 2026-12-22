use std::{
    collections::HashMap,
    fs::File,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

use action_definition::tree::ActionTree;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tempfile::NamedTempFile;
use tokio::{
    sync::mpsc,
    task::{JoinError, spawn_blocking},
};
use types::{Rect, platform::EnvironmentInfo};
use uuid::Uuid;

use crate::database::{self, AttachmentDetails, AttachmentState, CopyProgress, Database};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Database(#[from] database::Error),
    #[error("invalid script document: {0}")]
    InvalidDocument(#[from] serde_json::Error),
    #[error("could not serialize script document: {0}")]
    SerializeDocument(#[source] serde_json::Error),
    #[error("unsupported script document version {actual}, expected {expected}")]
    UnsupportedVersion { actual: u32, expected: u32 },
    #[error(transparent)]
    Worker(#[from] JoinError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Persist(#[from] tempfile::PersistError),
    #[error("choose a destination before saving an untitled script")]
    Untitled,
    #[error("missing or undeclared attachment {0}")]
    UnknownAttachment(Uuid),
    #[error("attachment is staging")]
    StagingAttachment,
    #[error("can't save a copy over current file")]
    CopyOverCurrentFile,
    #[error("invalid save destination: {}", .0.display())]
    InvalidDestination(PathBuf),
}

/// Version of the script document stored inside the SQLite container.
pub const FORMAT_VERSION: u32 = 0;

/// Identifies the app and environment that saved the script.
#[derive(Debug, Deserialize, Serialize)]
pub struct Metadata {
    pub program: String,
    pub version: String,
    pub environment: EnvironmentInfo,
    pub monitors: Vec<MonitorInfo>,
}

/// Monitor dimensions and desktop position in the display backend's coordinate space.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct MonitorInfo {
    pub rect: Rect,
    pub scale_factor: Option<f32>,
    pub is_primary: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum AttachmentKind {
    // Always saved as utf8
    Text {
        grapheme_count: usize,
    },

    // Image
    Image {
        width: usize,
        height: usize,
        thumbnail: Option<Uuid>,
    },

    // Thumbnail
    Thumbnail {
        width: usize,
        height: usize,
    },

    Raw,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Attachment {
    // Friendly name provided by the user
    name: String,
    filename: Option<String>,
    kind: AttachmentKind,
}

pub type Attachments = HashMap<Uuid, Attachment>;

trait ScriptDocumentContent {}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ScriptContent {
    pub actions: ActionTree,
    pub attachments: Attachments,
}

impl ScriptContent {
    pub fn decode_snapshot(bytes: &[u8]) -> Result<Self, Error> {
        Ok(serde_json::from_slice(bytes)?)
    }
}

/// Captures the editor's current tree separately from the last saved document.
pub struct ExecutionSnapshot {
    content: ScriptContent,
    database: Option<database::ReadOnlyDatabase>,
}

impl ExecutionSnapshot {
    pub fn encode(self) -> Result<(Vec<u8>, SnapshotResources), Error> {
        let bytes = serde_json::to_vec(&self.content).map_err(Error::SerializeDocument)?;
        let mut chunks = HashMap::new();
        if let Some(source) = &self.database {
            for &id in self.content.attachments.keys() {
                let details = source.get_attachment_details(id)?;
                if !matches!(details.state, AttachmentState::Ready { .. }) {
                    return Err(Error::StagingAttachment);
                }
                chunks.insert(id, details.chunks);
            }
        }
        Ok((
            bytes,
            SnapshotResources {
                database: self.database,
                chunks,
            },
        ))
    }
}

/// Keep the original file open across Save As and path replacement. Only
/// attachment IDs declared in the captured document are visible to the worker.
pub struct SnapshotResources {
    database: Option<database::ReadOnlyDatabase>,
    chunks: HashMap<Uuid, i64>,
}

impl SnapshotResources {
    pub fn chunk(&self, id: Uuid, index: u64) -> Result<Option<Vec<u8>>, Error> {
        let count = self.chunks.get(&id).ok_or(Error::UnknownAttachment(id))?;
        let Ok(index) = i64::try_from(index) else {
            return Ok(None);
        };
        if index >= *count {
            return Ok(None);
        }
        let source = self.database.as_ref().ok_or(Error::Untitled)?;
        source
            .attachment_chunk(id, index)?
            .map(Some)
            .ok_or(Error::UnknownAttachment(id))
    }
}

impl ScriptDocumentContent for ScriptContent {}
impl ScriptDocumentContent for &ScriptContent {}

// Load owns the action tree. Save borrows it from the shared snapshot.
#[derive(Deserialize, Serialize)]
struct ScriptDocument<T: ScriptDocumentContent> {
    format_version: u32,
    metadata: Metadata,
    content: T,
}

impl ScriptDocument<ScriptContent> {
    fn decode(json: &Value) -> Result<Self, Error> {
        #[derive(Deserialize)]
        struct Header {
            format_version: u32,
        }

        // Check the version before decoding fields whose layout can change between versions.
        let Header { format_version } = Header::deserialize(json)?;
        if format_version != FORMAT_VERSION {
            return Err(Error::UnsupportedVersion {
                actual: format_version,
                expected: FORMAT_VERSION,
            });
        }

        Ok(Self::deserialize(json)?)
    }
}

impl<'a> ScriptDocument<&'a ScriptContent> {
    const fn for_save(content: &'a ScriptContent, metadata: Metadata) -> Self {
        Self {
            format_version: FORMAT_VERSION,
            metadata,
            content,
        }
    }

    fn encode(&self) -> Result<Value, Error> {
        serde_json::to_value(self).map_err(Error::SerializeDocument)
    }
}

struct SavedFile {
    path: PathBuf,
    metadata: Metadata,
    // Preserve the original JSON for the next save conflict check.
    document_json: Arc<Value>,
}

impl SavedFile {
    fn new(path: PathBuf, metadata: Metadata, document_json: Value) -> Self {
        Self {
            path,
            metadata,
            document_json: Arc::new(document_json),
        }
    }
}

#[derive(Default)]
pub struct Script {
    // A blocking save task can share the action tree without cloning it.
    content: Arc<ScriptContent>,
    saved_file: Option<SavedFile>,
}

pub enum SaveProgress {
    Serializing,
    Copying(CopyProgress),
    Writing,
}

pub enum LoadProgress {
    Reading,
    Deserializing,
}

pub struct AttachmentProgress {
    pub done: u64,
    pub total: u64,
}

impl Script {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn into_content(self) -> ScriptContent {
        Arc::unwrap_or_clone(self.content)
    }

    pub fn execution_snapshot(&self, actions: ActionTree) -> Result<ExecutionSnapshot, Error> {
        let attachments = self.content.attachments.clone();
        // Pin the file at capture time. Leave the metadata queries and
        // serialization to the background snapshot encoder.
        let database = if attachments.is_empty() {
            None
        } else {
            Some(Database::open_read_only(
                self.path().ok_or(Error::Untitled)?,
            )?)
        };
        Ok(ExecutionSnapshot {
            content: ScriptContent {
                actions,
                attachments,
            },
            database,
        })
    }

    #[must_use]
    pub fn actions(&self) -> &ActionTree {
        &self.content.actions
    }

    #[must_use]
    pub fn actions_mut(&mut self) -> &mut ActionTree {
        &mut Arc::make_mut(&mut self.content).actions
    }

    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.saved_file.as_ref().map(|file| file.path.as_path())
    }

    /// Returns the app and environment recorded in the last loaded or saved file.
    #[must_use]
    pub fn metadata(&self) -> Option<&Metadata> {
        self.saved_file.as_ref().map(|file| &file.metadata)
    }

    pub async fn load(
        path: &Path,
        progress: Option<mpsc::UnboundedSender<LoadProgress>>,
    ) -> Result<Self, Error> {
        let path = path.to_path_buf();

        spawn_blocking(move || {
            if let Some(progress) = &progress {
                let _ = progress.send(LoadProgress::Reading);
            }
            let database = Database::open_read_only(&path)?;
            let document_json = database.get_document()?;

            if let Some(progress) = &progress {
                let _ = progress.send(LoadProgress::Deserializing);
            }
            let document = ScriptDocument::decode(&document_json)?;

            Ok(Self {
                content: Arc::new(document.content),
                saved_file: Some(SavedFile::new(path, document.metadata, document_json)),
            })
        })
        .await?
    }

    pub async fn save(
        &mut self,
        metadata: Metadata,
        progress: mpsc::UnboundedSender<SaveProgress>,
    ) -> Result<(), Error> {
        let file = self.saved_file.as_ref().ok_or(Error::Untitled)?;
        let path = file.path.clone();
        let baseline = Arc::clone(&file.document_json);
        let content = Arc::clone(&self.content);

        let file = spawn_blocking(move || -> Result<SavedFile, Error> {
            let _ = progress.send(SaveProgress::Serializing);
            let document = ScriptDocument::for_save(&content, metadata);
            let document_json = document.encode()?;

            let _ = progress.send(SaveProgress::Writing);
            let database = Database::open_read_write(&path)?;
            database.update_document_if_unchanged(&baseline, &document_json)?;

            Ok(SavedFile::new(path, document.metadata, document_json))
        })
        .await??;

        self.saved_file = Some(file);
        Ok(())
    }

    /// Also recognizes links and alternate spellings of the open file.
    async fn is_current_file(&self, destination: &Path) -> Result<bool, Error> {
        let Some(source) = self.path() else {
            return Ok(false);
        };
        if source == destination {
            return Ok(true);
        }
        let source = source.to_owned();
        let destination = destination.to_owned();
        spawn_blocking(move || {
            // A new destination has no identity yet. Propagate other errors
            // rather than treating an inaccessible file as safe to overwrite.
            match destination.metadata() {
                Ok(metadata) if metadata.is_file() => {
                    Ok(same_file::is_same_file(source, destination)?)
                }
                Ok(_) => Err(Error::InvalidDestination(destination)),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
                Err(error) => Err(error.into()),
            }
        })
        .await?
    }

    pub async fn save_as(
        &mut self,
        path: &Path,
        allow_overwrite: bool,
        metadata: Metadata,
        progress: mpsc::UnboundedSender<SaveProgress>,
    ) -> Result<(), Error> {
        if self.is_current_file(path).await? {
            // Saving back to the current path still needs the in-place conflict check.
            return self.save(metadata, progress).await;
        }

        let file = self
            .write_to_path(path, allow_overwrite, metadata, progress)
            .await?;
        self.saved_file = Some(file);
        Ok(())
    }

    pub async fn save_copy_as(
        &self,
        path: &Path,
        allow_overwrite: bool,
        metadata: Metadata,
        progress: mpsc::UnboundedSender<SaveProgress>,
    ) -> Result<(), Error> {
        if self.is_current_file(path).await? {
            return Err(Error::CopyOverCurrentFile);
        }

        self.write_to_path(path, allow_overwrite, metadata, progress)
            .await?;
        Ok(())
    }

    pub async fn add_attachment_from_file(
        &self,
        path: &Path,
        progress: mpsc::UnboundedSender<AttachmentProgress>,
    ) -> Result<Uuid, Error> {
        let attachment_path = path.to_path_buf();
        let file = self.saved_file.as_ref().ok_or(Error::Untitled)?;
        let path = file.path.clone();

        spawn_blocking(move || -> Result<Uuid, Error> {
            let attachment_file = File::open(&attachment_path)?;
            let attachment_size = attachment_file.metadata()?.len();

            let database = Database::open_read_write(&path)?;

            let _ = progress.send(AttachmentProgress {
                done: 0,
                total: attachment_size,
            });

            let uuid = database.write_attachment(
                attachment_file,
                Some(&|done| {
                    let _ = progress.send(AttachmentProgress {
                        done,
                        total: attachment_size,
                    });
                }),
            )?;

            Ok(uuid)
        })
        .await?
    }

    pub async fn read_attachment(
        &self,
        attachment_id: Uuid,
        output: impl Write + Send + 'static,
        progress: mpsc::UnboundedSender<AttachmentProgress>,
    ) -> Result<(), Error> {
        let file = self.saved_file.as_ref().ok_or(Error::Untitled)?;
        let path = file.path.clone();

        spawn_blocking(move || -> Result<(), Error> {
            let database = Database::open_read_only(&path)?;
            let details = database.get_attachment_details(attachment_id)?;

            let AttachmentState::Ready { size, .. } = details.state else {
                return Err(Error::StagingAttachment);
            };

            database.read_attachment(
                attachment_id,
                output,
                Some(&|done| {
                    let _ = progress.send(AttachmentProgress { done, total: size });
                }),
            )?;

            Ok(())
        })
        .await?
    }

    pub async fn get_attachment_details(
        &self,
        attachment_id: Uuid,
    ) -> Result<AttachmentDetails, Error> {
        let file = self.saved_file.as_ref().ok_or(Error::Untitled)?;
        let path = file.path.clone();

        spawn_blocking(move || -> Result<AttachmentDetails, Error> {
            let database = Database::open_read_only(&path)?;

            Ok(database.get_attachment_details(attachment_id)?)
        })
        .await?
    }

    async fn write_to_path(
        &self,
        path: &Path,
        allow_overwrite: bool,
        metadata: Metadata,
        progress: mpsc::UnboundedSender<SaveProgress>,
    ) -> Result<SavedFile, Error> {
        let path = path.to_path_buf();
        let source_path = self.path().map(Path::to_path_buf);
        let content = Arc::clone(&self.content);

        spawn_blocking(move || -> Result<SavedFile, Error> {
            let parent = path
                .parent()
                .ok_or_else(|| Error::InvalidDestination(path.clone()))?;
            // Stage beside the destination so publication stays on the same filesystem.
            let directory = if parent.as_os_str().is_empty() {
                Path::new(".")
            } else {
                parent
            };
            let file = NamedTempFile::new_in(directory)?;

            let _ = progress.send(SaveProgress::Serializing);
            let document = ScriptDocument::for_save(&content, metadata);
            let document_json = document.encode()?;

            let database = if let Some(source_path) = source_path {
                // Copy the database first to preserve attachment IDs and chunks.
                let source = Database::open_read_only(&source_path)?;
                source.backup_to(
                    file.path(),
                    Some(&|copy| {
                        let _ = progress.send(SaveProgress::Copying(copy));
                    }),
                )?;
                Database::open_read_write(file.path())?
            } else {
                Database::create(file.path())?
            };

            let _ = progress.send(SaveProgress::Writing);
            database.set_document(&document_json)?;
            // SQLite's open file handle can block the rename on Windows.
            drop(database);
            file.as_file().sync_all()?;

            if allow_overwrite {
                file.persist(&path)?;
            } else {
                // The destination may have appeared while the database was being copied.
                file.persist_noclobber(&path)?;
            }

            #[cfg(target_os = "linux")]
            File::open(directory)?.sync_all()?;

            Ok(SavedFile::new(path, document.metadata, document_json))
        })
        .await?
    }
}

#[cfg(test)]
mod tests;

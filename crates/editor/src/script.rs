use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::Arc,
};

use action_definition::tree::ActionTree;
use color_eyre::{Result, eyre::eyre};
use file_format::{Database, database::CopyProgress};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tempfile::NamedTempFile;
use tokio::{sync::mpsc, task::spawn_blocking};

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct ScriptData {
    //
}

#[derive(Serialize, Deserialize)]
struct ScriptDocument {
    data: ScriptData,
    actions: ActionTree,
}

pub struct Script {
    // The save worker can share an immutable snapshot of the action tree.
    document: Arc<ScriptDocument>,
    path: PathBuf,
    // Keep the last persisted JSON as the baseline for the next conflict check.
    saved_document: Arc<Value>,
}

// TODO:
// - custom error enum
// - add script data
// - save/load attachments
// - progress report (especially for attachments)

pub enum SaveProgress {
    Serializing,
    Copying { copied_pages: u32, total_pages: u32 },
    Writing,
    Done,
}

pub enum LoadProgress {
    Reading,
    Deserializing,
    Done,
}

impl Script {
    pub async fn load(
        path: &Path,
        progress_sender: mpsc::UnboundedSender<LoadProgress>,
    ) -> Result<Self> {
        let path = path.to_path_buf();

        spawn_blocking(move || {
            let _ = progress_sender.send(LoadProgress::Reading);
            let database = Database::open_read_only(&path)?;
            let saved_document = database.get_document()?;
            let _ = progress_sender.send(LoadProgress::Deserializing);
            let document: ScriptDocument = serde_json::from_value(saved_document.clone())?;
            let _ = progress_sender.send(LoadProgress::Done);

            Ok(Self {
                document: Arc::new(document),
                path,
                saved_document: Arc::new(saved_document),
            })
        })
        .await?
    }

    pub async fn save(
        &mut self,
        progress_sender: mpsc::UnboundedSender<SaveProgress>,
    ) -> Result<()> {
        let path = self.path.clone();
        let snapshot = Arc::clone(&self.document);
        let baseline = Arc::clone(&self.saved_document);

        let saved = spawn_blocking(move || -> Result<Value> {
            let _ = progress_sender.send(SaveProgress::Serializing);
            let document = serde_json::to_value(snapshot.as_ref())?;
            let _ = progress_sender.send(SaveProgress::Writing);
            let database = Database::open_read_write(&path)?;

            database.update_document_if_unchanged(baseline.as_ref(), &document)?;

            // TODO: save attachments

            let _ = progress_sender.send(SaveProgress::Done);

            Ok(document)
        })
        .await??;

        self.saved_document = Arc::new(saved);
        Ok(())
    }

    pub async fn save_as(
        &mut self,
        path: &Path,
        allow_overwrite: bool,
        progress_sender: mpsc::UnboundedSender<SaveProgress>,
    ) -> Result<()> {
        if self.path == path {
            // Saving back to the current path still needs the in-place conflict check.
            return self.save(progress_sender).await;
        }

        let document = self
            .save_to_database(path, allow_overwrite, progress_sender)
            .await?;

        self.path = path.to_path_buf();
        self.saved_document = Arc::new(document);
        Ok(())
    }

    pub async fn save_copy_as(
        &self,
        path: &Path,
        allow_overwrite: bool,
        progress_sender: mpsc::UnboundedSender<SaveProgress>,
    ) -> Result<()> {
        if self.path == path {
            return Err(eyre!("can't save a copy over current file"));
        }

        self.save_to_database(path, allow_overwrite, progress_sender)
            .await?;

        Ok(())
    }

    fn temporary_file_for(path: &Path) -> Result<NamedTempFile> {
        let parent = path
            .parent()
            .ok_or_else(|| eyre!("invalid save destination: {}", path.display()))?;

        // Stage beside the destination so the final rename stays on the same filesystem.
        // A bare filename has an empty parent path and belongs in the current directory.
        let directory = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };

        Ok(NamedTempFile::new_in(directory)?)
    }

    async fn save_to_database(
        &self,
        path: &Path,
        allow_overwrite: bool,
        progress_sender: mpsc::UnboundedSender<SaveProgress>,
    ) -> Result<Value> {
        let path = path.to_path_buf();
        let source_path = self.path.clone();
        let snapshot = Arc::clone(&self.document);

        spawn_blocking(move || -> Result<Value> {
            let file = Self::temporary_file_for(&path)?;
            let _ = progress_sender.send(SaveProgress::Serializing);
            let document = serde_json::to_value(snapshot.as_ref())?;

            // Copy the database first to preserve attachment IDs and chunks.
            let database = Database::open_read_only(&source_path)?;
            database.backup_to(
                file.path(),
                Some(|progress: CopyProgress| {
                    let _ = progress_sender.send(SaveProgress::Copying {
                        copied_pages: progress.copied_pages,
                        total_pages: progress.total_pages,
                    });
                }),
            )?;
            drop(database);

            let _ = progress_sender.send(SaveProgress::Writing);
            let database = Database::open_read_write(file.path())?;
            database.set_document(&document)?;
            // SQLite's open file handle can block the rename on Windows.
            drop(database);

            file.as_file().sync_all()?;

            if allow_overwrite {
                file.persist(&path)?;
            } else {
                // The destination may have appeared while the database was being copied.
                file.persist_noclobber(&path)?;
            }

            #[cfg(linux)]
            {
                let parent = path
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .unwrap_or(Path::new("."));

                File::open(parent)?.sync_all()?;
            }

            let _ = progress_sender.send(SaveProgress::Done);

            Ok(document)
        })
        .await?
    }
}

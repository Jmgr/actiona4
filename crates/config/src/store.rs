use std::{io::ErrorKind, path::PathBuf, sync::Arc};

use color_eyre::Result;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use tokio::fs;

#[derive(Debug)]
struct StoreInner<T> {
    value: RwLock<T>,
    directory: PathBuf,
    filename: &'static str,
}

#[derive(Debug)]
pub struct Store<T> {
    inner: Arc<StoreInner<T>>,
}

impl<T> Clone for Store<T> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<T> Store<T>
where
    T: Serialize + for<'de> Deserialize<'de> + Default + Send + Sync,
{
    #[must_use]
    pub fn new(directory: PathBuf, filename: &'static str) -> Self {
        Self {
            inner: Arc::new(StoreInner {
                value: RwLock::default(),
                directory,
                filename,
            }),
        }
    }

    #[must_use]
    pub fn path(&self) -> PathBuf {
        self.inner.directory.join(self.inner.filename)
    }

    pub async fn load(&self) -> Result<()> {
        let contents = match fs::read_to_string(&self.path()).await {
            Ok(contents) => contents,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(());
            }
            Err(error) => return Err(error.into()),
        };

        // Report obsolete or misspelled fields without logging their values.
        let parsed = serde_ignored::deserialize(toml::Deserializer::parse(&contents)?, |field| {
            eprintln!(
                "Warning: ignoring unknown field `{}` in {}",
                field.to_string().escape_debug(),
                self.inner.filename,
            );
        })?;
        *self.inner.value.write() = parsed;

        Ok(())
    }

    pub async fn save(&self) -> Result<()> {
        fs::create_dir_all(&self.inner.directory).await?;
        let serialized_value = toml::to_string(&*self.inner.value.read())?;
        self.write_serialized(&serialized_value).await
    }

    /// Persists a replacement value before publishing it to readers.
    ///
    /// Callers must serialize writes to the same file.
    pub async fn replace(&self, value: T) -> Result<()> {
        fs::create_dir_all(&self.inner.directory).await?;
        let serialized_value = toml::to_string(&value)?;
        self.write_serialized(&serialized_value).await?;
        *self.inner.value.write() = value;
        Ok(())
    }

    async fn write_serialized(&self, serialized_value: &str) -> Result<()> {
        let temporary_filepath = self
            .inner
            .directory
            .join(format!("{}.tmp", self.inner.filename));

        fs::write(&temporary_filepath, serialized_value).await?;
        fs::rename(temporary_filepath, self.path()).await?;

        Ok(())
    }

    pub fn with<R>(&self, operation: impl FnOnce(&T) -> R) -> R {
        let value_guard = self.inner.value.read();

        operation(&value_guard)
    }

    pub async fn with_mut<R>(&self, operation: impl FnOnce(&mut T) -> R + Send) -> Result<R>
    where
        R: Send,
    {
        let result = {
            let mut value_guard = self.inner.value.write();
            operation(&mut value_guard)
        };

        self.save().await?;

        Ok(result)
    }
}

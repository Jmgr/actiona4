use std::{
    io::{Read, Write},
    path::Path,
    str::FromStr,
};

use const_format::formatcp;
use jiff::Timestamp;
use parking_lot::Mutex;
use rusqlite::{
    Connection, MAIN_DB, OpenFlags, OptionalExtension, TransactionBehavior,
    backup::Progress,
    ffi::{Error as SqliteError, SQLITE_READONLY},
    params,
    types::FromSql,
};
use rusqlite_migration::{M, Migrations};
use sha2::{Digest, Sha256};
use strum::EnumString;
use uuid::Uuid;

const STORAGE_FORMAT: &str = "actiona";
const STORAGE_VERSION: u32 = 0;
const MAX_CHUNK_SIZE: usize = 4 * 1024 * 1024; // 4 MiB
const DEFAULT_CHUNK_SIZE: usize = 256 * 1024; // 256 KiB

const MIGRATIONS_SLICE: &[M<'_>] = &[M::up(formatcp!(
    "
    CREATE TABLE document (
        id INTEGER PRIMARY KEY CHECK (id = 0),
        json TEXT NOT NULL CHECK (json_valid(json))
    );
    CREATE TABLE meta (
        key TEXT PRIMARY KEY NOT NULL,
        value BLOB NOT NULL
    );
    CREATE TABLE attachment (
        id BLOB PRIMARY KEY NOT NULL CHECK (length(id) = 16),
        state TEXT NOT NULL CHECK (state IN ('staging', 'ready')),
        storage_codec TEXT NOT NULL,
        created_at TEXT NOT NULL,
        size INTEGER CHECK (size IS NULL OR size >= 0),
        sha256 BLOB CHECK (sha256 IS NULL OR length(sha256) = 32),
        CHECK (
            state = 'staging'
            OR (
                size IS NOT NULL
                AND sha256 IS NOT NULL
            )
        )
    );
    CREATE TABLE attachment_chunk (
        attachment_id BLOB NOT NULL
            REFERENCES attachment(id) ON DELETE CASCADE,
        chunk_index INTEGER NOT NULL CHECK (chunk_index >= 0),
        data BLOB NOT NULL CHECK (length(data) > 0 AND length(data) <= {MAX_CHUNK_SIZE}),
        UNIQUE (attachment_id, chunk_index)
    );
    "
))];
const MIGRATIONS: Migrations<'_> = Migrations::from_slice(MIGRATIONS_SLICE);

type Sha256Data = [u8; 32];

#[derive(Debug)]
pub enum AttachmentState {
    Staging,
    Ready { size: u64, sha256: Sha256Data },
}

#[derive(Debug, EnumString)]
#[strum(serialize_all = "snake_case")]
pub enum AttachmentCodec {
    Copy,
}

#[derive(Debug)]
pub struct AttachmentDetails {
    pub state: AttachmentState,
    pub codec: AttachmentCodec,
    pub created_at: Timestamp,
    pub chunks: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Rusqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    RusqliteMigration(#[from] rusqlite_migration::Error),
    #[error("invalid format, got {0} expected {1}")]
    Format(String, String),
    #[error("invalid version, got {0} expected {1}")]
    Version(u32, u32),
    #[error("the document changed since it was loaded")]
    DocumentConflict,
    #[error("input file is too large: {0}")]
    InputFileIsTooLarge(String),
    #[error("invalid maximum chunk size: {0}")]
    InvalidMaxChunkSize(usize),
    #[error("attachment input failed: {0}")]
    AttachmentInput(String),
    #[error("attachment output failed: {0}")]
    AttachmentOutput(String),
    #[error("invalid attachment state: {0}")]
    AttachmentState(String),
    #[error("invalid attachment codec: {0}")]
    AttachmentCodec(String),
    #[error("invalid sha256: {0:?}")]
    Sha256(Vec<u8>),
}

pub struct Database {
    connection: Mutex<Connection>,
    max_chunk_size: usize,
}

impl Database {
    #[cfg(test)]
    fn create_in_memory() -> Result<ReadWriteDatabase, Error> {
        Self::create_in_memory_with_max_chunk_size(DEFAULT_CHUNK_SIZE)
    }

    #[cfg(test)]
    fn create_in_memory_with_max_chunk_size(
        max_chunk_size: usize,
    ) -> Result<ReadWriteDatabase, Error> {
        let connection = Connection::open_in_memory_with_flags(
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
        )?;
        Self::create_impl(connection, max_chunk_size)
    }

    /// Opens an existing document in read-only mode without running migrations.
    pub fn open_read_only(path: &Path) -> Result<ReadOnlyDatabase, Error> {
        let connection = Self::open_existing(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;

        Ok(ReadOnlyDatabase {
            inner: Self::new(connection, DEFAULT_CHUNK_SIZE),
        })
    }

    /// Opens an existing document for writing without running migrations.
    pub fn open_read_write(path: &Path) -> Result<ReadWriteDatabase, Error> {
        let connection = Self::open_existing(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;

        // SQLite can fall back to a read-only connection for a write-protected file.
        if connection.is_readonly(MAIN_DB)? {
            return Err(
                rusqlite::Error::SqliteFailure(SqliteError::new(SQLITE_READONLY), None).into(),
            );
        }

        Ok(ReadWriteDatabase {
            inner: Self::new(connection, DEFAULT_CHUNK_SIZE),
        })
    }

    pub fn create(path: &Path) -> Result<ReadWriteDatabase, Error> {
        Self::create_with_max_chunk_size(path, DEFAULT_CHUNK_SIZE)
    }

    pub fn create_with_max_chunk_size(
        path: &Path,
        max_chunk_size: usize,
    ) -> Result<ReadWriteDatabase, Error> {
        let connection = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
        )?;
        Self::create_impl(connection, max_chunk_size)
    }

    fn open_existing(path: &Path, flags: OpenFlags) -> Result<Connection, Error> {
        let connection = Connection::open_with_flags(path, flags)?;
        Self::setup_connection(&connection)?;
        Self::check(&connection)?;
        Ok(connection)
    }

    const fn new(connection: Connection, max_chunk_size: usize) -> Self {
        Self {
            connection: Mutex::new(connection),
            max_chunk_size,
        }
    }

    fn set_document(&self, document: &serde_json::Value) -> Result<(), Error> {
        self.connection.lock().execute(
            "INSERT INTO document (id, json) VALUES (?1, ?2) ON CONFLICT(id) DO UPDATE SET json=?2",
            params![0, document],
        )?;

        Ok(())
    }

    fn get_document(&self) -> Result<serde_json::Value, Error> {
        Ok(Self::read_document(&self.connection.lock())?)
    }

    fn read_document(connection: &Connection) -> rusqlite::Result<serde_json::Value> {
        connection.query_one("SELECT json FROM document WHERE id = 0", [], |row| {
            row.get(0)
        })
    }

    fn update_document_if_unchanged(
        &self,
        expected: &serde_json::Value,
        updated: &serde_json::Value,
    ) -> Result<(), Error> {
        let mut connection = self.connection.lock();
        // Start the write transaction before reading to prevent changes between the check and update.
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = Self::read_document(&transaction).optional()?;

        if current.as_ref() != Some(expected) {
            return Err(Error::DocumentConflict);
        }

        transaction.execute(
            "UPDATE document SET json = ? WHERE id = 0",
            params![updated],
        )?;
        transaction.commit()?;

        Ok(())
    }

    fn create_impl(
        mut connection: Connection,
        max_chunk_size: usize,
    ) -> Result<ReadWriteDatabase, Error> {
        if max_chunk_size == 0 || max_chunk_size > MAX_CHUNK_SIZE {
            return Err(Error::InvalidMaxChunkSize(max_chunk_size));
        }

        Self::setup_connection(&connection)?;
        Self::migrate(&mut connection)?;

        connection.execute(
            "INSERT INTO meta (key, value) VALUES (?, ?)",
            params!["format", STORAGE_FORMAT],
        )?;
        connection.execute(
            "INSERT INTO meta (key, value) VALUES (?, ?)",
            params!["version", STORAGE_VERSION],
        )?;

        Ok(ReadWriteDatabase {
            inner: Self::new(connection, max_chunk_size),
        })
    }

    fn setup_connection(connection: &Connection) -> Result<(), Error> {
        connection.pragma_update(None, "foreign_keys", true)?;
        connection.pragma_update(None, "trusted_schema", false)?;

        Ok(())
    }

    fn migrate(connection: &mut Connection) -> Result<(), Error> {
        MIGRATIONS.to_latest(connection)?;

        Ok(())
    }

    fn check(connection: &Connection) -> Result<(), Error> {
        let format: String = Self::get_meta(connection, "format")?;
        if format != STORAGE_FORMAT {
            return Err(Error::Format(format, STORAGE_FORMAT.to_owned()));
        }

        let version: u32 = Self::get_meta(connection, "version")?;
        if version != STORAGE_VERSION {
            return Err(Error::Version(version, STORAGE_VERSION));
        }

        Ok(())
    }

    fn get_meta<T: FromSql>(connection: &Connection, key: &str) -> Result<T, Error> {
        let result =
            connection.query_one("SELECT value FROM meta WHERE key = ?", [key], |result| {
                result.get::<_, T>(0)
            })?;
        Ok(result)
    }

    fn get_attachment_details(&self, attachment_id: Uuid) -> Result<AttachmentDetails, Error> {
        let (state, codec, created_at, chunks) = self.connection.lock().query_one(
            "SELECT state, storage_codec, created_at, size, sha256,
             (SELECT COUNT(*) FROM attachment_chunk WHERE attachment_id = ?1) AS chunks
            FROM attachment
            WHERE id = ?1",
            params!(attachment_id),
            |row| {
                let state = row.get_ref(0)?.as_str()?;
                let state = (|| -> Result<AttachmentState, Error> {
                    match state {
                        "staging" => Ok(AttachmentState::Staging),
                        "ready" => {
                            let size = row
                                .get::<_, Option<i64>>(3)?
                                .and_then(|size| u64::try_from(size).ok())
                                .ok_or_else(|| {
                                    Error::AttachmentState(
                                        "ready attachment has an invalid size".into(),
                                    )
                                })?;

                            let sha256 = row
                                .get::<_, Option<Vec<u8>>>(4)?
                                .ok_or_else(|| {
                                    Error::AttachmentState(
                                        "ready attachment is missing its SHA-256".into(),
                                    )
                                })?
                                .try_into()
                                .map_err(Error::Sha256)?;

                            Ok(AttachmentState::Ready { size, sha256 })
                        }
                        other => Err(Error::AttachmentState(other.to_owned())),
                    }
                })();

                let codec = row.get_ref(1)?.as_str()?;
                let codec = AttachmentCodec::from_str(codec)
                    .map_err(|_| Error::AttachmentCodec(codec.to_owned()));

                let created_at = row.get::<_, Timestamp>(2)?;

                let chunks = row.get::<_, i64>(5)?;

                Ok((state, codec, created_at, chunks))
            },
        )?;

        let state = state?;
        let codec = codec?;

        Ok(AttachmentDetails {
            state,
            codec,
            created_at,
            chunks,
        })
    }

    fn read_attachment<F: Fn(u64)>(
        &self,
        attachment_id: Uuid,
        mut output: impl Write,
        progress: Option<&F>,
    ) -> Result<(), Error> {
        let connection = self.connection.lock();
        let mut statement = connection.prepare(
            "SELECT data FROM attachment_chunk WHERE attachment_id = ? ORDER BY chunk_index",
        )?;
        let mut rows = statement.query(params!(attachment_id))?;
        let mut written = 0_u64;

        while let Some(row) = rows.next()? {
            let data: Vec<u8> = row.get(0)?;

            output
                .write_all(&data)
                .map_err(|err| Error::AttachmentOutput(err.to_string()))?;

            if let Some(report) = progress.as_ref() {
                let chunk_len = u64::try_from(data.len())
                    .map_err(|err| Error::AttachmentOutput(err.to_string()))?;
                written = written
                    .checked_add(chunk_len)
                    .ok_or_else(|| Error::AttachmentOutput("attachment size overflow".into()))?;
                report(written);
            }
        }

        Ok(())
    }

    fn write_attachment<F: Fn(u64)>(
        &self,
        mut input: impl Read,
        progress: Option<&F>,
    ) -> Result<Uuid, Error> {
        let mut connection = self.connection.lock();
        // Roll back both the metadata and the chunks if the input fails partway through.
        let transaction = connection.transaction()?;

        let attachment_id = {
            let mut statement = transaction.prepare(
                "INSERT INTO attachment (id, state, storage_codec, created_at, size, sha256)
                    VALUES(?, 'staging', 'copy', ?, NULL, NULL)",
            )?;
            let attachment_id = Uuid::new_v4();
            let created_at = Timestamp::now();
            statement.execute(params!(attachment_id, created_at))?;

            let mut statement = transaction.prepare(
                "INSERT INTO attachment_chunk (attachment_id, chunk_index, data) VALUES (?, ?, ?)",
            )?;
            let mut index = 0_i64;
            let mut hasher = Sha256::new();
            let mut size = 0_i64;

            let mut chunk = Vec::with_capacity(self.max_chunk_size);

            loop {
                chunk.clear();

                // Cap read_to_end at one chunk while allowing it to fill across short reads.
                (&mut input)
                    .take(self.max_chunk_size as u64)
                    .read_to_end(&mut chunk)
                    .map_err(|err| Error::AttachmentInput(err.to_string()))?;

                if chunk.is_empty() {
                    break;
                }

                statement.execute(params!(attachment_id, index, &chunk))?;
                hasher.update(&chunk);
                size = size
                    .checked_add(
                        i64::try_from(chunk.len())
                            .map_err(|err| Error::InputFileIsTooLarge(err.to_string()))?,
                    )
                    .ok_or_else(|| Error::InputFileIsTooLarge(chunk.len().to_string()))?;
                index = index
                    .checked_add(1)
                    .ok_or_else(|| Error::InputFileIsTooLarge(chunk.len().to_string()))?;

                if let Some(report) = progress.as_ref() {
                    report(
                        u64::try_from(size)
                            .map_err(|err| Error::InputFileIsTooLarge(err.to_string()))?,
                    );
                }
            }

            let mut statement = transaction.prepare(
                "UPDATE attachment SET state = 'ready', size = ?, sha256 = ? WHERE id = ?",
            )?;
            statement.execute(params!(size, hasher.finalize().as_slice(), attachment_id))?;

            attachment_id
        };

        transaction.commit()?;

        Ok(attachment_id)
    }
}

pub struct CopyProgress {
    /// Bytes copied in the current pass. This can decrease if SQLite restarts the backup.
    pub copied_bytes: u64,
    pub total_bytes: u64,
}

pub struct ReadOnlyDatabase {
    inner: Database,
}

impl ReadOnlyDatabase {
    /// Ready attachments are append-only. A short query per chunk lets document
    /// saves commit between reads without holding a transaction for the run.
    pub(crate) fn attachment_chunk(&self, id: Uuid, index: i64) -> Result<Option<Vec<u8>>, Error> {
        Ok(self
            .inner
            .connection
            .lock()
            .query_row(
                "SELECT data FROM attachment_chunk WHERE attachment_id = ? AND chunk_index = ?",
                params![id, index],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn get_document(&self) -> Result<serde_json::Value, Error> {
        self.inner.get_document()
    }

    pub fn read_attachment<F: Fn(u64)>(
        &self,
        attachment_id: Uuid,
        output: impl Write,
        progress: Option<&F>,
    ) -> Result<(), Error> {
        self.inner.read_attachment(attachment_id, output, progress)
    }

    pub fn get_attachment_details(&self, attachment_id: Uuid) -> Result<AttachmentDetails, Error> {
        self.inner.get_attachment_details(attachment_id)
    }

    /// Copies the database to the destination and can overwrite an existing database there.
    /// The progress callback runs synchronously while the source connection is locked.
    pub fn backup_to<F: Fn(CopyProgress)>(
        &self,
        destination: &Path,
        progress: Option<&F>,
    ) -> Result<(), Error> {
        let connection = self.inner.connection.lock();
        let page_size = connection
            .pragma_query_value(None, "page_size", |row| row.get::<_, u32>(0).map(u64::from))?;
        connection.backup(
            MAIN_DB,
            destination,
            progress.map(|report| {
                move |progress: Progress| {
                    let total_pages = u64::try_from(progress.pagecount).unwrap_or_default();
                    let remaining = u64::try_from(progress.remaining).unwrap_or_default();

                    report(CopyProgress {
                        copied_bytes: total_pages.saturating_sub(remaining) * page_size,
                        total_bytes: total_pages * page_size,
                    });
                }
            }),
        )?;
        Ok(())
    }
}

pub struct ReadWriteDatabase {
    inner: Database,
}

impl ReadWriteDatabase {
    pub fn set_document(&self, document: &serde_json::Value) -> Result<(), Error> {
        self.inner.set_document(document)
    }

    /// Updates the document only if it matches the previously loaded value.
    /// Returns [`Error::DocumentConflict`] if the document differs or is missing.
    pub fn update_document_if_unchanged(
        &self,
        expected: &serde_json::Value,
        updated: &serde_json::Value,
    ) -> Result<(), Error> {
        self.inner.update_document_if_unchanged(expected, updated)
    }

    pub fn get_document(&self) -> Result<serde_json::Value, Error> {
        self.inner.get_document()
    }

    pub fn write_attachment<F: Fn(u64)>(
        &self,
        data: impl Read,
        progress: Option<&F>,
    ) -> Result<Uuid, Error> {
        self.inner.write_attachment(data, progress)
    }

    pub fn read_attachment<F: Fn(u64)>(
        &self,
        attachment_id: Uuid,
        output: impl Write,
        progress: Option<&F>,
    ) -> Result<(), Error> {
        self.inner.read_attachment(attachment_id, output, progress)
    }

    pub fn get_attachment_details(&self, attachment_id: Uuid) -> Result<AttachmentDetails, Error> {
        self.inner.get_attachment_details(attachment_id)
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, io};

    use serde_json::json;

    use super::*;

    #[test]
    fn database() {
        let database = Database::create_in_memory().unwrap();

        database
            .set_document(&json!({
                "foo": true,
                "bar": 42,
            }))
            .unwrap();

        let document = database.get_document().unwrap();
        assert_eq!(document["foo"], true);
        assert_eq!(document["bar"], 42);
        //db.database.execute("SELECT *", []).unwrap();
    }

    #[test]
    fn update_document_if_unchanged_commits_a_matching_update() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("script.actiona");
        let writer = Database::create(&path).unwrap();
        writer.set_document(&json!({"actions": []})).unwrap();

        let reader = Database::open_read_only(&path).unwrap();
        let baseline = reader.get_document().unwrap();
        let updated = json!({"actions": ["first"]});
        writer
            .update_document_if_unchanged(&baseline, &updated)
            .unwrap();

        assert_eq!(reader.get_document().unwrap(), updated);
    }

    #[test]
    fn update_document_if_unchanged_rejects_a_stale_save() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("script.actiona");
        let first = Database::create(&path).unwrap();
        first.set_document(&json!({"actions": []})).unwrap();
        let second = Database::open_read_write(&path).unwrap();
        let baseline = second.get_document().unwrap();

        let first_update = json!({"actions": ["first"]});
        first
            .update_document_if_unchanged(&baseline, &first_update)
            .unwrap();

        let second_update = json!({"actions": ["second"]});
        assert!(matches!(
            second.update_document_if_unchanged(&baseline, &second_update),
            Err(Error::DocumentConflict)
        ));
        let reloaded = second.get_document().unwrap();
        assert_eq!(reloaded, first_update);

        second
            .update_document_if_unchanged(&reloaded, &second_update)
            .unwrap();
        assert_eq!(first.get_document().unwrap(), second_update);
    }

    #[test]
    fn update_document_if_unchanged_rejects_a_missing_document() {
        let database = Database::create_in_memory().unwrap();
        assert!(matches!(
            database.update_document_if_unchanged(&json!(null), &json!({"actions": []})),
            Err(Error::DocumentConflict)
        ));
        assert!(matches!(
            database.get_document(),
            Err(Error::Rusqlite(rusqlite::Error::QueryReturnedNoRows))
        ));
    }

    #[test]
    fn open_requires_an_existing_document() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("script.actiona");

        assert!(Database::open_read_only(&path).is_err());
        assert!(!path.exists());

        let document = json!({"actions": []});
        let database = Database::create(&path).unwrap();
        database.set_document(&document).unwrap();
        drop(database);

        let database = Database::open_read_only(&path).unwrap();
        assert_eq!(database.get_document().unwrap(), document);
    }

    #[test]
    fn open_read_write_updates_document_and_preserves_attachments() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("script.actiona");
        let database = Database::create(&path).unwrap();
        let attachment = b"script resource";
        let attachment_id = database
            .write_attachment(attachment.as_slice(), None::<&fn(u64)>)
            .unwrap();
        let document = json!({"actions": [], "resource": attachment_id});
        database.set_document(&document).unwrap();
        drop(database);

        let database = Database::open_read_write(&path).unwrap();
        assert_eq!(database.get_document().unwrap(), document);
        let updated_document = json!({"actions": ["test"], "resource": attachment_id});
        database.set_document(&updated_document).unwrap();
        drop(database);

        let database = Database::open_read_only(&path).unwrap();
        assert_eq!(database.get_document().unwrap(), updated_document);
        let mut output = Vec::new();
        database
            .read_attachment(attachment_id, &mut output, None::<&fn(u64)>)
            .unwrap();
        assert_eq!(&output, attachment);
    }

    #[test]
    fn backup_to_preserves_document_and_attachment() {
        let directory = tempfile::tempdir().unwrap();
        let source_path = directory.path().join("source.actiona");
        let source = Database::create(&source_path).unwrap();
        let attachment = b"script resource";
        let attachment_id = source
            .write_attachment(attachment.as_slice(), None::<&fn(u64)>)
            .unwrap();
        let document = json!({"actions": [], "resource": attachment_id});
        source.set_document(&document).unwrap();
        drop(source);

        let source = Database::open_read_only(&source_path).unwrap();
        let destination = tempfile::NamedTempFile::new_in(directory.path()).unwrap();
        source
            .backup_to(destination.path(), None::<&fn(CopyProgress)>)
            .unwrap();

        let copy = Database::open_read_write(destination.path()).unwrap();
        assert_eq!(copy.get_document().unwrap(), document);
        let mut output = Vec::new();
        copy.read_attachment(attachment_id, &mut output, None::<&fn(u64)>)
            .unwrap();
        assert_eq!(&output, attachment);
        let details = copy.get_attachment_details(attachment_id).unwrap();
        let AttachmentState::Ready { sha256, .. } = details.state else {
            panic!("expected a ready attachment after backup");
        };
        let expected_sha256: Sha256Data = Sha256::digest(attachment).into();
        assert_eq!(sha256, expected_sha256);

        let updated_document = json!({"actions": ["test"], "resource": attachment_id});
        copy.set_document(&updated_document).unwrap();
        assert_eq!(source.get_document().unwrap(), document);
    }

    #[test]
    fn backup_to_reports_bytes_using_the_source_page_size() {
        let directory = tempfile::tempdir().unwrap();
        let source_path = directory.path().join("source.actiona");
        let source = Database::create(&source_path).unwrap();
        // Use a non-default page size so a hardcoded 4 KiB conversion would fail.
        source
            .inner
            .connection
            .lock()
            .execute_batch("PRAGMA page_size = 8192; VACUUM;")
            .unwrap();
        let attachment = vec![0xA5; 101 * 8192];
        source
            .write_attachment(attachment.as_slice(), None::<&fn(u64)>)
            .unwrap();
        drop(source);
        let source_size = source_path.metadata().unwrap().len();

        let source = Database::open_read_only(&source_path).unwrap();
        let destination = directory.path().join("copy.actiona");
        let updates = RefCell::new(Vec::new());
        source
            .backup_to(
                &destination,
                Some(&|progress| {
                    updates.borrow_mut().push(progress);
                }),
            )
            .unwrap();

        let updates = updates.into_inner();
        let first = updates.first().unwrap();
        assert!(first.copied_bytes > 0 && first.copied_bytes < source_size);
        assert!(
            updates
                .iter()
                .all(|update| update.total_bytes == source_size)
        );
        assert!(
            updates
                .windows(2)
                .all(|pair| pair[0].copied_bytes <= pair[1].copied_bytes)
        );
        assert_eq!(updates.last().unwrap().copied_bytes, source_size);
    }

    #[test]
    fn backup_to_reports_an_invalid_destination() {
        let directory = tempfile::tempdir().unwrap();
        let source_path = directory.path().join("source.actiona");
        drop(Database::create(&source_path).unwrap());
        let source = Database::open_read_only(&source_path).unwrap();
        let destination = directory.path().join("missing").join("copy.actiona");

        assert!(matches!(
            source.backup_to(&destination, None::<&fn(CopyProgress)>),
            Err(Error::Rusqlite(_))
        ));
        assert!(!destination.exists());
    }

    #[test]
    fn open_read_write_requires_an_existing_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("missing.actiona");

        assert!(Database::open_read_write(&path).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn open_read_write_rejects_an_invalid_format() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("script.actiona");
        drop(Database::create(&path).unwrap());
        let connection = Connection::open(&path).unwrap();
        connection
            .execute("UPDATE meta SET value = 'other' WHERE key = 'format'", [])
            .unwrap();
        drop(connection);

        assert!(matches!(
            Database::open_read_write(&path),
            Err(Error::Format(actual, expected)) if actual == "other" && expected == STORAGE_FORMAT
        ));
    }

    #[test]
    fn open_read_write_rejects_an_unsupported_version() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("script.actiona");
        drop(Database::create(&path).unwrap());
        let connection = Connection::open(&path).unwrap();
        let unsupported_version = STORAGE_VERSION + 1;
        connection
            .execute(
                "UPDATE meta SET value = ? WHERE key = 'version'",
                params![unsupported_version],
            )
            .unwrap();
        drop(connection);

        assert!(matches!(
            Database::open_read_write(&path),
            Err(Error::Version(actual, STORAGE_VERSION)) if actual == unsupported_version
        ));
    }

    #[test]
    fn write_attachment_fills_chunks_across_short_reads() {
        let first = vec![0xA1; MAX_CHUNK_SIZE - 2];
        let second = vec![0xB2; 4];
        let third = vec![0xC3; MAX_CHUNK_SIZE + 1];
        let mut expected = Vec::with_capacity(first.len() + second.len() + third.len());
        expected.extend_from_slice(&first);
        expected.extend_from_slice(&second);
        expected.extend_from_slice(&third);
        let input = first
            .as_slice()
            .chain(second.as_slice())
            .chain(third.as_slice());
        let database = Database::create_in_memory_with_max_chunk_size(MAX_CHUNK_SIZE).unwrap();
        let attachment_id = database.write_attachment(input, None::<&fn(u64)>).unwrap();

        let chunk_sizes = {
            let connection = database.inner.connection.lock();
            let mut statement = connection
                .prepare(
                    "SELECT length(data) FROM attachment_chunk WHERE attachment_id = ? ORDER BY chunk_index",
                )
                .unwrap();
            statement
                .query_map(params![attachment_id], |row| row.get::<_, i64>(0))
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap()
        };
        let full_chunk_size = i64::try_from(MAX_CHUNK_SIZE).unwrap();
        assert_eq!(chunk_sizes, [full_chunk_size, full_chunk_size, 3]);

        let mut output = Vec::new();
        database
            .read_attachment(attachment_id, &mut output, None::<&fn(u64)>)
            .unwrap();
        assert_eq!(output, expected);
    }

    #[test]
    fn write_attachment_chunks_large_input() {
        let database = Database::create_in_memory().unwrap();
        let data = vec![0xAA; DEFAULT_CHUNK_SIZE + 1];
        let attachment_id = database
            .write_attachment(data.as_slice(), None::<&fn(u64)>)
            .unwrap();

        let connection = database.inner.connection.lock();
        let (state, created_at, size): (String, Timestamp, i64) = connection
            .query_row(
                "SELECT state, created_at, size FROM attachment WHERE id = ?",
                rusqlite::params![attachment_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        let chunk_count: i64 = connection
            .query_row("SELECT COUNT(*) FROM attachment_chunk", [], |row| {
                row.get(0)
            })
            .unwrap();

        assert_eq!(state, "ready");
        assert!(created_at <= Timestamp::now());
        assert_eq!(size, i64::try_from(DEFAULT_CHUNK_SIZE + 1).unwrap());
        assert_eq!(chunk_count, 2);
    }

    #[test]
    fn write_attachment_reports_cumulative_bytes_for_configured_chunks() {
        let database = Database::create_in_memory_with_max_chunk_size(2).unwrap();
        let progress = RefCell::new(Vec::new());
        let attachment_id = database
            .write_attachment(
                b"abcde".as_slice(),
                Some(&|bytes| progress.borrow_mut().push(bytes)),
            )
            .unwrap();

        let details = database.get_attachment_details(attachment_id).unwrap();
        assert_eq!(details.chunks, 3);
        assert_eq!(progress.into_inner(), [2, 4, 5]);
    }

    #[test]
    fn zero_max_chunk_size_is_rejected() {
        assert!(matches!(
            Database::create_in_memory_with_max_chunk_size(0),
            Err(Error::InvalidMaxChunkSize(0))
        ));
    }

    #[test]
    fn attachment_roundtrips_through_database() {
        let database = Database::create_in_memory().unwrap();
        let data = vec![0xA5; DEFAULT_CHUNK_SIZE + 1];
        let expected_sha256: Sha256Data = Sha256::digest(&data).into();
        let attachment_id = database
            .write_attachment(data.as_slice(), None::<&fn(u64)>)
            .unwrap();

        let details = database.get_attachment_details(attachment_id).unwrap();
        let AttachmentState::Ready { size, sha256 } = details.state else {
            panic!("expected a ready attachment after writing");
        };
        assert!(matches!(details.codec, AttachmentCodec::Copy));
        assert!(details.created_at <= Timestamp::now());
        assert_eq!(size, u64::try_from(data.len()).unwrap());
        assert_eq!(sha256, expected_sha256);
        assert_eq!(details.chunks, 2);

        let mut output = Vec::new();
        database
            .read_attachment(attachment_id, &mut output, None::<&fn(u64)>)
            .unwrap();
        assert_eq!(output, data);
    }

    #[test]
    fn write_attachment_rolls_back_input_errors() {
        struct FailingReader;

        impl Read for FailingReader {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("upstream failed"))
            }
        }

        let database = Database::create_in_memory_with_max_chunk_size(4).unwrap();
        let input = b"partial".as_slice().chain(FailingReader);
        let progress = RefCell::new(Vec::new());
        let error = database
            .write_attachment(input, Some(&|bytes| progress.borrow_mut().push(bytes)))
            .unwrap_err();
        assert!(matches!(error, Error::AttachmentInput(message) if message == "upstream failed"));
        assert_eq!(progress.into_inner(), [4]);

        let connection = database.inner.connection.lock();
        let counts: (i64, i64) = connection
            .query_row(
                "SELECT (SELECT COUNT(*) FROM attachment), (SELECT COUNT(*) FROM attachment_chunk)",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(counts, (0, 0));
    }

    #[test]
    fn read_attachment_reports_cumulative_bytes_for_each_chunk() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("script.actiona");
        let writer = Database::create_with_max_chunk_size(&path, 2).unwrap();
        let attachment_id = writer
            .write_attachment(b"abcde".as_slice(), None::<&fn(u64)>)
            .unwrap();
        drop(writer);

        let reader = Database::open_read_only(&path).unwrap();
        let mut output = Vec::new();
        let progress = RefCell::new(Vec::new());
        reader
            .read_attachment(
                attachment_id,
                &mut output,
                Some(&|bytes| progress.borrow_mut().push(bytes)),
            )
            .unwrap();

        assert_eq!(output, b"abcde");
        assert_eq!(progress.into_inner(), [2, 4, 5]);
    }

    #[test]
    fn read_attachment_rejects_truncated_output() {
        let database = Database::create_in_memory_with_max_chunk_size(2).unwrap();
        let attachment_id = database
            .write_attachment(b"abcde".as_slice(), None::<&fn(u64)>)
            .unwrap();
        let mut output = [0; 3];
        let progress = RefCell::new(Vec::new());

        assert!(matches!(
            database.read_attachment(
                attachment_id,
                output.as_mut_slice(),
                Some(&|bytes| progress.borrow_mut().push(bytes)),
            ),
            Err(Error::AttachmentOutput(_))
        ));
        assert_eq!(&output, b"abc");
        assert_eq!(progress.into_inner(), [2]);
    }
}

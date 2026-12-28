use std::{
    collections::{BTreeMap, HashSet},
    fs::{File, TryLockError},
    time::Duration,
};

use config::{CommonSettings, Store, settings_store};
use secrets::{Secret, SecretId, SecretStore, UnlockPolicy};
use serde::{Deserialize, Serialize};
use strum::IntoEnumIterator as _;
use tokio::{fs, time::sleep};
use uuid::Uuid;

use crate::{
    Capability, Connection, ConnectionId, ConnectionRef, ConnectionScope, ConnectionSelection,
    ConnectionTarget, CreateConnection, CredentialUpdate, Error, Provider, Result,
    UpdateConnection,
};

#[cfg(test)]
mod tests;

const FILENAME: &str = "ai-connections.toml";

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
struct Settings {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    defaults: BTreeMap<Provider, ConnectionId>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    capability_defaults: BTreeMap<ConnectionScope, BTreeMap<Capability, ConnectionId>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    connections: Vec<Connection>,
}

impl Settings {
    fn get(&self, id: ConnectionId) -> Result<&Connection> {
        self.connections
            .iter()
            .find(|c| c.id == id)
            .ok_or(Error::MissingConnection)
    }

    fn validate(&mut self) -> Result<()> {
        let mut ids = HashSet::new();
        let mut keys = HashSet::new();
        let mut names = HashSet::new();
        for connection in &mut self.connections {
            connection.name = connection.name.trim().to_owned();
            for model in [&mut connection.text_model, &mut connection.image_model]
                .into_iter()
                .flatten()
            {
                *model = model.trim().to_owned();
                if model.is_empty() || model.chars().any(char::is_control) {
                    return Err(Error::InvalidModel);
                }
            }
            connection.validate()?;
            if !ids.insert(connection.id) || connection.secret_id.is_some_and(|id| !keys.insert(id))
            {
                return Err(Error::DuplicateId);
            }
            if !names.insert((connection.provider, connection.name.to_lowercase())) {
                return Err(Error::DuplicateName);
            }
        }
        for provider in Provider::iter() {
            if let Some(&id) = self.defaults.get(&provider) {
                if !self.get(id).is_ok_and(|c| c.provider == provider) {
                    return Err(Error::InvalidDefault);
                }
            } else if let Some(id) = self.sole_connection(provider)? {
                self.defaults.insert(provider, id);
            }
        }
        for (&scope, defaults) in &self.capability_defaults {
            for (&capability, &id) in defaults {
                let connection = self.get(id).map_err(|_| Error::InvalidCapabilityDefault)?;
                if !scope.matches(connection.locality()?)
                    || connection.provider.capability(capability).is_unsupported()
                {
                    return Err(Error::InvalidCapabilityDefault);
                }
            }
        }
        Ok(())
    }

    fn clear_defaults(&mut self, id: ConnectionId) {
        self.capability_defaults.retain(|_, defaults| {
            defaults.retain(|_, target| *target != id);
            !defaults.is_empty()
        });
    }

    fn sole_connection(&self, provider: Provider) -> Result<Option<ConnectionId>> {
        let mut matches = self.connections.iter().filter(|c| c.provider == provider);
        let first = matches.next();
        if matches.next().is_some() {
            return Err(Error::InvalidDefault);
        }
        Ok(first.map(|c| c.id))
    }
}

/// A snapshot of local connections. Reads are in-memory. Call [`Self::reload`]
/// to see external changes. Every mutation reloads while holding a file lock.
pub struct ConnectionStore {
    file: Store<Settings>,
    settings: Settings,
    secrets: Vault,
}

pub async fn check_ai_enabled() -> Result<()> {
    let file = settings_store(FILENAME).map_err(|_| Error::Directory)?;
    ConnectionStore::ensure_enabled(&file).await
}

impl ConnectionStore {
    pub async fn open(policy: UnlockPolicy) -> Result<Self> {
        let file = settings_store(FILENAME).map_err(|_| Error::Directory)?;
        Self::load(file, Vault::System(SecretStore::new(policy))).await
    }

    async fn load(file: Store<Settings>, secrets: Vault) -> Result<Self> {
        Ok(Self {
            settings: Self::read(&file).await?,
            file,
            secrets,
        })
    }

    // Check the shared preference in the same directory as the connection file.
    // A long-lived caller may have opened this snapshot before another process
    // disabled AI. Recheck on reload, mutation and credential access.
    async fn ensure_enabled(file: &Store<Settings>) -> Result<()> {
        let path = file.path();
        let directory = path.parent().ok_or(Error::Directory)?;
        let common = Store::<CommonSettings>::new(directory.to_owned(), CommonSettings::FILENAME);
        common.load().await.map_err(|_| Error::LoadPreference)?;
        if !common.with(|settings| settings.ai_enabled) {
            return Err(Error::Disabled);
        }
        Ok(())
    }

    async fn read(file: &Store<Settings>) -> Result<Settings> {
        Self::ensure_enabled(file).await?;
        file.load().await.map_err(|_| Error::Load)?;
        let mut settings = file.with(Clone::clone);
        settings.validate()?;
        Ok(settings)
    }

    pub async fn reload(&mut self) -> Result<()> {
        // Store::load leaves the last value untouched when the file is absent.
        // Start fresh so deleting the file also clears the snapshot.
        let path = self.file.path();
        let directory = path.parent().ok_or(Error::Directory)?;
        let file = Store::new(directory.to_owned(), FILENAME);
        self.settings = Self::read(&file).await?;
        Ok(())
    }

    #[must_use]
    pub fn list(&self) -> &[Connection] {
        &self.settings.connections
    }

    pub fn get(&self, id: ConnectionId) -> Result<&Connection> {
        self.settings.get(id)
    }

    #[must_use]
    pub fn default_id(&self, provider: Provider) -> Option<ConnectionId> {
        self.settings.defaults.get(&provider).copied()
    }

    /// Resolve within one provider, without probing credentials or trying alternatives.
    pub fn resolve(&self, reference: &ConnectionRef) -> Result<&Connection> {
        let provider = reference.provider;
        match &reference.selection {
            ConnectionSelection::Any => {
                self.get(self.default_id(provider).ok_or(Error::MissingConnection)?)
            }
            ConnectionSelection::Named(name) => {
                let name = name.trim().to_lowercase();
                self.list()
                    .iter()
                    .find(|c| c.provider == provider && c.name.to_lowercase() == name)
                    .ok_or(Error::MissingConnection)
            }
        }
    }

    /// Resolve an action's portable target using offline capability hints.
    /// Unknown support requires an explicit provider or capability default.
    pub fn resolve_for(
        &self,
        target: &ConnectionTarget,
        capability: Capability,
    ) -> Result<&Connection> {
        self.resolve_matching(target, capability, |_| true)
    }

    /// Keep discovery-only connections out of automatic image generation.
    /// An explicit default must never silently switch to another account.
    pub fn resolve_image(&self, target: &ConnectionTarget) -> Result<&Connection> {
        let connection = self.resolve_matching(
            target,
            Capability::ImageGeneration,
            Provider::supports_image_generation,
        )?;
        if !connection.provider.supports_image_generation() {
            return Err(Error::UnsupportedImageProvider);
        }
        Ok(connection)
    }

    fn resolve_matching(
        &self,
        target: &ConnectionTarget,
        capability: Capability,
        eligible: impl Fn(Provider) -> bool,
    ) -> Result<&Connection> {
        let scope = match target {
            ConnectionTarget::Provider(reference) => {
                let connection = self.resolve(reference)?;
                if connection.provider.capability(capability).is_unsupported() {
                    return Err(Error::UnsupportedCapability);
                }
                return Ok(connection);
            }
            ConnectionTarget::Automatic { connection } => *connection,
        };
        if let Some(id) = self.capability_default(scope, capability) {
            return self.get(id);
        }

        // A sole match may be a non-default account when the provider's
        // default points outside the requested scope. Never widen the scope.
        let mut matches = self.list().iter().filter(|connection| {
            eligible(connection.provider)
                && connection.provider.capability(capability).is_supported()
                && connection
                    .locality()
                    .is_ok_and(|locality| scope.matches(locality))
        });
        let first = matches.next().ok_or(Error::MissingConnection)?;
        let Some(second) = matches.next() else {
            return Ok(first);
        };
        if first.provider != second.provider || matches.any(|c| c.provider != first.provider) {
            return Err(Error::AmbiguousConnection);
        }
        let default = self.get(
            self.default_id(first.provider)
                .ok_or(Error::InvalidDefault)?,
        )?;
        if !scope.matches(default.locality()?) {
            return Err(Error::AmbiguousConnection);
        }
        Ok(default)
    }

    /// The explicit preference for this scope and capability, if configured.
    #[must_use]
    pub fn capability_default(
        &self,
        scope: ConnectionScope,
        capability: Capability,
    ) -> Option<ConnectionId> {
        self.settings
            .capability_defaults
            .get(&scope)?
            .get(&capability)
            .copied()
    }

    /// Set a preference for a single scope and capability. Pass `None` to clear it.
    pub async fn set_capability_default(
        &mut self,
        scope: ConnectionScope,
        capability: Capability,
        id: Option<ConnectionId>,
    ) -> Result<()> {
        let _lock = self.begin().await?;
        let mut next = self.settings.clone();
        let defaults = next.capability_defaults.entry(scope).or_default();
        if let Some(id) = id {
            defaults.insert(capability, id);
        } else {
            defaults.remove(&capability);
            if defaults.is_empty() {
                next.capability_defaults.remove(&scope);
            }
        }
        self.commit(next, None, None).await
    }

    pub(crate) async fn check_enabled(&self) -> Result<()> {
        Self::ensure_enabled(&self.file).await
    }

    /// Check the current AI preference even for connections without authentication.
    /// Only a connection configured without authentication returns `Ok(None)`.
    pub async fn credentials(&self, id: ConnectionId) -> Result<Option<Secret>> {
        self.check_enabled().await?;
        let Some(key) = self.get(id)?.secret_id else {
            return Ok(None);
        };
        let value = self
            .secrets
            .get(key)
            .await?
            .ok_or(Error::MissingCredential)?;
        if value.expose().trim().is_empty() {
            return Err(Error::KeyRequired);
        }
        Ok(Some(value))
    }

    // Lock a stable sibling because Store::replace renames the TOML file.
    // Wait asynchronously so a contending writer cannot block the executor.
    async fn begin(&mut self) -> Result<File> {
        let path = self.file.path().with_extension("lock");
        fs::create_dir_all(path.parent().ok_or(Error::Directory)?)
            .await
            .map_err(Error::Lock)?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .await
            .map_err(Error::Lock)?
            .into_std()
            .await;
        loop {
            match lock.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) => sleep(Duration::from_millis(20)).await,
                Err(TryLockError::Error(error)) => return Err(Error::Lock(error)),
            }
        }
        self.reload().await?;
        Ok(lock)
    }

    pub async fn create(&mut self, request: CreateConnection) -> Result<ConnectionId> {
        let _lock = self.begin().await?;
        let id = ConnectionId(Uuid::new_v4());
        let connection = Connection {
            id,
            name: request.name,
            provider: request.provider,
            endpoint: request.endpoint,
            text_model: request.text_model,
            image_model: request.image_model,
            secret_id: request.credential.as_ref().map(|_| SecretId::new()),
        };
        let mut next = self.settings.clone();
        next.defaults.entry(connection.provider).or_insert(id);
        next.connections.push(connection);
        self.commit(next, request.credential.map(|key| (id, key)), None)
            .await?;
        Ok(id)
    }

    /// Update editable fields. A changed destination cannot inherit an API key.
    /// [`Error::Cleanup`] means the update succeeded but the old key remains.
    pub async fn update(&mut self, id: ConnectionId, request: UpdateConnection) -> Result<()> {
        let _lock = self.begin().await?;
        let mut next = self.settings.clone();
        let connection = next
            .connections
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or(Error::MissingConnection)?;
        let previous = connection.effective_endpoint()?;
        connection.name = request.name;
        connection.endpoint = request.endpoint;
        let old = connection.secret_id;
        let (new_key, obsolete) = match request.credential {
            CredentialUpdate::Keep => {
                if old.is_some() && connection.effective_endpoint()? != previous {
                    return Err(Error::EndpointChanged);
                }
                (None, None)
            }
            CredentialUpdate::Remove => {
                connection.secret_id = None;
                (None, old)
            }
            CredentialUpdate::Replace(key) => {
                connection.secret_id = Some(SecretId::new());
                (Some((id, key)), old)
            }
        };
        // Preferences describe a particular server's capabilities. Renames
        // and key rotations preserve them, changing the server clears them.
        let changed = connection.effective_endpoint()? != previous;
        for (model, update) in [
            (&mut connection.text_model, request.text_model),
            (&mut connection.image_model, request.image_model),
        ] {
            match update {
                crate::ModelUpdate::Keep if !changed => {}
                crate::ModelUpdate::Set(id) => *model = Some(id),
                crate::ModelUpdate::Keep | crate::ModelUpdate::Clear => {
                    *model = None;
                }
            }
        }
        if changed {
            next.clear_defaults(id);
        }
        self.commit(next, new_key, obsolete).await
    }

    pub async fn set_default(&mut self, id: ConnectionId) -> Result<()> {
        let _lock = self.begin().await?;
        let provider = self.get(id)?.provider;
        let mut next = self.settings.clone();
        next.defaults.insert(provider, id);
        self.commit(next, None, None).await
    }

    /// Supply a replacement when deleting a default with multiple alternatives.
    /// [`Error::Cleanup`] means the connection was deleted but its key remains.
    pub async fn delete(
        &mut self,
        id: ConnectionId,
        replacement: Option<ConnectionId>,
    ) -> Result<()> {
        let _lock = self.begin().await?;
        let connection = self.get(id)?;
        let provider = connection.provider;
        let mut next = self.settings.clone();
        next.connections.retain(|c| c.id != id);
        next.clear_defaults(id);
        if self.default_id(provider) == Some(id) {
            next.defaults.remove(&provider);
            if let Some(replacement) = replacement {
                next.defaults.insert(provider, replacement);
            } else if next.sole_connection(provider).is_err() {
                return Err(Error::ReplacementRequired);
            }
        } else if replacement.is_some() {
            return Err(Error::InvalidDefault);
        }
        self.commit(next, None, connection.secret_id).await
    }

    // Keep the old credential valid until its replacement is published.
    async fn commit(
        &mut self,
        mut next: Settings,
        new_key: Option<(ConnectionId, Secret)>,
        obsolete: Option<SecretId>,
    ) -> Result<()> {
        next.validate()?;
        let staged = if let Some((id, key)) = new_key {
            if key.expose().trim().is_empty() {
                return Err(Error::KeyRequired);
            }
            let connection = next.get(id)?;
            let secret_id = connection.secret_id.ok_or(Error::KeyRequired)?;
            let label = format!(
                "{} — {}",
                connection.provider.display_name(),
                connection.name
            );
            self.secrets.set(secret_id, &label, &key).await?;
            Some(secret_id)
        } else {
            None
        };
        if self.file.replace(next.clone()).await.is_err() {
            if let Some(id) = staged {
                self.secrets
                    .delete(id)
                    .await
                    .map_err(|source| Error::Rollback { id, source })?;
            }
            return Err(Error::Save);
        }
        self.settings = next;
        if let Some(id) = obsolete {
            self.secrets
                .delete(id)
                .await
                .map_err(|source| Error::Cleanup { id, source })?;
        }
        Ok(())
    }
}

enum Vault {
    System(SecretStore),
    #[cfg(test)]
    Memory(tests::Memory),
}

impl Vault {
    async fn get(&self, id: SecretId) -> secrets::Result<Option<Secret>> {
        match self {
            Self::System(store) => store.get(id).await,
            #[cfg(test)]
            Self::Memory(store) => store.get(id),
        }
    }

    async fn set(&self, id: SecretId, label: &str, value: &Secret) -> secrets::Result<()> {
        match self {
            Self::System(store) => store.set(id, label, value).await,
            #[cfg(test)]
            Self::Memory(store) => store.set(id, label, value),
        }
    }

    async fn delete(&self, id: SecretId) -> secrets::Result<()> {
        match self {
            Self::System(store) => store.delete(id).await,
            #[cfg(test)]
            Self::Memory(store) => store.delete(id),
        }
    }
}

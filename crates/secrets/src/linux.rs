use std::{sync::Arc, time::Duration};

use oo7::{
    Key,
    dbus::{
        self, ServiceError,
        api::{Collection, DBusSecret, Prompt, Properties, Service, Session},
    },
    zbus::{self, zvariant::OwnedObjectPath},
};

use crate::{Error, Operation, Result, Secret, SecretId, SecretStore, UnlockPolicy};

fn backend(error: dbus::Error) -> Error {
    match error {
        dbus::Error::Dismissed => Error::Cancelled,
        dbus::Error::Service(ServiceError::IsLocked(_)) => Error::Locked,
        dbus::Error::ZBus(zbus::Error::MethodError(name, ..))
        | dbus::Error::Service(ServiceError::ZBus(zbus::Error::MethodError(name, ..)))
            if matches!(
                name.as_str(),
                "org.freedesktop.DBus.Error.ServiceUnknown"
                    | "org.freedesktop.DBus.Error.NameHasNoOwner"
            ) =>
        {
            Error::Unavailable
        }
        _ => Error::Backend,
    }
}

fn attributes(id: SecretId) -> [(&'static str, String); 2] {
    [
        ("application", "app.actiona".to_owned()),
        ("secret-id", id.to_string()),
    ]
}

impl SecretStore {
    pub(super) async fn run(
        &self,
        id: SecretId,
        operation: Operation<'_>,
    ) -> Result<Option<Secret>> {
        let connection = zbus::connection::Builder::session()
            .map_err(|_| Error::Unavailable)?
            .method_timeout(Duration::from_secs(30))
            .build()
            .await
            .map_err(|_| Error::Unavailable)?;
        let service = Service::new(&connection)
            .await
            .map_err(|_| Error::Unavailable)?;
        let alias = dbus::Service::DEFAULT_COLLECTION;
        let interactive = self.policy == UnlockPolicy::Interactive;
        let collection = match service.read_alias(alias).await.map_err(backend)? {
            Some(collection) => collection,
            None if !matches!(operation, Operation::Set { .. }) => return Ok(None),
            None if !interactive => return Err(Error::Unavailable),
            None => service
                .create_collection("Default", Some(alias), None)
                .await
                .map_err(backend)?,
        };

        // A service can lock a collection or an individual item between the
        // property check and the operation. Allow one interactive retry.
        let result = operation
            .execute(&service, &collection, id, self.policy)
            .await;
        if interactive && matches!(result, Err(Error::Locked)) {
            operation
                .execute(&service, &collection, id, self.policy)
                .await
        } else {
            result
        }
    }
}

impl UnlockPolicy {
    const fn require_interaction(self) -> Result<()> {
        match self {
            Self::Interactive => Ok(()),
            Self::NonInteractive => Err(Error::Locked),
        }
    }
}

async fn ensure_unlocked(
    service: &Service,
    proxy: &zbus::Proxy<'_>,
    policy: UnlockPolicy,
) -> Result<()> {
    if !proxy
        .get_property::<bool>("Locked")
        .await
        .map_err(|_| Error::Backend)?
    {
        return Ok(());
    }
    policy.require_interaction()?;
    service
        .unlock(&[proxy.path()], None)
        .await
        .map_err(backend)?;
    Ok(())
}

// The lower-level oo7 API lets us decline prompts returned by CreateItem
// and Delete. The high-level wrappers automatically display those prompts.
async fn finish_prompt(
    proxy: &zbus::Proxy<'_>,
    path: OwnedObjectPath,
    policy: UnlockPolicy,
) -> Result<()> {
    if let Some(prompt) = Prompt::new(proxy.connection(), path)
        .await
        .map_err(backend)?
    {
        if let Err(error) = policy.require_interaction() {
            let _ = prompt.dismiss().await;
            return Err(error);
        }
        prompt.receive_completed(None).await.map_err(backend)?;
    }
    Ok(())
}

async fn encrypted_session(service: &Service) -> Result<(Arc<Session>, Arc<Key>)> {
    let private = Key::generate_private_key().map_err(|_| Error::Backend)?;
    let public = Key::generate_public_key(&private).map_err(|_| Error::Backend)?;
    let (remote, session) = service.open_session(Some(public)).await.map_err(backend)?;
    let key = Key::generate_aes_key(&private, &remote.ok_or(Error::Backend)?)
        .map_err(|_| Error::Backend)?;
    Ok((Arc::new(session), Arc::new(key)))
}

impl Operation<'_> {
    async fn execute(
        &self,
        service: &Service,
        collection: &Collection,
        id: SecretId,
        policy: UnlockPolicy,
    ) -> Result<Option<Secret>> {
        ensure_unlocked(service, collection.inner(), policy).await?;
        let attributes = attributes(id);
        let items = collection
            .search_items(&attributes)
            .await
            .map_err(backend)?;
        let item = match items.as_slice() {
            [] => None,
            [item] => {
                ensure_unlocked(service, item.inner(), policy).await?;
                Some(item)
            }
            _ => return Err(Error::Ambiguous),
        };

        match (self, item) {
            (Self::Get | Self::Delete, None) => Ok(None),
            (Self::Get, Some(item)) => {
                let (session, key) = encrypted_session(service).await?;
                let value = item
                    .secret(&session)
                    .await
                    .map_err(backend)?
                    .decrypt(Some(&key))
                    .map_err(backend)?;
                let text = str::from_utf8(value.as_bytes()).map_err(|_| Error::InvalidData)?;
                Ok(Some(Secret::new(text.to_owned())))
            }
            (Self::Set { label, secret }, _) => {
                let (session, key) = encrypted_session(service).await?;
                let value =
                    DBusSecret::new_encrypted(session, secret.expose(), &key).map_err(backend)?;
                let properties = Properties::for_item(&format!("Actiona — {label}"), &attributes);
                let (_, prompt): (OwnedObjectPath, OwnedObjectPath) = collection
                    .inner()
                    .call("CreateItem", &(properties, value, true))
                    .await
                    .map_err(|e| backend(ServiceError::from(e).into()))?;
                finish_prompt(collection.inner(), prompt, policy).await?;
                Ok(None)
            }
            (Self::Delete, Some(item)) => {
                let proxy = item.inner();
                let prompt = proxy
                    .call("Delete", &())
                    .await
                    .map_err(|e| backend(ServiceError::from(e).into()))?;
                finish_prompt(proxy, prompt, policy).await?;
                Ok(None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interaction_requires_opt_in() {
        assert_eq!(UnlockPolicy::Interactive.require_interaction(), Ok(()));
        assert_eq!(
            UnlockPolicy::NonInteractive.require_interaction(),
            Err(Error::Locked)
        );
    }

    #[test]
    fn lookup_uses_only_namespace_and_id() {
        let id = SecretId::new();
        assert_eq!(
            attributes(id),
            [
                ("application", "app.actiona".to_owned()),
                ("secret-id", id.to_string())
            ]
        );
    }

    #[test]
    fn backend_messages_are_discarded() {
        assert_eq!(backend(dbus::Error::Dismissed), Error::Cancelled);
        let locked = backend(ServiceError::IsLocked("sensitive".to_owned()).into());
        assert_eq!(locked, Error::Locked);
        let error = backend(dbus::Error::NotFound("sensitive".to_owned()));
        assert_eq!(error, Error::Backend);
        assert!(!format!("{error} {error:?} {locked} {locked:?}").contains("sensitive"));
    }
}

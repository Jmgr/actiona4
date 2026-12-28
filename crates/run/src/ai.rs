use std::io::{self, IsTerminal as _};

use ::ai::{
    Capability, CapabilitySupport, Client, Connection, ConnectionRef, ConnectionScope,
    ConnectionSelection, ConnectionStore, CreateConnection, CredentialUpdate, Discovery, Locality,
    ModelInfo, Provider, Secret, UnlockPolicy, UpdateConnection, Url,
};
use color_eyre::{
    Result,
    eyre::{ensure, eyre},
};
use config::{CommonSettings, Store};
use dialoguer::{Confirm, Password};
use serde::Serialize;
use strum::IntoEnumIterator as _;
use tokio::signal;
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

use crate::args::{AiCommands, AiConnectionCommands, AiKeyArgs, CapabilityArgs, DiscoveryArgs};

fn provider(id: &str) -> Result<Provider> {
    id.parse()
        .map_err(|_| eyre!("unknown AI provider, see `actiona-run ai providers`"))
}

fn target(args: &CapabilityArgs) -> Result<(ConnectionScope, Capability)> {
    let scope = args
        .scope
        .parse()
        .map_err(|_| eyre!("expected scope any, local or cloud"))?;
    let capability = args
        .capability
        .parse()
        .map_err(|_| eyre!("unknown capability, see `actiona-run ai providers`"))?;
    Ok((scope, capability))
}

fn named<'a>(store: &'a ConnectionStore, id: &str, name: &str) -> Result<&'a Connection> {
    Ok(store.resolve(&ConnectionRef {
        provider: provider(id)?,
        selection: ConnectionSelection::Named(name.to_owned()),
    })?)
}

fn parse_endpoint(value: Option<&str>) -> Result<Option<Url>> {
    value
        .map(Url::parse)
        .transpose()
        .map_err(|_| eyre!("invalid server URL"))
}

/// Keep the input buffer out of argument parsing, diagnostics and error chains.
fn read_key(mut input: impl io::Read) -> Result<Secret> {
    let mut buffer = Zeroizing::new(Vec::new());
    input
        .read_to_end(&mut buffer)
        .map_err(|_| eyre!("could not read API key from stdin"))?;
    let text = str::from_utf8(&buffer).map_err(|_| eyre!("API key must be UTF-8"))?;
    let text = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text);
    ensure!(
        !text.contains(['\n', '\r']),
        "expected a single line containing the API key"
    );
    ensure!(!text.trim().is_empty(), "expected a non-empty API key");
    Ok(Secret::new(text.to_owned()))
}

fn credential(
    key: &AiKeyArgs,
    required: bool,
    provider: Provider,
    name: &str,
    interactive: bool,
) -> Result<Option<Secret>> {
    if key.key_stdin {
        ensure!(
            !io::stdin().is_terminal(),
            "redirect stdin for --key-stdin or use --with-key"
        );
        return read_key(io::stdin().lock()).map(Some);
    }
    if !required && !key.with_key {
        return Ok(None);
    }
    ensure!(
        interactive,
        "API key required, use --key-stdin with redirected input"
    );
    let value = Password::new()
        .with_prompt(format!(
            "Enter API key for {} ({})",
            provider.display_name(),
            name.escape_debug()
        ))
        .interact()?;
    Ok(Some(Secret::new(value)))
}

async fn load_common() -> Result<Store<CommonSettings>> {
    let common = CommonSettings::new_store()?;
    common.load().await?;
    Ok(common)
}

pub async fn run(command: &AiCommands) -> Result<()> {
    // Controls work even if the connections file is damaged or the keyring
    // is unavailable. Leave first-run setup and unrelated state alone.
    let enabled = match command {
        AiCommands::Enable | AiCommands::Disable => {
            let common = load_common().await?;
            let enabled = matches!(command, AiCommands::Enable);
            common.with_mut(|s| s.ai_enabled = enabled).await?;
            enabled
        }
        AiCommands::Status { json } => {
            let common = load_common().await?;
            let enabled = common.with(|s| s.ai_enabled);
            if *json {
                return print_json(&serde_json::json!({ "enabled": enabled }));
            }
            enabled
        }
        AiCommands::Providers { json } => {
            let common = load_common().await?;
            ensure!(common.with(|s| s.ai_enabled), ::ai::Error::Disabled);
            return providers(*json);
        }
        AiCommands::Connections(command) => return connections(command).await,
    };
    println!("{}", if enabled { "enabled" } else { "disabled" });
    Ok(())
}

async fn connections(command: &AiConnectionCommands) -> Result<()> {
    let interactive = io::stdin().is_terminal() && io::stderr().is_terminal();
    let policy = if interactive {
        UnlockPolicy::Interactive
    } else {
        UnlockPolicy::NonInteractive
    };
    let mut store = ConnectionStore::open(policy).await?;
    match command {
        AiConnectionCommands::Test(query) => {
            let connection = selected(&store, query)?;
            let client = Client::new()?;
            let cancel = CancellationToken::new();
            interruptible(
                &cancel,
                client.test_connection(&store, connection.id, &cancel),
            )
            .await?;
            if query.json {
                print_json(&serde_json::json!({
                    "provider": connection.provider, "name": connection.name, "ok": true,
                }))?;
            } else {
                println!(
                    "Model catalogue accessible for {} ({}).",
                    connection.provider.display_name(),
                    connection.name.escape_debug()
                );
            }
        }
        AiConnectionCommands::Models { query, details } => {
            let connection = selected(&store, query)?;
            let client = Client::new()?;
            let cancel = CancellationToken::new();
            let discovery = interruptible(
                &cancel,
                client.list_models(&store, connection.id, *details, &cancel),
            )
            .await?;
            models(&discovery, query.json, *details)?;
        }
        AiConnectionCommands::List {
            provider: filter,
            json,
        } => {
            list(&store, filter.as_deref().map(provider).transpose()?, *json)?;
        }
        AiConnectionCommands::Add {
            provider: id,
            name,
            endpoint,
            text_model,
            image_model,
            key,
        } => {
            let provider = provider(id)?;
            let endpoint = parse_endpoint(endpoint.as_deref())?;
            let credential = credential(
                key,
                provider.requires_api_key(),
                provider,
                name,
                interactive,
            )?;
            store
                .create(CreateConnection {
                    provider,
                    text_model: text_model.clone(),
                    image_model: image_model.clone(),
                    name: name.clone(),
                    endpoint,
                    credential,
                })
                .await?;
            println!("Connection added.");
        }
        AiConnectionCommands::Edit {
            provider: id,
            connection,
            name,
            endpoint,
            reset_endpoint,
            text_model,
            image_model,
            clear_text_model,
            clear_image_model,
            key,
            remove_key,
        } => {
            ensure!(
                name.is_some()
                    || endpoint.is_some()
                    || *reset_endpoint
                    || text_model.is_some()
                    || *clear_text_model
                    || image_model.is_some()
                    || *clear_image_model
                    || *remove_key
                    || key.with_key
                    || key.key_stdin,
                "specify a change, see `actiona-run ai edit --help`"
            );
            let current = named(&store, id, connection)?;
            let endpoint = if *reset_endpoint {
                None
            } else {
                parse_endpoint(endpoint.as_deref())?.or_else(|| current.endpoint.clone())
            };
            let credential = if *remove_key {
                CredentialUpdate::Remove
            } else {
                credential(key, false, current.provider, &current.name, interactive)?
                    .map_or(CredentialUpdate::Keep, CredentialUpdate::Replace)
            };
            let update_model = |model: &Option<String>, clear| {
                if clear {
                    ai::ModelUpdate::Clear
                } else {
                    model
                        .clone()
                        .map_or(ai::ModelUpdate::Keep, ai::ModelUpdate::Set)
                }
            };
            let name = name.as_ref().unwrap_or(&current.name);
            if name.trim() != current.name {
                eprintln!("Warning: scripts using the previous connection name may need updating.");
            }
            store
                .update(
                    current.id,
                    UpdateConnection {
                        text_model: update_model(text_model, *clear_text_model),
                        image_model: update_model(image_model, *clear_image_model),
                        name: name.clone(),
                        endpoint,
                        credential,
                    },
                )
                .await?;
            println!("Connection updated.");
        }
        AiConnectionCommands::Remove {
            provider,
            name,
            replacement,
            yes,
        } => {
            let current = named(&store, provider, name)?;
            let replacement = replacement
                .as_deref()
                .map(|name| named(&store, provider, name).map(|c| c.id))
                .transpose()?;
            ensure!(
                *yes || interactive,
                "use --yes to remove a connection without an interactive terminal"
            );
            eprintln!("Warning: scripts using this connection name may stop working.");
            if !yes
                && !Confirm::new()
                    .with_prompt(format!(
                        "Remove {} ({}) and its saved key?",
                        current.provider.display_name(),
                        current.name.escape_debug()
                    ))
                    .default(false)
                    .interact()?
            {
                eprintln!("Cancelled.");
                return Ok(());
            }
            store.delete(current.id, replacement).await?;
            println!("Connection removed.");
        }
        AiConnectionCommands::Default {
            provider: id,
            name,
            json,
        } => {
            if let Some(name) = name {
                store.set_default(named(&store, id, name)?.id).await?;
                println!("Provider default updated.");
            } else {
                let current = store.resolve(&ConnectionRef {
                    provider: provider(id)?,
                    selection: ConnectionSelection::Any,
                })?;
                if *json {
                    print_json(&ConnectionInfo::new(&store, current)?)?;
                } else {
                    println!("{}", current.name);
                }
            }
        }
        AiConnectionCommands::Defaults { json } => defaults(&store, *json)?,
        AiConnectionCommands::SetDefault {
            target: args,
            provider,
            name,
        } => {
            let (scope, capability) = target(args)?;
            store
                .set_capability_default(scope, capability, Some(named(&store, provider, name)?.id))
                .await?;
            println!("Capability default updated.");
        }
        AiConnectionCommands::ClearDefault { target: args } => {
            let (scope, capability) = target(args)?;
            store
                .set_capability_default(scope, capability, None)
                .await?;
            println!("Capability default cleared.");
        }
    }
    Ok(())
}

fn selected<'a>(store: &'a ConnectionStore, query: &DiscoveryArgs) -> Result<&'a Connection> {
    Ok(store.resolve(&ConnectionRef {
        provider: provider(&query.provider)?,
        selection: query
            .connection
            .clone()
            .map_or(ConnectionSelection::Any, ConnectionSelection::Named),
    })?)
}

async fn interruptible<T>(
    cancel: &CancellationToken,
    operation: impl Future<Output = ::ai::Result<T>>,
) -> Result<T> {
    let mut operation = Box::pin(operation);
    tokio::select! {
        result = &mut operation => Ok(result?),
        signal = signal::ctrl_c() => {
            signal?;
            cancel.cancel();
            Ok(operation.await?)
        }
    }
}

fn model_flags(model: &ModelInfo) -> String {
    let mut flags = Vec::new();
    for capability in Capability::iter() {
        let name = capability.into_str();
        let support = model.support(capability);
        let source = if model.capabilities[&capability].is_unknown() {
            " [catalogue]"
        } else {
            ""
        };
        match support {
            CapabilitySupport::Supported => flags.push(format!("{name}{source}")),
            CapabilitySupport::Unsupported => flags.push(format!("{name} (unsupported){source}")),
            CapabilitySupport::Unknown => {}
        }
    }
    if flags.is_empty() {
        "unknown".to_owned()
    } else {
        flags.join(", ")
    }
}

fn models(discovery: &Discovery, json: bool, details: bool) -> Result<()> {
    for warning in &discovery.warnings {
        eprintln!(
            "Warning: could not read details for {} ({})",
            warning.model_id.escape_debug(),
            warning.error
        );
    }
    if json {
        return print_json(&discovery.models);
    }
    if discovery.models.is_empty() {
        println!("The model catalogue is empty.");
        return Ok(());
    }
    println!(
        "{:<12} {:<28} {:<22} CAPABILITIES (others unknown)",
        "KIND", "ID", "DISPLAY NAME"
    );
    for model in &discovery.models {
        println!(
            "{:<12} {:<28} {:<22} {}",
            model.kind.into_str(),
            model.id.escape_debug().to_string(),
            model.name().unwrap_or("-").escape_debug().to_string(),
            model_flags(model)
        );
        if details && let Some(info) = &model.catalogue {
            if let Some(description) = &info.description {
                println!("    {}", description.escape_debug());
            }
            if let Some(context) = info.context_window {
                println!("    Context window {context} tokens");
            }
            if let Some(pricing) = info.pricing {
                println!(
                    "    Base USD per million tokens  input ${}  output ${}",
                    pricing.input, pricing.output
                );
            }
        }
    }
    Ok(())
}

fn print_json(value: &impl Serialize) -> Result<()> {
    println!("{}", serde_json::to_string(value)?);
    Ok(())
}

#[derive(Serialize)]
struct ConnectionInfo<'a> {
    provider: Provider,
    name: &'a str,
    locality: &'static str,
    endpoint: Url,
    #[serde(skip_serializing_if = "Option::is_none")]
    text_model: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    image_model: Option<&'a str>,
    key_configured: bool,
    default: bool,
}

impl<'a> ConnectionInfo<'a> {
    fn new(store: &ConnectionStore, connection: &'a Connection) -> Result<Self> {
        Ok(Self {
            provider: connection.provider,
            name: &connection.name,
            locality: match connection.locality()? {
                Locality::Local => "local",
                Locality::LocalNetwork => "local-network",
                Locality::Cloud => "cloud",
            },
            endpoint: connection.effective_endpoint()?,
            text_model: connection.text_model.as_deref(),
            image_model: connection.image_model.as_deref(),
            key_configured: connection.secret_id.is_some(),
            default: store.default_id(connection.provider) == Some(connection.id),
        })
    }
}

fn list(store: &ConnectionStore, filter: Option<Provider>, json: bool) -> Result<()> {
    let rows = store
        .list()
        .iter()
        .filter(|c| filter.is_none_or(|p| p == c.provider))
        .map(|c| ConnectionInfo::new(store, c))
        .collect::<Result<Vec<_>>>()?;
    if json {
        return print_json(&rows);
    }
    println!(
        "{:<19} {:<20} {:<14} {:<11} {:<8} ENDPOINT  TEXT MODEL  IMAGE MODEL",
        "PROVIDER", "NAME", "LOCALITY", "API KEY", "DEFAULT"
    );
    for row in rows {
        println!(
            "{:<19} {:<20} {:<14} {:<11} {:<8} {}  {}  {}",
            row.provider.id(),
            row.name.escape_debug().to_string(),
            row.locality,
            if row.key_configured {
                "Configured"
            } else {
                "None"
            },
            if row.default { "Yes" } else { "No" },
            row.endpoint,
            row.text_model.unwrap_or("-").escape_debug(),
            row.image_model.unwrap_or("-").escape_debug()
        );
    }
    Ok(())
}

#[derive(Serialize)]
struct ProviderInfo {
    provider: Provider,
    display_name: &'static str,
    api_key_required: bool,
    configurable_endpoint: bool,
    default_endpoint: Option<&'static str>,
    supported: Vec<Capability>,
    unknown: Vec<Capability>,
}

fn providers(json: bool) -> Result<()> {
    let rows = Provider::iter()
        .map(|provider| {
            let capabilities = |support| {
                Capability::iter()
                    .filter(|&c| provider.capability(c) == support)
                    .collect()
            };
            ProviderInfo {
                provider,
                display_name: provider.display_name(),
                api_key_required: provider.requires_api_key(),
                configurable_endpoint: provider.configurable_endpoint(),
                default_endpoint: provider.default_endpoint(),
                supported: capabilities(CapabilitySupport::Supported),
                unknown: capabilities(CapabilitySupport::Unknown),
            }
        })
        .collect::<Vec<_>>();
    if json {
        return print_json(&rows);
    }
    println!(
        "{:<19} {:<9} CAPABILITIES (? = unknown)",
        "PROVIDER", "API KEY"
    );
    for row in rows {
        let hints = row
            .supported
            .iter()
            .map(|c| c.into_str().to_owned())
            .chain(row.unknown.iter().map(|c| format!("{}?", c.into_str())))
            .collect::<Vec<_>>();
        println!(
            "{:<19} {:<9} {}",
            row.provider.id(),
            if row.api_key_required {
                "Required"
            } else {
                "Optional"
            },
            hints.join(", ")
        );
    }
    Ok(())
}

#[derive(Serialize)]
struct DefaultInfo<'a> {
    scope: ConnectionScope,
    capability: Capability,
    provider: Provider,
    name: &'a str,
}

fn defaults(store: &ConnectionStore, json: bool) -> Result<()> {
    let mut rows = Vec::new();
    for scope in ConnectionScope::iter() {
        for capability in Capability::iter() {
            if let Some(id) = store.capability_default(scope, capability) {
                let connection = store.get(id)?;
                rows.push(DefaultInfo {
                    scope,
                    capability,
                    provider: connection.provider,
                    name: &connection.name,
                });
            }
        }
    }
    if json {
        return print_json(&rows);
    }
    println!(
        "{:<8} {:<20} {:<19} NAME",
        "SCOPE", "CAPABILITY", "PROVIDER"
    );
    for row in rows {
        println!(
            "{:<8} {:<20} {:<19} {}",
            row.scope.into_str(),
            row.capability.into_str(),
            row.provider.id(),
            row.name.escape_debug()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;
    use crate::args::Args;

    #[test]
    fn model_flags_distinguish_catalogue_and_reported_support() {
        let mut model = ModelInfo::new("gpt-4o-mini".into());
        ai::CloudCatalogue::bundled().enrich(Provider::OpenAi, &mut model);
        assert!(model_flags(&model).contains("text-generation [catalogue]"));
        model
            .capabilities
            .insert(Capability::TextGeneration, CapabilitySupport::Unsupported);
        ai::CloudCatalogue::bundled().enrich(Provider::OpenAi, &mut model);
        let flags = model_flags(&model);
        assert!(flags.contains("text-generation (unsupported)"));
        assert!(!flags.contains("text-generation (unsupported) [catalogue]"));
    }

    #[test]
    fn cli_identifiers_agree_with_portable_identifiers() {
        for p in Provider::iter() {
            assert_eq!(provider(p.id()).expect("provider"), p);
        }
        for scope in ConnectionScope::iter() {
            assert_eq!(
                serde_json::to_value(scope).expect("scope"),
                scope.into_str()
            );
            for capability in Capability::iter() {
                assert_eq!(
                    serde_json::to_value(capability).expect("capability"),
                    capability.into_str()
                );
                let args = CapabilityArgs {
                    scope: scope.into_str().to_owned(),
                    capability: capability.into_str().to_owned(),
                };
                assert_eq!(target(&args).expect("parse"), (scope, capability));
            }
        }
    }

    #[test]
    fn key_input_preserves_spaces_and_rejects_malformed_values() {
        for ending in ["", "\r\n", "\n"] {
            let input = format!("  clé  {ending}");
            assert_eq!(
                read_key(input.as_bytes()).expect("one line").expose(),
                "  clé  "
            );
        }
        for input in [
            b"".as_slice(),
            b" \n",
            b"private\nextra",
            b"private\n\n",
            b"private\rtext",
            b"private\xff",
        ] {
            let error = read_key(input).expect_err("invalid key");
            assert!(!format!("{error:?}").contains("private"));
        }
    }

    #[test]
    fn conflicting_flags_are_rejected() {
        for flags in [
            ["--with-key", "--key-stdin"],
            ["--with-key", "--remove-key"],
            ["--key-stdin", "--remove-key"],
            ["--endpoint=https://example.com", "--reset-endpoint"],
            ["--key", "plaintext"],
        ] {
            let args = ["actiona-run", "ai", "edit", "ollama", "Home"]
                .into_iter()
                .chain(flags);
            assert!(Args::try_parse_from(args).is_err());
        }
        assert!(
            Args::try_parse_from(["actiona-run", "ai", "default", "ollama", "Home", "--json"])
                .is_err()
        );
    }
}

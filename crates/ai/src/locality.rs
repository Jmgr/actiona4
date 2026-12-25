use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};
use strum::{EnumIter, EnumString, IntoStaticStr};
use url::{Host, Url};

use crate::{Connection, ConnectionRef, Result};

/// Classification of the configured endpoint. A local proxy may still forward
/// requests elsewhere. No DNS resolution or server probing is performed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Locality {
    Local,
    LocalNetwork,
    Cloud,
}

impl Locality {
    pub(crate) fn from_url(url: &Url) -> Self {
        match url.host() {
            Some(Host::Domain(host)) => {
                let host = host.strip_suffix('.').unwrap_or(host);
                match host.rsplit_once('.') {
                    None if host == "localhost" => Self::Local,
                    None | Some((_, "local")) => Self::LocalNetwork,
                    Some((name, "arpa")) if name.rsplit('.').next() == Some("home") => {
                        Self::LocalNetwork
                    }
                    Some(_) => Self::Cloud,
                }
            }
            Some(Host::Ipv4(ip)) => Self::from_ipv4(ip),
            Some(Host::Ipv6(ip)) if ip.is_loopback() => Self::Local,
            Some(Host::Ipv6(ip)) if ip.is_unique_local() || ip.is_unicast_link_local() => {
                Self::LocalNetwork
            }
            Some(Host::Ipv6(ip)) => ip.to_ipv4_mapped().map_or(Self::Cloud, Self::from_ipv4),
            None => Self::Cloud,
        }
    }

    const fn from_ipv4(ip: Ipv4Addr) -> Self {
        if ip.is_loopback() {
            Self::Local
        } else if ip.is_private() || ip.is_link_local() {
            Self::LocalNetwork
        } else {
            Self::Cloud
        }
    }
}

impl Connection {
    /// Derived from the effective URL so changing a server cannot leave a stale label.
    pub fn locality(&self) -> Result<Locality> {
        self.effective_endpoint()
            .map(|url| Locality::from_url(&url))
    }
}

/// A strict endpoint constraint for provider-independent selection.
#[derive(
    Clone,
    Copy,
    Debug,
    Deserialize,
    EnumIter,
    EnumString,
    Eq,
    IntoStaticStr,
    Ord,
    PartialEq,
    PartialOrd,
    Serialize,
)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase", const_into_str)]
pub enum ConnectionScope {
    Any,
    /// Loopback only. LAN and cloud services are excluded.
    Local,
    Cloud,
}

impl ConnectionScope {
    #[must_use]
    pub const fn matches(self, locality: Locality) -> bool {
        matches!(
            (self, locality),
            (Self::Any, _) | (Self::Local, Locality::Local) | (Self::Cloud, Locality::Cloud)
        )
    }
}

/// Portable action target. Provider selections retain their existing wire format.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged, try_from = "crate::connection::TargetFields")]
pub enum ConnectionTarget {
    Provider(ConnectionRef),
    Automatic { connection: ConnectionScope },
}

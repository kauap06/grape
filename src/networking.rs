//! IPv4 interface enumeration and Radmin VPN preference.
//!
//! The original launcher guessed the host address with PowerShell and a
//! configuration file. The native version asks Windows directly through
//! GetAdaptersAddresses, which also exposes the friendly adapter name used to
//! recognise "Radmin VPN" and to let the host choose another interface.

use serde::Serialize;
use std::net::Ipv4Addr;
use std::sync::RwLock;

#[derive(Clone, Debug, Serialize)]
pub struct Adapter {
    pub name: String,
    pub description: String,
    pub interface_index: u32,
    pub address: String,
    pub prefix: u8,
    pub broadcast: String,
    pub if_type: u32,
    pub radmin: bool,
    pub metric: u32,
}

impl Adapter {
    pub fn label(&self) -> String {
        if !self.name.trim().is_empty() {
            self.name.trim().to_string()
        } else if !self.description.trim().is_empty() {
            self.description.trim().to_string()
        } else {
            format!("Adaptador {}", self.interface_index)
        }
    }

    pub fn score(&self) -> i64 {
        let mut score = 0i64;
        if self.radmin {
            score += 1000;
        }
        let identity = format!("{} {}", self.name, self.description).to_lowercase();
        if !identity.contains("virtual")
            && !identity.contains("vpn")
            && !identity.contains("tap")
            && !identity.contains("tun")
            && !identity.contains("hyper-v")
            && !identity.contains("vmware")
            && !identity.contains("virtualbox")
            && !identity.contains("loopback")
            && !identity.contains("bluetooth")
        {
            score += 20;
        }
        if self.if_type == 6 || self.if_type == 71 {
            score += 10;
        }
        score -= (self.metric / 100).min(30) as i64;
        score
    }
}

pub fn is_radmin(name: &str, description: &str, address: Ipv4Addr) -> bool {
    let identity = format!("{} {}", name, description).to_lowercase();
    identity.contains("radmin") || address.octets()[0] == 26
}

pub fn is_private(address: Ipv4Addr) -> bool {
    let [a, b, ..] = address.octets();
    a == 10
        || (a == 172 && (16..=31).contains(&b))
        || (a == 192 && b == 168)
        || (a == 100 && (64..=127).contains(&b))
}

pub fn is_usable(address: Ipv4Addr) -> bool {
    let [a, b, ..] = address.octets();
    if a == 0 || a == 127 || a >= 224 {
        return false;
    }
    !(a == 169 && b == 254)
}

pub fn prefix_mask(prefix: u8) -> u32 {
    if prefix == 0 {
        0
    } else if prefix >= 32 {
        u32::MAX
    } else {
        u32::MAX << (32 - prefix)
    }
}

pub fn broadcast(address: Ipv4Addr, prefix: u8) -> Ipv4Addr {
    let ip = u32::from(address);
    Ipv4Addr::from((ip & prefix_mask(prefix)) | !prefix_mask(prefix))
}

/// All usable local IPv4 addresses, Radmin first when present.
pub fn enumerate() -> Vec<Adapter> {
    let mut adapters = platform::enumerate();
    adapters.sort_by(|a, b| {
        b.score()
            .cmp(&a.score())
            .then_with(|| a.label().to_lowercase().cmp(&b.label().to_lowercase()))
            .then_with(|| a.address.cmp(&b.address))
    });
    adapters
}

pub fn select<'a>(adapters: &'a [Adapter], configured: Option<&str>) -> Option<&'a Adapter> {
    if let Some(wanted) = configured {
        if let Some(found) = adapters.iter().find(|adapter| adapter.address == wanted) {
            return Some(found);
        }
    }
    adapters.first()
}

pub fn same_subnet(peer: Ipv4Addr, local: Ipv4Addr, prefix: u8) -> bool {
    let mask = prefix_mask(prefix);
    (u32::from(peer) & mask) == (u32::from(local) & mask)
}

#[cfg(windows)]
mod platform {
    use super::{broadcast, is_private, is_radmin, is_usable, Adapter};
    use std::net::Ipv4Addr;
    use windows::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_INCLUDE_PREFIX, GAA_FLAG_SKIP_ANYCAST,
        GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

    const ERROR_BUFFER_OVERFLOW: u32 = 111;

    pub fn enumerate() -> Vec<Adapter> {
        let mut size: u32 = 16 * 1024;
        let mut buffer: Vec<usize>;
        let mut result: u32;

        loop {
            buffer = vec![0usize; (size as usize).div_ceil(8)];
            let mut current_size = size;
            result = unsafe {
                GetAdaptersAddresses(
                    AF_INET.0 as u32,
                    GAA_FLAG_INCLUDE_PREFIX
                        | GAA_FLAG_SKIP_ANYCAST
                        | GAA_FLAG_SKIP_MULTICAST
                        | GAA_FLAG_SKIP_DNS_SERVER,
                    None,
                    Some(buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
                    &mut current_size,
                )
            };
            if result == ERROR_BUFFER_OVERFLOW {
                size = current_size.max(size.saturating_mul(2));
                if size > 4 * 1024 * 1024 {
                    return Vec::new();
                }
                continue;
            }
            break;
        }

        if result != 0 {
            tracing::warn!("GetAdaptersAddresses falhou (código {})", result);
            return Vec::new();
        }

        let mut adapters = Vec::new();
        let mut node = buffer.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while !node.is_null() {
            let info = unsafe { &*node };
            node = info.Next;

            if info.OperStatus != IfOperStatusUp {
                continue;
            }

            let name = unsafe { info.FriendlyName.to_string() }.unwrap_or_default();
            let description = unsafe { info.Description.to_string() }.unwrap_or_default();
            let if_type = info.IfType;

            let mut unicast = info.FirstUnicastAddress;
            while !unicast.is_null() {
                let entry = unsafe { &*unicast };
                unicast = entry.Next;

                if entry.Address.lpSockaddr.is_null() {
                    continue;
                }
                let sockaddr = entry.Address.lpSockaddr as *const SOCKADDR_IN;
                let family = unsafe { (*sockaddr).sin_family };
                if family != AF_INET {
                    continue;
                }
                let raw = unsafe { (*sockaddr).sin_addr.S_un.S_addr };
                let address = Ipv4Addr::from(u32::from_be(raw));
                if !is_usable(address) {
                    continue;
                }
                let radmin = is_radmin(&name, &description, address);
                // Discovery and invitations stay on Radmin/LAN/private links.
                if !radmin && !is_private(address) {
                    continue;
                }

                let prefix = if entry.OnLinkPrefixLength == 0 {
                    24
                } else {
                    entry.OnLinkPrefixLength
                };
                adapters.push(Adapter {
                    name: name.clone(),
                    description: description.clone(),
                    interface_index: unsafe { info.Anonymous1.Anonymous.IfIndex },
                    address: address.to_string(),
                    prefix,
                    broadcast: broadcast(address, prefix).to_string(),
                    if_type,
                    radmin,
                    metric: info.Ipv4Metric,
                });
            }
        }

        adapters
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Adapter;
    pub fn enumerate() -> Vec<Adapter> {
        Vec::new()
    }
}

/// Cached interface list shared by the HTTP host endpoints and the discovery
/// daemon. Refreshes hit Windows directly; reads stay lock-only.
#[derive(Default)]
pub struct NetworkState {
    inner: RwLock<Vec<Adapter>>,
}

impl NetworkState {
    pub fn new() -> Self {
        let state = Self::default();
        state.refresh();
        state
    }

    pub fn refresh(&self) -> Vec<Adapter> {
        let adapters = enumerate();
        if let Ok(mut guard) = self.inner.write() {
            *guard = adapters.clone();
        }
        adapters
    }

    pub fn list(&self) -> Vec<Adapter> {
        self.inner
            .read()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn selected(&self, configured: Option<&str>) -> Option<Adapter> {
        let adapters = self.list();
        select(&adapters, configured).cloned()
    }
}

pub fn parse_ipv4(value: &str) -> Option<Ipv4Addr> {
    value.trim().parse::<Ipv4Addr>().ok()
}

/// IPv4 addresses that may appear in an invitation code. Mirrors the original
/// RoomCode::isShareableIpv4 check (no unspecified, loopback, multicast or
/// link-local addresses).
pub fn is_shareable(address: Ipv4Addr) -> bool {
    let [a, b, ..] = address.octets();
    a != 0 && a != 127 && a < 224 && !(a == 169 && b == 254)
}

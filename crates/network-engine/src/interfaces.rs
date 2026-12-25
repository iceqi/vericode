use std::net::{IpAddr, Ipv4Addr};
use vericode_core::{NetworkBindMode, NetworkInterfaceInfo, VericodeError, VericodeResult};

/// Enumerates all IPv4 network interfaces currently available on the host.
pub fn list_ipv4_interfaces() -> Vec<NetworkInterfaceInfo> {
    let Ok(addrs) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };

    let mut result = Vec::new();
    for iface in addrs {
        if let IpAddr::V4(v4) = iface.ip() {
            if v4.is_link_local() {
                continue;
            }
            result.push(NetworkInterfaceInfo {
                name: iface.name,
                ip: v4.to_string(),
                is_loopback: v4.is_loopback(),
            });
        }
    }

    // Prefer non-loopback private LAN addresses first.
    result.sort_by_key(|info| {
        let priority = if info.is_loopback {
            3
        } else if info.ip.starts_with("192.168.") {
            0
        } else if info.ip.starts_with("10.") {
            1
        } else {
            2
        };
        (priority, info.name.clone(), info.ip.clone())
    });

    result
}

/// Resolved bind target and advertised LAN IPv4 addresses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedBindPlan {
    pub bind_ip: Ipv4Addr,
    pub advertised_ips: Vec<String>,
}

/// Resolves bind IP and advertised LAN IPv4 addresses from user network settings.
pub fn resolve_bind_plan(
    mode: NetworkBindMode,
    bind_value: Option<&str>,
    interfaces: &[NetworkInterfaceInfo],
) -> VericodeResult<ResolvedBindPlan> {
    let lan_ips: Vec<String> = interfaces
        .iter()
        .filter(|i| !i.is_loopback)
        .map(|i| i.ip.clone())
        .collect();

    match mode {
        NetworkBindMode::Auto | NetworkBindMode::AllIpv4 => Ok(ResolvedBindPlan {
            bind_ip: Ipv4Addr::UNSPECIFIED,
            advertised_ips: if lan_ips.is_empty() {
                vec!["127.0.0.1".to_string()]
            } else {
                lan_ips
            },
        }),
        NetworkBindMode::Interface => {
            let target_name = bind_value
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    VericodeError::InvalidInput("Network interface name is required".to_string())
                })?;

            let matched = interfaces
                .iter()
                .find(|i| i.name == target_name)
                .ok_or_else(|| {
                    VericodeError::Network(format!(
                        "Network interface '{target_name}' has no active IPv4 address"
                    ))
                })?;

            let ip: Ipv4Addr = matched.ip.parse().map_err(|_| {
                VericodeError::Network(format!("Invalid IPv4 address on interface {target_name}"))
            })?;

            Ok(ResolvedBindPlan {
                bind_ip: ip,
                advertised_ips: vec![ip.to_string()],
            })
        }
        NetworkBindMode::ManualIp => {
            let target_ip = bind_value
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    VericodeError::InvalidInput("Manual IPv4 address is required".to_string())
                })?;

            let ip: Ipv4Addr = target_ip.parse().map_err(|_| {
                VericodeError::InvalidInput(format!("Invalid manual IPv4 address: {target_ip}"))
            })?;

            Ok(ResolvedBindPlan {
                bind_ip: ip,
                advertised_ips: vec![ip.to_string()],
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_auto_interface_and_manual_ip_modes() {
        let ifaces = vec![
            NetworkInterfaceInfo {
                name: "en0".to_string(),
                ip: "192.168.1.42".to_string(),
                is_loopback: false,
            },
            NetworkInterfaceInfo {
                name: "lo0".to_string(),
                ip: "127.0.0.1".to_string(),
                is_loopback: true,
            },
        ];

        let auto = resolve_bind_plan(NetworkBindMode::Auto, None, &ifaces).unwrap();
        assert_eq!(auto.bind_ip, Ipv4Addr::UNSPECIFIED);
        assert_eq!(auto.advertised_ips, vec!["192.168.1.42"]);

        let by_iface = resolve_bind_plan(NetworkBindMode::Interface, Some("en0"), &ifaces).unwrap();
        assert_eq!(by_iface.bind_ip, Ipv4Addr::new(192, 168, 1, 42));

        let manual =
            resolve_bind_plan(NetworkBindMode::ManualIp, Some("10.0.0.18"), &ifaces).unwrap();
        assert_eq!(manual.bind_ip, Ipv4Addr::new(10, 0, 0, 18));
    }
}

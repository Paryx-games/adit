//! Port forwarding help: UPnP, what the router says its address is, and a reachability check.

use crate::core::{Core, Status};
use crate::props;
use crate::util::R;
use igd_next::aio::tokio::{search_gateway, Tokio};
use igd_next::{PortMappingProtocol, SearchOptions};
use serde::Serialize;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::time::timeout;

/// Routers drop a mapping when its lease ends, so it is renewed well before that.
const LEASE_SECS: u32 = 3600;
pub const RENEW_EVERY: Duration = Duration::from_secs(1800);
const NAME: &str = "Adit Minecraft server";

/// The address other devices on this network would use to reach this PC.
pub fn lan_ip() -> Option<IpAddr> {
    // connecting a UDP socket sends nothing, it only reveals which local address would be used
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("192.0.2.1:9")?;
            s.local_addr()
        })
        .ok()
        .map(|a| a.ip())
}

/// Private, shared (carrier grade NAT), loopback and link local addresses cannot be reached from the internet.
pub fn is_unroutable(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || (o[0] == 100 && (64..=127).contains(&o[1]))
        }
        IpAddr::V6(v6) => {
            v6.is_loopback() || v6.is_unspecified() || (v6.segments()[0] & 0xfe00) == 0xfc00
        }
    }
}

async fn gateway() -> R<igd_next::aio::Gateway<Tokio>> {
    let mut options = SearchOptions::default();
    options.timeout = Some(Duration::from_secs(4));
    options.single_search_timeout = Some(Duration::from_secs(2));
    search_gateway(options)
        .await
        .map_err(|_| "No router answered. UPnP may be switched off on it, or this network has no router you control.".to_string())
}

const TCP: &[PortMappingProtocol] = &[PortMappingProtocol::TCP];
/// Bedrock connections use both.
const BOTH: &[PortMappingProtocol] = &[PortMappingProtocol::TCP, PortMappingProtocol::UDP];

fn protocols(udp: bool) -> &'static [PortMappingProtocol] {
    if udp {
        BOTH
    } else {
        TCP
    }
}

/// Opens `port` on the router and returns the address the router says it has.
pub async fn open(port: u16, udp: bool) -> R<Option<IpAddr>> {
    let lan = match lan_ip() {
        Some(IpAddr::V4(v4)) => v4,
        _ => return Err("Could not tell which network address this PC uses".into()),
    };
    let gateway = gateway().await?;
    for protocol in protocols(udp) {
        gateway
            .add_port(
                *protocol,
                port,
                SocketAddr::new(IpAddr::V4(lan), port),
                LEASE_SECS,
                NAME,
            )
            .await
            .map_err(|e| format!("The router refused to open port {port}: {e}"))?;
    }
    Ok(gateway.get_external_ip().await.ok())
}

pub async fn close(port: u16, udp: bool) -> R<()> {
    let gateway = gateway().await?;
    for protocol in protocols(udp) {
        gateway
            .remove_port(*protocol, port)
            .await
            .map_err(|e| format!("The router would not close port {port}: {e}"))?;
    }
    Ok(())
}

/// Opens a server's ports and remembers them. Failure is reported, never fatal.
pub async fn open_for(core: &Arc<Core>, id: &str) {
    let Ok(server) = core.server(id) else { return };
    let mut wanted = vec![(props::port(&server.game_dir()), false)];
    if server.bedrock.port != 0 {
        wanted.push((server.bedrock.port, true));
    }
    for (port, udp) in wanted {
        match open(port, udp).await {
            Ok(ip) => {
                core.mappings
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .entry(id.to_string())
                    .or_default()
                    .push((port, udp));
                let shown = ip.map_or(String::new(), |ip| format!(" ({ip})"));
                core.log(
                    id,
                    "you",
                    format!("Opened port {port} on the router{shown}"),
                );
            }
            Err(e) => core.log(id, "warn", format!("UPnP: {e}")),
        }
    }
}

pub async fn close_for(core: &Arc<Core>, id: &str) {
    let ports = core
        .mappings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(id)
        .unwrap_or_default();
    for (port, udp) in ports {
        match close(port, udp).await {
            Ok(()) => core.log(id, "you", format!("Closed port {port} on the router")),
            Err(e) => core.log(id, "warn", format!("UPnP: {e}")),
        }
    }
}

/// Renews every mapping Adit holds, since routers forget them when the lease ends.
pub async fn renew_all(core: &Arc<Core>) {
    let held: Vec<(String, u16, bool)> = core
        .mappings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .flat_map(|(id, ports)| ports.iter().map(|(port, udp)| (id.clone(), *port, *udp)))
        .collect();
    for (id, port, udp) in held {
        if core.live(&id, |l| l.status) == Status::Stopped {
            continue;
        }
        if let Err(e) = open(port, udp).await {
            core.log(&id, "warn", format!("UPnP renewal: {e}"));
        }
    }
}

pub async fn close_all(core: &Arc<Core>) {
    let ids: Vec<String> = core
        .mappings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .keys()
        .cloned()
        .collect();
    for id in ids {
        close_for(core, &id).await;
    }
}

#[derive(Clone, Copy, Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Ok,
    Info,
    Warn,
    Bad,
}

#[derive(Clone, Serialize, Debug)]
pub struct Finding {
    pub level: Level,
    pub text: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub port: u16,
    pub lan_ip: Option<String>,
    pub router_ip: Option<String>,
    pub address_checked: Option<String>,
    /// `None` when the internet check was not asked for or could not run.
    pub reachable: Option<bool>,
    pub findings: Vec<Finding>,
}

fn finding(level: Level, text: impl Into<String>) -> Finding {
    Finding {
        level,
        text: text.into(),
    }
}

#[derive(serde::Deserialize)]
struct Pinged {
    #[serde(default)]
    online: bool,
}

/// Looks at everything between the game and the internet. `internet` also asks a public
/// service to connect to the server, which sends it the address being tested.
pub async fn report(core: &Arc<Core>, id: &str, internet: bool) -> R<Report> {
    let server = core.server(id)?;
    let port = props::port(&server.game_dir());
    let running = core.live(id, |l| l.status) == Status::Running;
    let mut findings = Vec::new();
    let lan = lan_ip();

    let listening = timeout(
        Duration::from_millis(800),
        TcpStream::connect((Ipv4Addr::LOCALHOST, port)),
    )
    .await
    .is_ok_and(|r| r.is_ok());
    if listening {
        findings.push(finding(
            Level::Ok,
            format!("Something is listening on port {port} on this PC."),
        ));
    } else if running {
        findings.push(finding(
            Level::Warn,
            format!("The server is running but nothing answers on port {port} yet. It may still be starting."),
        ));
    } else {
        findings.push(finding(
            Level::Info,
            "The server is stopped, so nothing can connect yet. Start it to test the rest.",
        ));
    }
    if let Some(lan) = lan {
        findings.push(finding(
            Level::Info,
            format!("Friends on your network connect to {lan}:{port}."),
        ));
    }

    if server.bedrock.port != 0 {
        findings.push(finding(
            Level::Info,
            format!(
                "Bedrock players use port {}. Forwarding it by hand needs both TCP and UDP.",
                server.bedrock.port
            ),
        ));
    }

    let mut router_ip = None;
    let held = core
        .mappings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains_key(id);
    match gateway().await {
        Ok(gateway) => {
            router_ip = gateway.get_external_ip().await.ok();
            findings.push(finding(Level::Ok, "Found a router that supports UPnP."));
            if held {
                findings.push(finding(
                    Level::Ok,
                    format!("Port {port} is open on the router."),
                ));
            } else if server.upnp.enabled {
                findings.push(finding(
                    Level::Info,
                    "Automatic port opening is on. The port opens when the server starts.",
                ));
            } else {
                findings.push(finding(
                    Level::Info,
                    "Turn on automatic port opening in Options, or forward the port on your router yourself.",
                ));
            }
        }
        Err(e) => findings.push(finding(Level::Info, e)),
    }

    if let Some(ip) = router_ip {
        if is_unroutable(ip) {
            findings.push(finding(
                Level::Bad,
                format!("Your router's own address is {ip}, which is not reachable from the internet. Your provider probably shares one address between customers (CGNAT), so players outside your network cannot connect. Ask your provider for a public address, or use a tunnel or hosting service."),
            ));
        } else {
            findings.push(finding(
                Level::Info,
                format!("Your router reports the public address {ip}."),
            ));
        }
    }

    let mut address_checked = None;
    let mut reachable = None;
    if internet {
        let host = Some(server.public_address.trim())
            .filter(|a| !a.is_empty())
            .map(str::to_string)
            .or_else(|| {
                router_ip
                    .filter(|ip| !is_unroutable(*ip))
                    .map(|ip| ip.to_string())
            });
        match host {
            None => findings.push(finding(
                Level::Warn,
                "There is no public address to test. Enter yours in Options, or turn UPnP on so the router can tell Adit.",
            )),
            Some(host) if !running => findings.push(finding(
                Level::Info,
                format!("Start the server to test {host}:{port} from the internet."),
            )),
            Some(host) if valid_host(&host).is_err() => findings.push(finding(
                Level::Warn,
                "The public address in Options has characters an address cannot have.",
            )),
            Some(host) => {
                let target = if host.contains(':') && !host.starts_with('[') {
                    format!("[{host}]:{port}")
                } else {
                    format!("{host}:{port}")
                };
                let url = format!("https://api.mcsrvstat.us/3/{target}");
                address_checked = Some(target.clone());
                match crate::download::json::<Pinged>(core.http.get(url)).await {
                    Ok(p) => {
                        reachable = Some(p.online);
                        findings.push(if p.online {
                            finding(Level::Ok, format!("{target} answered from the internet. Players can join."))
                        } else {
                            finding(Level::Bad, format!("{target} did not answer from the internet. Check that the port is forwarded to {} and that the Windows firewall allows Java.", lan.map_or("this PC".into(), |l| l.to_string())))
                        });
                    }
                    Err(e) => findings.push(finding(Level::Warn, format!("The internet check could not run: {e}"))),
                }
            }
        }
    }

    Ok(Report {
        port,
        lan_ip: lan.map(|i| i.to_string()),
        router_ip: router_ip.map(|i| i.to_string()),
        address_checked,
        reachable,
        findings,
    })
}

/// Sanity check for a user supplied address before it is sent to a third party.
pub fn valid_host(host: &str) -> R<()> {
    let ok = !host.is_empty()
        && host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'));
    if ok {
        Ok(())
    } else {
        Err("That address has characters an address cannot have".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_and_private_addresses_are_not_public() {
        for ip in [
            "10.0.0.1",
            "192.168.1.5",
            "172.16.4.4",
            "100.64.0.1",
            "100.127.255.1",
            "127.0.0.1",
            "169.254.1.1",
        ] {
            assert!(is_unroutable(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "8.8.8.8",
            "100.63.0.1",
            "100.128.0.1",
            "172.32.0.1",
            "203.0.113.9",
        ] {
            assert!(!is_unroutable(ip.parse().unwrap()), "{ip}");
        }
        assert!(is_unroutable("fd00::1".parse().unwrap()));
        assert!(!is_unroutable("2001:db8::1".parse().unwrap()));
    }

    #[test]
    fn hosts_for_the_internet_check_are_restricted() {
        assert!(valid_host("play.example.com").is_ok());
        assert!(valid_host("203.0.113.9").is_ok());
        assert!(valid_host("").is_err());
        assert!(valid_host("a/b").is_err());
        assert!(valid_host("a b").is_err());
        assert!(valid_host("host?x=1").is_err());
    }
}

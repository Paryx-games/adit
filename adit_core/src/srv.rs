//! Checking the SRV record behind a custom domain.
//!
//! Minecraft looks up `_minecraft._tcp.<domain>` and connects to whatever host and port it names, which is
//! how a domain you own can lead to a tunnel's own address. The lookup goes through Cloudflare's public
//! DNS over HTTPS service, and only when someone asks for it or when the service starts with a domain set up,
//! because it sends the domain to Cloudflare.

use crate::core::Core;
use crate::util::{Ctx, R};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub priority: u16,
    pub weight: u16,
    pub port: u16,
    pub target: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub name: String,
    pub records: Vec<Record>,
    /// Whether one of the records leads to the wanted host and port.
    pub matches: bool,
}

/// Who answers DNS for a domain, which decides what its owner has to do in their panel.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    /// `cloudflare`, `vercel` or `other`.
    pub kind: String,
    /// The part of the domain the DNS panel manages, such as `example.com`.
    pub zone: String,
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default, rename = "Answer")]
    answer: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    #[serde(rename = "type")]
    kind: u16,
    data: String,
}

/// Domain names only: labels of letters, digits and hyphens, at least two of them.
pub fn valid_domain(domain: &str) -> R<()> {
    let labels: Vec<&str> = domain.split('.').collect();
    let ok = domain.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        });
    if ok {
        Ok(())
    } else {
        Err("Enter a domain such as mc.example.com".into())
    }
}

fn parse(answer: Answer) -> Vec<Record> {
    answer
        .answer
        .into_iter()
        .filter(|e| e.kind == 33)
        .filter_map(|e| {
            let mut parts = e.data.split_whitespace();
            Some(Record {
                priority: parts.next()?.parse().ok()?,
                weight: parts.next()?.parse().ok()?,
                port: parts.next()?.parse().ok()?,
                target: parts.next()?.trim_end_matches('.').to_ascii_lowercase(),
            })
        })
        .collect()
}

pub async fn check(core: &Core, domain: &str, host: &str, port: u16) -> R<Check> {
    let domain = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    valid_domain(&domain)?;
    let name = format!("_minecraft._tcp.{domain}");
    let res = core
        .http
        .get("https://cloudflare-dns.com/dns-query")
        .query(&[("name", name.as_str()), ("type", "SRV")])
        .header("accept", "application/dns-json")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .ctx("Could not look the record up")?;
    let records = parse(
        res.json()
            .await
            .ctx("Unexpected answer from the DNS service")?,
    );
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let matches = records.iter().any(|r| r.target == host && r.port == port);
    Ok(Check {
        name,
        records,
        matches,
    })
}

/// Looks up the record of every server that has a domain set up and notes whether it leads to the server's
/// tunnel, so the setup guide can say what is there without being asked. A lookup that fails, for example
/// while offline, leaves the server as it was.
pub async fn verify_all(core: &Core) {
    for server in core.servers() {
        let plan = server.public;
        if plan.domain.is_empty()
            || plan.target_host.is_empty()
            || plan.target_port == 0
            || plan.stale
        {
            continue;
        }
        let Ok(found) = check(core, &plan.domain, &plan.target_host, plan.target_port).await else {
            continue;
        };
        let _ = core.edit_server(&server.id, |s| {
            let same = s.public.domain == plan.domain
                && s.public.target_host == plan.target_host
                && s.public.target_port == plan.target_port;
            if same {
                s.public.detected = found.matches;
            }
        });
    }
}

fn provider_of(nameservers: &[String]) -> &'static str {
    let any = |needle: &str| nameservers.iter().any(|n| n.contains(needle));
    if any(".ns.cloudflare.com") {
        "cloudflare"
    } else if any("vercel-dns.com") {
        "vercel"
    } else {
        "other"
    }
}

/// Finds the zone a domain lives in by asking for name servers from the full name upwards.
pub async fn provider(core: &Core, domain: &str) -> R<Provider> {
    let domain = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    valid_domain(&domain)?;
    let labels: Vec<&str> = domain.split('.').collect();
    for start in 0..labels.len().saturating_sub(1) {
        let zone = labels[start..].join(".");
        let res = core
            .http
            .get("https://cloudflare-dns.com/dns-query")
            .query(&[("name", zone.as_str()), ("type", "NS")])
            .header("accept", "application/dns-json")
            .timeout(std::time::Duration::from_secs(15))
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .ctx("Could not look the domain up")?;
        let answer: Answer = res
            .json()
            .await
            .ctx("Unexpected answer from the DNS service")?;
        let names: Vec<String> = answer
            .answer
            .into_iter()
            .filter(|e| e.kind == 2)
            .map(|e| e.data.trim_end_matches('.').to_ascii_lowercase())
            .collect();
        if !names.is_empty() {
            return Ok(Provider {
                kind: provider_of(&names).into(),
                zone,
            });
        }
    }
    Ok(Provider {
        kind: "other".into(),
        zone: String::new(),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn name_servers_tell_providers_apart() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            super::provider_of(&v(&["bob.ns.cloudflare.com"])),
            "cloudflare"
        );
        assert_eq!(super::provider_of(&v(&["ns1.vercel-dns.com"])), "vercel");
        assert_eq!(super::provider_of(&v(&["ns1.godaddy.com"])), "other");
    }

    use super::*;

    #[test]
    fn reads_srv_answers_and_ignores_other_types() {
        let answer: Answer = serde_json::from_str(
            r#"{"Status":0,"Answer":[
                {"name":"_minecraft._tcp.mc.example.com","type":5,"TTL":60,"data":"x.example.com."},
                {"name":"_minecraft._tcp.mc.example.com","type":33,"TTL":300,"data":"0 5 12345 Quick-Fox.joinmc.link."}]}"#,
        )
        .unwrap();
        assert_eq!(
            parse(answer),
            vec![Record {
                priority: 0,
                weight: 5,
                port: 12345,
                target: "quick-fox.joinmc.link".into()
            }]
        );
        let none: Answer = serde_json::from_str(r#"{"Status":3}"#).unwrap();
        assert!(parse(none).is_empty());
    }

    #[test]
    fn only_real_domains_are_accepted() {
        assert!(valid_domain("mc.example.com").is_ok());
        for bad in ["localhost", "a b.com", "-x.com", "x..com", "a.com/x", ""] {
            assert!(valid_domain(bad).is_err(), "{bad}");
        }
    }
}

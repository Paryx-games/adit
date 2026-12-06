//! Checking the SRV record behind a custom domain.
//!
//! Minecraft looks up `_minecraft._tcp.<domain>` and connects to whatever host and port it names, which is
//! how a domain you own can lead to a tunnel's own address. The lookup goes through Cloudflare's public
//! DNS over HTTPS service, and only when someone asks for it, because it sends the domain to Cloudflare.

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

#[cfg(test)]
mod tests {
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

//! One-way import of simple `Host` blocks from an OpenSSH client config.
//! Never modifies the user's file.

use std::path::Path;

use serde::Serialize;
use ts_rs::TS;

use crate::error::Result;
use crate::hosts::{AuthKind, HostInput, HostStore};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigHost {
    pub alias: String,
    pub hostname: Option<String>,
    pub user: Option<String>,
    pub port: Option<u16>,
    pub identity_file: Option<String>,
    pub proxy_jump: Option<String>,
}

#[derive(Debug, Default)]
pub struct Parsed {
    pub hosts: Vec<ConfigHost>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export, export_to = "../../../ui/src/lib/api/generated/")]
pub struct Skipped {
    pub label: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export, export_to = "../../../ui/src/lib/api/generated/")]
pub struct ImportReport {
    pub created: Vec<String>,
    pub skipped: Vec<Skipped>,
    pub warnings: Vec<String>,
}

/// Split a config line into (keyword, value). Accepts `Key value` and `Key=value`.
fn split_kv(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    let idx = line.find(|c: char| c.is_whitespace() || c == '=')?;
    let key = line[..idx].to_lowercase();
    let rest = line[idx..].trim_start_matches(|c: char| c.is_whitespace() || c == '=');
    let rest = rest.trim();
    // strip one pair of surrounding quotes
    let val = rest
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .unwrap_or(rest);
    Some((key, val.to_string()))
}

fn is_pattern(s: &str) -> bool {
    s.contains(['*', '?', '!'])
}

enum Block {
    None,
    Skip,
    Hosts(Vec<usize>),
}

pub fn parse(text: &str) -> Parsed {
    let mut out = Parsed::default();
    let mut block = Block::None;
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, val)) = split_kv(line) else {
            continue;
        };
        match key.as_str() {
            "host" => {
                let mut idxs = vec![];
                let mut wildcard = false;
                for alias in val.split_whitespace() {
                    if is_pattern(alias) {
                        wildcard = true;
                        continue;
                    }
                    out.hosts.push(ConfigHost {
                        alias: alias.to_string(),
                        hostname: None,
                        user: None,
                        port: None,
                        identity_file: None,
                        proxy_jump: None,
                    });
                    idxs.push(out.hosts.len() - 1);
                }
                if wildcard {
                    out.warnings.push(format!(
                        "line {}: skipped wildcard/negated pattern in \"Host {val}\"",
                        n + 1
                    ));
                }
                block = if idxs.is_empty() {
                    Block::Skip
                } else {
                    Block::Hosts(idxs)
                };
            }
            "match" => {
                out.warnings.push(format!(
                    "line {}: skipped \"Match {val}\" block (not supported)",
                    n + 1
                ));
                block = Block::Skip;
            }
            "include" => out
                .warnings
                .push(format!("line {}: \"Include {val}\" is not followed", n + 1)),
            k @ ("hostname" | "user" | "port" | "identityfile" | "proxyjump") => {
                let Block::Hosts(idxs) = &block else { continue };
                for &i in idxs {
                    let h = &mut out.hosts[i];
                    match k {
                        "hostname" => h.hostname.get_or_insert(val.clone()),
                        "user" => h.user.get_or_insert(val.clone()),
                        "identityfile" => h.identity_file.get_or_insert(val.clone()),
                        "proxyjump" => h.proxy_jump.get_or_insert(val.clone()),
                        _ => {
                            if h.port.is_none() {
                                match val.parse::<u16>() {
                                    Ok(p) if p > 0 => h.port = Some(p),
                                    _ => out.warnings.push(format!(
                                        "line {}: invalid Port \"{val}\" for {}",
                                        n + 1,
                                        h.alias
                                    )),
                                }
                            }
                            continue;
                        }
                    };
                }
            }
            _ => {}
        }
    }
    out
}

fn default_user() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .unwrap_or_else(|_| "root".into())
}

pub fn import_text(store: &HostStore, text: &str) -> Result<ImportReport> {
    let parsed = parse(text);
    let mut report = ImportReport {
        warnings: parsed.warnings,
        ..Default::default()
    };
    let user_default = default_user();
    for h in parsed.hosts {
        let hostname = h.hostname.clone().unwrap_or_else(|| h.alias.clone());
        let username = h.user.clone().unwrap_or_else(|| user_default.clone());
        if store.find_duplicate(&h.alias, &hostname, &username)? {
            report.skipped.push(Skipped {
                label: h.alias,
                reason: "already imported".into(),
            });
            continue;
        }
        let input = HostInput {
            label: h.alias.clone(),
            hostname,
            port: h.port.unwrap_or(22),
            username,
            // No IdentityFile => rely on the agent (OpenSSH would try agent/default keys).
            auth_method: if h.identity_file.is_some() {
                AuthKind::Key
            } else {
                AuthKind::Agent
            },
            identity_file: h.identity_file,
            group_id: None,
            proxy_jump: h.proxy_jump,
            notes: Some("Imported from ~/.ssh/config".into()),
            color: None,
            os: None,
            tags: vec![],
        };
        match store.create(&input) {
            Ok(_) => report.created.push(h.alias),
            Err(e) => report.skipped.push(Skipped {
                label: h.alias,
                reason: e.to_string(),
            }),
        }
    }
    Ok(report)
}

pub fn default_path() -> Option<std::path::PathBuf> {
    dirs::home_dir().map(|h| h.join(".ssh").join("config"))
}

pub fn import_file(store: &HostStore, path: Option<&Path>) -> Result<ImportReport> {
    let path = path
        .map(Path::to_path_buf)
        .or_else(default_path)
        .ok_or_else(|| crate::error::CoreError::Invalid("no home directory".into()))?;
    let text = std::fs::read_to_string(&path).map_err(|e| {
        crate::error::CoreError::Invalid(format!("cannot read {}: {e}", path.display()))
    })?;
    import_text(store, &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
# comment
Host web1 web2
    HostName 10.0.0.5
    User deploy
    Port 2200
    IdentityFile ~/.ssh/id_work
    ProxyJump bastion

Host bastion
  HostName=bastion.example.com
  user = ops

Host *.internal 10.*
  User nobody

Host *
  ServerAliveInterval 30

Match host foo exec "true"
  User matched

Host plain

Host quoted
  HostName "q.example.com"
  Port notanumber
Include ~/.ssh/conf.d/*
"#;

    #[test]
    fn parses_blocks_and_skips_wildcards_and_match() {
        let p = parse(SAMPLE);
        let names: Vec<_> = p.hosts.iter().map(|h| h.alias.as_str()).collect();
        assert_eq!(names, ["web1", "web2", "bastion", "plain", "quoted"]);
        let w = &p.hosts[0];
        assert_eq!(w.hostname.as_deref(), Some("10.0.0.5"));
        assert_eq!(w.user.as_deref(), Some("deploy"));
        assert_eq!(w.port, Some(2200));
        assert_eq!(w.proxy_jump.as_deref(), Some("bastion"));
        assert_eq!(p.hosts[1].identity_file.as_deref(), Some("~/.ssh/id_work"));
        assert_eq!(p.hosts[2].hostname.as_deref(), Some("bastion.example.com"));
        assert_eq!(p.hosts[2].user.as_deref(), Some("ops"));
        assert_eq!(p.hosts[4].hostname.as_deref(), Some("q.example.com"));
        assert_eq!(p.hosts[4].port, None);
        // settings under skipped blocks must not leak into previous hosts
        assert_ne!(p.hosts[3].user.as_deref(), Some("matched"));
        assert!(p.warnings.iter().any(|w| w.contains("wildcard")));
        assert!(p.warnings.iter().any(|w| w.contains("Match")));
        assert!(p.warnings.iter().any(|w| w.contains("Include")));
        assert!(p.warnings.iter().any(|w| w.contains("Port")));
    }

    #[test]
    fn import_creates_and_reimport_does_not_duplicate() {
        let s = HostStore::open_in_memory().unwrap();
        let r1 = import_text(&s, SAMPLE).unwrap();
        assert_eq!(r1.created.len(), 5, "{r1:?}");
        assert_eq!(s.list(None).unwrap().len(), 5);
        let r2 = import_text(&s, SAMPLE).unwrap();
        assert!(r2.created.is_empty());
        assert_eq!(r2.skipped.len(), 5);
        assert_eq!(s.list(None).unwrap().len(), 5);
        let web = s.list(Some("web1")).unwrap().remove(0);
        assert_eq!(web.auth_method, AuthKind::Key);
        assert_eq!(web.port, 2200);
        assert_eq!(web.proxy_jump.as_deref(), Some("bastion"));
        let plain = s.list(Some("plain")).unwrap().remove(0);
        assert_eq!(plain.auth_method, AuthKind::Agent);
        assert_eq!(plain.hostname, "plain");
    }
}

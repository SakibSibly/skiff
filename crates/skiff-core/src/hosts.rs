//! Host, group and tag storage (SQLite). Secrets are never stored here.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension, Row};
use rusqlite_migration::{Migrations, M};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

use crate::error::{CoreError, Result};

const MIGRATIONS: &[M<'static>] = &[
    M::up(include_str!("../migrations/001_init.sql")),
    M::up(include_str!("../migrations/002_host_os.sql")),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../ui/src/lib/api/generated/")]
pub enum AuthKind {
    Password,
    Key,
    Agent,
}

impl AuthKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Key => "key",
            Self::Agent => "agent",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "key" => Self::Key,
            "agent" => Self::Agent,
            _ => Self::Password,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../ui/src/lib/api/generated/")]
pub struct Host {
    pub id: String,
    pub label: String,
    pub hostname: String,
    pub port: u16,
    pub username: String,
    pub auth_method: AuthKind,
    pub identity_file: Option<String>,
    pub group_id: Option<String>,
    pub proxy_jump: Option<String>,
    pub notes: Option<String>,
    pub color: Option<String>,
    /// Operating system id (e.g. `ubuntu`), set by the user or detected after connecting.
    pub os: Option<String>,
    pub tags: Vec<String>,
    #[ts(type = "number | null")]
    pub last_connected_at: Option<i64>,
    #[ts(type = "number")]
    pub created_at: i64,
    #[ts(type = "number")]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../ui/src/lib/api/generated/")]
pub struct HostInput {
    pub label: String,
    pub hostname: String,
    pub port: u16,
    pub username: String,
    pub auth_method: AuthKind,
    #[serde(default)]
    pub identity_file: Option<String>,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default)]
    pub proxy_jump: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub os: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../ui/src/lib/api/generated/")]
pub struct Group {
    pub id: String,
    pub name: String,
    pub parent_id: Option<String>,
    #[ts(type = "number")]
    pub sort_order: i64,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn db(e: impl std::fmt::Display) -> CoreError {
    CoreError::Database(e.to_string())
}

fn clean(s: &Option<String>) -> Option<String> {
    s.as_ref()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Validate and normalise user input (also used by the ssh_config importer).
pub fn validate(input: &HostInput) -> Result<HostInput> {
    let bad = |m: &str| Err(CoreError::Invalid(m.to_string()));
    let label = input.label.trim();
    let hostname = input.hostname.trim();
    let username = input.username.trim();
    if label.is_empty() {
        return bad("label is required");
    }
    if hostname.is_empty() {
        return bad("hostname is required");
    }
    if hostname
        .chars()
        .any(|c| c.is_whitespace() || c == '/' || c == '@')
    {
        return bad("hostname contains invalid characters");
    }
    if input.port == 0 {
        return bad("port must be between 1 and 65535");
    }
    if username.is_empty() {
        return bad("username is required");
    }
    let identity_file = clean(&input.identity_file);
    if input.auth_method == AuthKind::Key && identity_file.is_none() {
        return bad("an identity file is required for key authentication");
    }
    let mut tags: Vec<String> = input
        .tags
        .iter()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    tags.sort();
    tags.dedup();
    Ok(HostInput {
        label: label.into(),
        hostname: hostname.into(),
        port: input.port,
        username: username.into(),
        auth_method: input.auth_method,
        identity_file,
        group_id: clean(&input.group_id),
        proxy_jump: clean(&input.proxy_jump),
        notes: clean(&input.notes),
        color: clean(&input.color),
        os: clean(&input.os)
            .map(|o| o.to_lowercase())
            .filter(|o| o.len() <= 32 && o.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')),
        tags,
    })
}

pub struct HostStore {
    conn: Mutex<Connection>,
}

const HOST_COLS: &str = "id,label,hostname,port,username,auth_method,identity_file,group_id,\
proxy_jump,notes,color,last_connected_at,created_at,updated_at,os";

fn row_to_host(r: &Row<'_>) -> rusqlite::Result<Host> {
    Ok(Host {
        id: r.get(0)?,
        label: r.get(1)?,
        hostname: r.get(2)?,
        port: r.get::<_, i64>(3)? as u16,
        username: r.get(4)?,
        auth_method: AuthKind::parse(&r.get::<_, String>(5)?),
        identity_file: r.get(6)?,
        group_id: r.get(7)?,
        proxy_jump: r.get(8)?,
        notes: r.get(9)?,
        color: r.get(10)?,
        tags: vec![],
        last_connected_at: r.get(11)?,
        created_at: r.get(12)?,
        updated_at: r.get(13)?,
        os: r.get(14)?,
    })
}

impl HostStore {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Self::from_conn(Connection::open(path).map_err(db)?)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::from_conn(Connection::open_in_memory().map_err(db)?)
    }

    fn from_conn(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON").map_err(db)?;
        Migrations::from_slice(MIGRATIONS)
            .to_latest(&mut conn)
            .map_err(db)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn tags_for(conn: &Connection) -> Result<HashMap<String, Vec<String>>> {
        let mut st = conn
            .prepare("SELECT host_id, tag FROM tags ORDER BY tag")
            .map_err(db)?;
        let mut map: HashMap<String, Vec<String>> = HashMap::new();
        let rows = st
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(db)?;
        for r in rows {
            let (h, t) = r.map_err(db)?;
            map.entry(h).or_default().push(t);
        }
        Ok(map)
    }

    /// List hosts, optionally filtered by a case-insensitive substring over
    /// label, hostname, username and tags. Ordered by label.
    pub fn list(&self, query: Option<&str>) -> Result<Vec<Host>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn
            .prepare(&format!(
                "SELECT {HOST_COLS} FROM hosts ORDER BY label COLLATE NOCASE"
            ))
            .map_err(db)?;
        let mut hosts: Vec<Host> = st
            .query_map([], row_to_host)
            .map_err(db)?
            .collect::<std::result::Result<_, _>>()
            .map_err(db)?;
        let mut tags = Self::tags_for(&conn)?;
        for h in &mut hosts {
            h.tags = tags.remove(&h.id).unwrap_or_default();
        }
        if let Some(q) = query
            .map(|q| q.trim().to_lowercase())
            .filter(|q| !q.is_empty())
        {
            hosts.retain(|h| {
                h.label.to_lowercase().contains(&q)
                    || h.hostname.to_lowercase().contains(&q)
                    || h.username.to_lowercase().contains(&q)
                    || h.tags.iter().any(|t| t.contains(&q))
            });
        }
        Ok(hosts)
    }

    pub fn get(&self, id: &str) -> Result<Host> {
        let conn = self.conn.lock().unwrap();
        Self::get_locked(&conn, id)
    }

    fn get_locked(conn: &Connection, id: &str) -> Result<Host> {
        let mut h = conn
            .query_row(
                &format!("SELECT {HOST_COLS} FROM hosts WHERE id=?1"),
                [id],
                row_to_host,
            )
            .optional()
            .map_err(db)?
            .ok_or_else(|| CoreError::NotFound(format!("host {id}")))?;
        let mut st = conn
            .prepare("SELECT tag FROM tags WHERE host_id=?1 ORDER BY tag")
            .map_err(db)?;
        h.tags = st
            .query_map([id], |r| r.get(0))
            .map_err(db)?
            .collect::<std::result::Result<_, _>>()
            .map_err(db)?;
        Ok(h)
    }

    fn check_group(conn: &Connection, gid: &Option<String>) -> Result<()> {
        if let Some(g) = gid {
            let n: i64 = conn
                .query_row("SELECT COUNT(*) FROM groups WHERE id=?1", [g], |r| r.get(0))
                .map_err(db)?;
            if n == 0 {
                return Err(CoreError::Invalid("unknown group".into()));
            }
        }
        Ok(())
    }

    pub fn create(&self, input: &HostInput) -> Result<Host> {
        let i = validate(input)?;
        let mut conn = self.conn.lock().unwrap();
        Self::check_group(&conn, &i.group_id)?;
        let id = Uuid::new_v4().to_string();
        let t = now();
        let tx = conn.transaction().map_err(db)?;
        tx.execute(
            "INSERT INTO hosts (id,label,hostname,port,username,auth_method,identity_file,group_id,\
             proxy_jump,notes,color,os,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?13,?12,?12)",
            params![
                id, i.label, i.hostname, i.port, i.username, i.auth_method.as_str(),
                i.identity_file, i.group_id, i.proxy_jump, i.notes, i.color, t, i.os
            ],
        )
        .map_err(db)?;
        for tag in &i.tags {
            tx.execute(
                "INSERT INTO tags (host_id, tag) VALUES (?1, ?2)",
                params![id, tag],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)?;
        Self::get_locked(&conn, &id)
    }

    pub fn update(&self, id: &str, input: &HostInput) -> Result<Host> {
        let i = validate(input)?;
        let mut conn = self.conn.lock().unwrap();
        Self::check_group(&conn, &i.group_id)?;
        let tx = conn.transaction().map_err(db)?;
        let n = tx
            .execute(
                "UPDATE hosts SET label=?2,hostname=?3,port=?4,username=?5,auth_method=?6,\
                 identity_file=?7,group_id=?8,proxy_jump=?9,notes=?10,color=?11,os=?13,updated_at=?12 WHERE id=?1",
                params![
                    id, i.label, i.hostname, i.port, i.username, i.auth_method.as_str(),
                    i.identity_file, i.group_id, i.proxy_jump, i.notes, i.color, now(), i.os
                ],
            )
            .map_err(db)?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("host {id}")));
        }
        tx.execute("DELETE FROM tags WHERE host_id=?1", [id])
            .map_err(db)?;
        for tag in &i.tags {
            tx.execute(
                "INSERT INTO tags (host_id, tag) VALUES (?1, ?2)",
                params![id, tag],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)?;
        Self::get_locked(&conn, id)
    }

    /// Deletes the row only; the caller must also delete keyring entries
    /// (see [`crate::secrets::delete_host_secrets`]).
    pub fn delete(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let n = conn
            .execute("DELETE FROM hosts WHERE id=?1", [id])
            .map_err(db)?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("host {id}")));
        }
        Ok(())
    }

    /// Copy of a host (without keyring secrets) labelled "<label> (copy)".
    /// Move hosts into a group (or out of all groups with `None`) in one transaction.
    /// Unknown host ids are ignored; an unknown group is rejected.
    pub fn set_group(&self, ids: &[String], group_id: Option<&str>) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let gid = group_id.map(String::from);
        Self::check_group(&conn, &gid)?;
        let tx = conn.transaction().map_err(db)?;
        for id in ids {
            tx.execute(
                "UPDATE hosts SET group_id=?2, updated_at=?3 WHERE id=?1",
                params![id, gid, now()],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)
    }

    pub fn duplicate(&self, id: &str) -> Result<Host> {
        let h = self.get(id)?;
        self.create(&HostInput {
            label: format!("{} (copy)", h.label),
            hostname: h.hostname,
            port: h.port,
            username: h.username,
            auth_method: h.auth_method,
            identity_file: h.identity_file,
            group_id: h.group_id,
            proxy_jump: h.proxy_jump,
            notes: h.notes,
            color: h.color,
            os: h.os,
            tags: h.tags,
        })
    }

    /// Set (or clear, with `None`) the detected operating system of a host. Unknown ids are ignored.
    pub fn set_os(&self, id: &str, os: Option<&str>) -> Result<()> {
        self.conn
            .lock()
            .unwrap()
            .execute("UPDATE hosts SET os=?2 WHERE id=?1", params![id, os])
            .map_err(db)?;
        Ok(())
    }

    /// Record a successful connection. Silently ignores unknown ids (quick connect).
    pub fn touch_connected(&self, id: &str) -> Result<()> {
        self.conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE hosts SET last_connected_at=?2 WHERE id=?1",
                params![id, now()],
            )
            .map_err(db)?;
        Ok(())
    }

    /// Find an existing host matching label + hostname + username (import de-duplication).
    pub fn find_duplicate(&self, label: &str, hostname: &str, username: &str) -> Result<bool> {
        let n: i64 = self
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM hosts WHERE label=?1 AND hostname=?2 AND username=?3",
                params![label, hostname, username],
                |r| r.get(0),
            )
            .map_err(db)?;
        Ok(n > 0)
    }

    // ---- groups ----

    pub fn groups(&self) -> Result<Vec<Group>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn
            .prepare("SELECT id,name,parent_id,sort_order FROM groups ORDER BY sort_order, name COLLATE NOCASE")
            .map_err(db)?;
        let v = st
            .query_map([], |r| {
                Ok(Group {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    parent_id: r.get(2)?,
                    sort_order: r.get(3)?,
                })
            })
            .map_err(db)?
            .collect::<std::result::Result<_, _>>()
            .map_err(db)?;
        Ok(v)
    }

    pub fn group_create(&self, name: &str, parent_id: Option<&str>) -> Result<Group> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CoreError::Invalid("group name is required".into()));
        }
        let conn = self.conn.lock().unwrap();
        let id = Uuid::new_v4().to_string();
        let order: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(sort_order)+1,0) FROM groups",
                [],
                |r| r.get(0),
            )
            .map_err(db)?;
        conn.execute(
            "INSERT INTO groups (id,name,parent_id,sort_order) VALUES (?1,?2,?3,?4)",
            params![id, name, parent_id, order],
        )
        .map_err(|_| CoreError::Invalid("unknown parent group".into()))?;
        Ok(Group {
            id,
            name: name.into(),
            parent_id: parent_id.map(Into::into),
            sort_order: order,
        })
    }

    pub fn group_rename(&self, id: &str, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CoreError::Invalid("group name is required".into()));
        }
        let n = self
            .conn
            .lock()
            .unwrap()
            .execute("UPDATE groups SET name=?2 WHERE id=?1", params![id, name])
            .map_err(db)?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("group {id}")));
        }
        Ok(())
    }

    /// Deleting a group keeps its hosts (they become ungrouped) and re-parents child groups to root.
    pub fn group_delete(&self, id: &str) -> Result<()> {
        let n = self
            .conn
            .lock()
            .unwrap()
            .execute("DELETE FROM groups WHERE id=?1", [id])
            .map_err(db)?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("group {id}")));
        }
        Ok(())
    }

    /// Re-parent a group (rejects cycles) and set its sort order.
    pub fn group_move(&self, id: &str, parent_id: Option<&str>, sort_order: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let mut cur = parent_id.map(String::from);
        while let Some(p) = cur {
            if p == id {
                return Err(CoreError::Invalid("cannot move a group into itself".into()));
            }
            cur = conn
                .query_row("SELECT parent_id FROM groups WHERE id=?1", [&p], |r| {
                    r.get(0)
                })
                .optional()
                .map_err(db)?
                .flatten();
        }
        let n = conn
            .execute(
                "UPDATE groups SET parent_id=?2, sort_order=?3 WHERE id=?1",
                params![id, parent_id, sort_order],
            )
            .map_err(db)?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("group {id}")));
        }
        Ok(())
    }

    // ---- settings (JSON values) ----

    pub fn setting_get(&self, key: &str) -> Result<Option<serde_json::Value>> {
        let v: Option<String> = self
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()
            .map_err(db)?;
        Ok(v.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub fn setting_set(&self, key: &str, value: &serde_json::Value) -> Result<()> {
        self.conn
            .lock()
            .unwrap()
            .execute(
                "INSERT INTO settings (key,value) VALUES (?1,?2) \
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![key, value.to_string()],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn settings_all(&self) -> Result<HashMap<String, serde_json::Value>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare("SELECT key,value FROM settings").map_err(db)?;
        let rows = st
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(db)?;
        let mut out = HashMap::new();
        for r in rows {
            let (k, v) = r.map_err(db)?;
            if let Ok(j) = serde_json::from_str(&v) {
                out.insert(k, j);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(label: &str) -> HostInput {
        HostInput {
            label: label.into(),
            hostname: "example.com".into(),
            port: 22,
            username: "root".into(),
            auth_method: AuthKind::Password,
            identity_file: None,
            group_id: None,
            proxy_jump: None,
            notes: None,
            color: None,
            os: None,
            tags: vec!["Prod".into(), "web".into(), "prod".into()],
        }
    }

    #[test]
    fn crud_roundtrip_and_tag_normalisation() {
        let s = HostStore::open_in_memory().unwrap();
        let h = s.create(&input("Web 1")).unwrap();
        assert_eq!(h.tags, vec!["prod", "web"]);
        assert!(h.last_connected_at.is_none());
        let mut u = input("Web 1b");
        u.port = 2222;
        u.tags = vec!["db".into()];
        let h2 = s.update(&h.id, &u).unwrap();
        assert_eq!(
            (h2.label.as_str(), h2.port, h2.tags.clone()),
            ("Web 1b", 2222, vec!["db".to_string()])
        );
        assert_eq!(s.list(None).unwrap().len(), 1);
        s.delete(&h.id).unwrap();
        assert!(s.list(None).unwrap().is_empty());
        assert!(matches!(s.get(&h.id), Err(CoreError::NotFound(_))));
        assert!(matches!(s.delete(&h.id), Err(CoreError::NotFound(_))));
    }

    #[test]
    fn deleting_host_cascades_tags() {
        let s = HostStore::open_in_memory().unwrap();
        let h = s.create(&input("a")).unwrap();
        s.delete(&h.id).unwrap();
        let n: i64 = s
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM tags", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn validation() {
        let s = HostStore::open_in_memory().unwrap();
        for (mutate, why) in [
            (
                Box::new(|i: &mut HostInput| i.port = 0) as Box<dyn Fn(&mut HostInput)>,
                "port",
            ),
            (Box::new(|i| i.hostname = "  ".into()), "hostname empty"),
            (Box::new(|i| i.hostname = "a b".into()), "hostname space"),
            (Box::new(|i| i.username = "".into()), "username"),
            (Box::new(|i| i.label = "".into()), "label"),
            (
                Box::new(|i| i.auth_method = AuthKind::Key),
                "key without file",
            ),
            (
                Box::new(|i| i.group_id = Some("nope".into())),
                "unknown group",
            ),
        ] {
            let mut i = input("x");
            mutate(&mut i);
            assert!(matches!(s.create(&i), Err(CoreError::Invalid(_))), "{why}");
        }
    }

    #[test]
    fn search_matches_label_host_user_and_tags() {
        let s = HostStore::open_in_memory().unwrap();
        s.create(&input("Alpha")).unwrap();
        let mut b = input("Beta");
        b.hostname = "db.internal".into();
        b.username = "admin".into();
        b.tags = vec!["database".into()];
        s.create(&b).unwrap();
        let q = |q: &str| s.list(Some(q)).unwrap().len();
        assert_eq!(q("alp"), 1);
        assert_eq!(q("INTERNAL"), 1);
        assert_eq!(q("admin"), 1);
        assert_eq!(q("datab"), 1);
        assert_eq!(q("example"), 1);
        assert_eq!(q("zzz"), 0);
        assert_eq!(q(""), 2);
    }

    #[test]
    fn groups_duplicate_touch_and_cycles() {
        let s = HostStore::open_in_memory().unwrap();
        let g1 = s.group_create("Prod", None).unwrap();
        let g2 = s.group_create("EU", Some(&g1.id)).unwrap();
        assert!(
            s.group_move(&g1.id, Some(&g2.id), 0).is_err(),
            "cycle must be rejected"
        );
        assert!(s.group_move(&g1.id, Some(&g1.id), 0).is_err());
        let mut i = input("h");
        i.group_id = Some(g2.id.clone());
        let h = s.create(&i).unwrap();
        let d = s.duplicate(&h.id).unwrap();
        assert_eq!(d.label, "h (copy)");
        assert_ne!(d.id, h.id);
        assert_eq!(d.group_id.as_deref(), Some(g2.id.as_str()));
        s.touch_connected(&h.id).unwrap();
        assert!(s.get(&h.id).unwrap().last_connected_at.is_some());
        s.touch_connected("unknown-quick-connect").unwrap();
        // deleting a group ungroups its hosts and re-roots children
        s.group_delete(&g2.id).unwrap();
        assert_eq!(s.get(&h.id).unwrap().group_id, None);
        s.group_rename(&g1.id, "Production").unwrap();
        assert_eq!(s.groups().unwrap()[0].name, "Production");
    }

    #[test]
    fn set_group_moves_many_hosts() {
        let s = HostStore::open_in_memory().unwrap();
        let g = s.group_create("Prod", None).unwrap();
        let a = s.create(&input("a")).unwrap();
        let b = s.create(&input("b")).unwrap();
        s.set_group(&[a.id.clone(), b.id.clone(), "gone".into()], Some(&g.id))
            .unwrap();
        assert_eq!(
            s.get(&a.id).unwrap().group_id.as_deref(),
            Some(g.id.as_str())
        );
        assert_eq!(
            s.get(&b.id).unwrap().group_id.as_deref(),
            Some(g.id.as_str())
        );
        assert!(s
            .set_group(std::slice::from_ref(&a.id), Some("nope"))
            .is_err());
        s.set_group(std::slice::from_ref(&a.id), None).unwrap();
        assert_eq!(s.get(&a.id).unwrap().group_id, None);
        assert_eq!(
            s.get(&b.id).unwrap().group_id.as_deref(),
            Some(g.id.as_str())
        );
    }

    #[test]
    fn os_is_stored_normalised_and_settable() {
        let s = HostStore::open_in_memory().unwrap();
        let mut i = input("o");
        i.os = Some(" Ubuntu ".into());
        let h = s.create(&i).unwrap();
        assert_eq!(h.os.as_deref(), Some("ubuntu"));
        i.os = Some("not valid!".into());
        assert_eq!(s.update(&h.id, &i).unwrap().os, None);
        s.set_os(&h.id, Some("debian")).unwrap();
        assert_eq!(s.get(&h.id).unwrap().os.as_deref(), Some("debian"));
        assert_eq!(s.duplicate(&h.id).unwrap().os.as_deref(), Some("debian"));
        s.set_os(&h.id, None).unwrap();
        assert_eq!(s.get(&h.id).unwrap().os, None);
    }

    #[test]
    fn settings_roundtrip() {
        let s = HostStore::open_in_memory().unwrap();
        assert!(s.setting_get("theme").unwrap().is_none());
        s.setting_set("theme", &serde_json::json!("dark")).unwrap();
        s.setting_set("theme", &serde_json::json!("light")).unwrap();
        assert_eq!(s.setting_get("theme").unwrap().unwrap(), "light");
        assert_eq!(s.settings_all().unwrap().len(), 1);
    }
}

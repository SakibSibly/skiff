//! SFTP service on an existing SSH connection: browsing, file operations and a
//! transfer queue with streaming up/downloads, progress, cancel and conflict handling.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use russh_sftp::client::fs::Metadata;
use russh_sftp::client::SftpSession;
use russh_sftp::protocol::{FileType, OpenFlags};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot, Semaphore};
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use crate::error::{CoreError, Result};

const CHUNK: usize = 256 * 1024;
const PART_SUFFIX: &str = ".skiff-part";
const PROGRESS_INTERVAL: Duration = Duration::from_millis(150);
/// Transfers running at the same time per SFTP session.
const MAX_PARALLEL: usize = 3;

const TS_DIR: &str = "../../../ui/src/lib/api/generated/";

// ---------------------------------------------------------------- browsing

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = TS_DIR)]
pub enum EntryKind {
    File,
    Dir,
    Symlink,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = TS_DIR)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub kind: EntryKind,
    /// For symlinks: the target is a directory (so the UI can navigate into it).
    pub link_to_dir: bool,
    #[ts(type = "number")]
    pub size: u64,
    /// Unix seconds.
    #[ts(type = "number | null")]
    pub modified: Option<i64>,
    /// Permission bits (e.g. 0o755), without file type bits.
    pub mode: Option<u32>,
    pub owner: Option<String>,
    pub group: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = TS_DIR)]
pub struct Listing {
    /// Canonical absolute path of the directory.
    pub path: String,
    pub entries: Vec<Entry>,
}

pub fn join_remote(dir: &str, name: &str) -> String {
    if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

fn kind_of(m: &Metadata) -> EntryKind {
    match m.file_type() {
        FileType::Dir => EntryKind::Dir,
        FileType::File => EntryKind::File,
        FileType::Symlink => EntryKind::Symlink,
        FileType::Other => EntryKind::Other,
    }
}

fn entry_from(dir: &str, name: String, m: &Metadata) -> Entry {
    Entry {
        path: join_remote(dir, &name),
        name,
        kind: kind_of(m),
        link_to_dir: false,
        size: m.size.unwrap_or(0),
        modified: m.mtime.map(i64::from),
        mode: m.permissions.map(|p| p & 0o7777),
        owner: m.user.clone().or_else(|| m.uid.map(|u| u.to_string())),
        group: m.group.clone().or_else(|| m.gid.map(|g| g.to_string())),
    }
}

#[derive(Clone)]
pub struct Sftp {
    pub(crate) s: Arc<SftpSession>,
}

impl Sftp {
    pub fn new(session: SftpSession) -> Self {
        Self {
            s: Arc::new(session),
        }
    }

    pub async fn close(&self) {
        let _ = self.s.close().await;
    }

    pub async fn list(&self, path: &str) -> Result<Listing> {
        let canon = self
            .s
            .canonicalize(if path.is_empty() { "." } else { path })
            .await?;
        let canon = canon.to_string();
        let mut entries = Vec::new();
        for e in self.s.read_dir(canon.clone()).await? {
            entries.push(entry_from(&canon, e.file_name().to_string(), &e.metadata()));
        }
        for e in entries.iter_mut().filter(|e| e.kind == EntryKind::Symlink) {
            if let Ok(m) = self.s.metadata(e.path.clone()).await {
                e.link_to_dir = m.is_dir();
                e.size = m.size.unwrap_or(e.size);
            }
        }
        Ok(Listing {
            path: canon,
            entries,
        })
    }

    pub async fn stat(&self, path: &str) -> Result<Entry> {
        let m = self.s.metadata(path).await?;
        let (dir, name) = split_remote(path);
        Ok(entry_from(&dir, name, &m))
    }

    pub async fn mkdir(&self, path: &str) -> Result<()> {
        if self.exists(path).await? {
            return Err(CoreError::Exists(path.to_string()));
        }
        Ok(self.s.create_dir(path).await?)
    }

    pub async fn rename(&self, from: &str, to: &str) -> Result<()> {
        if self.exists(to).await? {
            return Err(CoreError::Exists(to.to_string()));
        }
        Ok(self.s.rename(from, to).await?)
    }

    pub async fn chmod(&self, path: &str, mode: u32) -> Result<()> {
        if mode > 0o7777 {
            return Err(CoreError::Invalid(
                "mode must be at most 7777 (octal)".into(),
            ));
        }
        let attrs = Metadata {
            permissions: Some(mode),
            ..Metadata::empty()
        };
        Ok(self.s.set_metadata(path, attrs).await?)
    }

    /// Delete a file, symlink or directory. Directories need `recursive` unless empty.
    /// Symlinks are removed, never followed.
    pub async fn delete(&self, path: &str, recursive: bool) -> Result<()> {
        let m = self.s.symlink_metadata(path).await?;
        if !m.is_dir() {
            return Ok(self.s.remove_file(path).await?);
        }
        if recursive {
            // Iterative post-order traversal.
            let mut stack: Vec<(String, bool)> = vec![(path.to_string(), false)];
            while let Some((p, visited)) = stack.pop() {
                if visited {
                    self.s.remove_dir(p).await?;
                    continue;
                }
                stack.push((p.clone(), true));
                for e in self.s.read_dir(p.clone()).await? {
                    let child = e.path().to_string();
                    if e.file_type() == FileType::Dir {
                        stack.push((child, false));
                    } else {
                        self.s.remove_file(child).await?;
                    }
                }
            }
            Ok(())
        } else {
            Ok(self.s.remove_dir(path).await?)
        }
    }

    /// Read a whole (small) remote file into memory. Not used for transfers.
    pub async fn read_all(&self, path: &str) -> Result<Vec<u8>> {
        Ok(self.s.read(path).await?)
    }

    pub async fn exists(&self, path: &str) -> Result<bool> {
        Ok(self.s.try_exists(path).await?)
    }
}

fn split_remote(path: &str) -> (String, String) {
    match path.rsplit_once('/') {
        Some(("", n)) => ("/".into(), n.into()),
        Some((d, n)) => (d.into(), n.into()),
        None => (".".into(), path.into()),
    }
}

// --------------------------------------------------------------- transfers

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = TS_DIR)]
pub enum Direction {
    Upload,
    Download,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export, export_to = TS_DIR)]
pub struct TransferInfo {
    #[ts(type = "number")]
    pub id: u64,
    pub name: String,
    pub direction: Direction,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = TS_DIR)]
pub enum Resolution {
    Overwrite,
    Skip,
    Rename,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = TS_DIR)]
pub enum TransferEvent {
    Started {
        #[ts(type = "number")]
        id: u64,
    },
    Progress {
        #[ts(type = "number")]
        id: u64,
        #[ts(type = "number")]
        bytes_done: u64,
        #[ts(type = "number")]
        bytes_total: u64,
        /// Bytes per second (smoothed).
        rate: f64,
    },
    Conflict {
        #[ts(type = "number")]
        id: u64,
        #[ts(type = "number")]
        conflict_id: u64,
        /// File name that already exists at the destination.
        name: String,
        /// Full destination path (remote for uploads, local for downloads).
        path: String,
    },
    Done {
        #[ts(type = "number")]
        id: u64,
        /// Files skipped because of conflicts or unsupported types.
        skipped: u32,
    },
    Error {
        #[ts(type = "number")]
        id: u64,
        message: String,
    },
    Cancelled {
        #[ts(type = "number")]
        id: u64,
    },
}

struct Ctx {
    id: u64,
    sftp: Sftp,
    tx: mpsc::UnboundedSender<TransferEvent>,
    cancel: CancellationToken,
    conflicts: Arc<Conflicts>,
    /// Remembered answer after "apply to all".
    sticky: Option<Resolution>,
    done: u64,
    total: u64,
    skipped: u32,
    rate: f64,
    last_emit: Instant,
    last_bytes: u64,
}

#[derive(Default)]
struct Conflicts {
    next: AtomicU64,
    waiting: Mutex<HashMap<u64, oneshot::Sender<(Resolution, bool)>>>,
}

impl Ctx {
    fn emit(&self, e: TransferEvent) {
        let _ = self.tx.send(e);
    }

    fn progress(&mut self, force: bool) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_emit);
        if !force && dt < PROGRESS_INTERVAL {
            return;
        }
        let inst = (self.done - self.last_bytes) as f64 / dt.as_secs_f64().max(0.001);
        self.rate = if self.rate == 0.0 {
            inst
        } else {
            self.rate * 0.6 + inst * 0.4
        };
        self.last_emit = now;
        self.last_bytes = self.done;
        self.emit(TransferEvent::Progress {
            id: self.id,
            bytes_done: self.done,
            bytes_total: self.total,
            rate: self.rate,
        });
    }

    fn check_cancel(&self) -> Result<()> {
        if self.cancel.is_cancelled() {
            Err(CoreError::Cancelled)
        } else {
            Ok(())
        }
    }

    /// Ask the user what to do about an existing destination file.
    async fn resolve(&mut self, name: &str, path: &str) -> Result<Resolution> {
        if let Some(r) = self.sticky {
            return Ok(r);
        }
        let cid = self.conflicts.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.conflicts.waiting.lock().unwrap().insert(cid, tx);
        self.emit(TransferEvent::Conflict {
            id: self.id,
            conflict_id: cid,
            name: name.into(),
            path: path.into(),
        });
        let answer = tokio::select! {
            _ = self.cancel.cancelled() => {
                self.conflicts.waiting.lock().unwrap().remove(&cid);
                return Err(CoreError::Cancelled);
            }
            a = rx => a.map_err(|_| CoreError::Cancelled)?,
        };
        if answer.1 {
            self.sticky = Some(answer.0);
        }
        Ok(answer.0)
    }

    /// Copy `r` into `w` in bounded chunks (memory stays flat), reporting progress.
    async fn pump<R, W>(&mut self, r: &mut R, w: &mut W) -> Result<()>
    where
        R: tokio::io::AsyncRead + Unpin,
        W: tokio::io::AsyncWrite + Unpin,
    {
        let mut buf = vec![0u8; CHUNK];
        loop {
            let n = tokio::select! {
                _ = self.cancel.cancelled() => return Err(CoreError::Cancelled),
                n = r.read(&mut buf) => n?,
            };
            if n == 0 {
                return Ok(());
            }
            tokio::select! {
                _ = self.cancel.cancelled() => return Err(CoreError::Cancelled),
                res = w.write_all(&buf[..n]) => res?,
            }
            self.done += n as u64;
            self.progress(false);
        }
    }
}

/// `name`, `name (1)`, `name (2)`.. keeping the extension, first one that does not exist.
fn numbered(name: &str, n: u32) -> String {
    match name.rfind('.').filter(|&i| i > 0) {
        Some(i) => format!("{} ({n}){}", &name[..i], &name[i..]),
        None => format!("{name} ({n})"),
    }
}

#[derive(Clone)]
pub struct TransferQueue {
    sftp: Sftp,
    tx: mpsc::UnboundedSender<TransferEvent>,
    sem: Arc<Semaphore>,
    next: Arc<AtomicU64>,
    tokens: Arc<Mutex<HashMap<u64, CancellationToken>>>,
    conflicts: Arc<Conflicts>,
}

enum LocalItem {
    Dir(PathBuf),
    File { rel: PathBuf, size: u64, mode: u32 },
}

fn mode_of(m: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    m.permissions().mode() & 0o777
}

/// Walk a local path (blocking). Symlinks inside folders are skipped.
fn walk_local(root: &Path) -> std::io::Result<(Vec<LocalItem>, u32)> {
    let mut out = vec![];
    let mut skipped = 0;
    let md = std::fs::metadata(root)?;
    if md.is_file() {
        out.push(LocalItem::File {
            rel: PathBuf::new(),
            size: md.len(),
            mode: mode_of(&md),
        });
        return Ok((out, 0));
    }
    out.push(LocalItem::Dir(PathBuf::new()));
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let mut names: Vec<_> =
            std::fs::read_dir(root.join(&rel))?.collect::<std::result::Result<_, _>>()?;
        names.sort_by_key(|e| e.file_name());
        for e in names {
            let ft = e.file_type()?;
            let child = rel.join(e.file_name());
            if ft.is_symlink() {
                skipped += 1;
            } else if ft.is_dir() {
                out.push(LocalItem::Dir(child.clone()));
                stack.push(child);
            } else if ft.is_file() {
                let md = e.metadata()?;
                out.push(LocalItem::File {
                    rel: child,
                    size: md.len(),
                    mode: mode_of(&md),
                });
            } else {
                skipped += 1;
            }
        }
    }
    Ok((out, skipped))
}

fn rel_to_remote(base: &str, rel: &Path) -> String {
    let mut p = base.to_string();
    for c in rel.components() {
        p = join_remote(&p, &c.as_os_str().to_string_lossy());
    }
    p
}

impl TransferQueue {
    pub fn new(sftp: Sftp, tx: mpsc::UnboundedSender<TransferEvent>) -> Self {
        Self {
            sftp,
            tx,
            sem: Arc::new(Semaphore::new(MAX_PARALLEL)),
            next: Arc::new(AtomicU64::new(1)),
            tokens: Arc::default(),
            conflicts: Arc::default(),
        }
    }

    pub fn cancel(&self, id: u64) {
        if let Some(t) = self.tokens.lock().unwrap().get(&id) {
            t.cancel();
        }
    }

    pub fn cancel_all(&self) {
        for t in self.tokens.lock().unwrap().values() {
            t.cancel();
        }
    }

    /// Answer a `Conflict` event.
    pub fn resolve_conflict(&self, conflict_id: u64, resolution: Resolution, apply_to_all: bool) {
        if let Some(tx) = self.conflicts.waiting.lock().unwrap().remove(&conflict_id) {
            let _ = tx.send((resolution, apply_to_all));
        }
    }

    fn spawn<F, Fut>(
        &self,
        name: String,
        direction: Direction,
        is_dir: bool,
        run: F,
    ) -> TransferInfo
    where
        F: FnOnce(Ctx) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = (Ctx, Result<()>)> + Send,
    {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let cancel = CancellationToken::new();
        self.tokens.lock().unwrap().insert(id, cancel.clone());
        let q = self.clone();
        tokio::spawn(async move {
            let permit = tokio::select! {
                p = q.sem.clone().acquire_owned() => p.ok(),
                _ = cancel.cancelled() => None,
            };
            let ctx = Ctx {
                id,
                sftp: q.sftp.clone(),
                tx: q.tx.clone(),
                cancel: cancel.clone(),
                conflicts: q.conflicts.clone(),
                sticky: None,
                done: 0,
                total: 0,
                skipped: 0,
                rate: 0.0,
                last_emit: Instant::now(),
                last_bytes: 0,
            };
            if permit.is_none() {
                let _ = q.tx.send(TransferEvent::Cancelled { id });
            } else {
                let _ = q.tx.send(TransferEvent::Started { id });
                let (mut ctx, res) = run(ctx).await;
                ctx.progress(true);
                let _ = q.tx.send(match res {
                    Ok(()) => TransferEvent::Done {
                        id,
                        skipped: ctx.skipped,
                    },
                    Err(CoreError::Cancelled) => TransferEvent::Cancelled { id },
                    Err(e) => TransferEvent::Error {
                        id,
                        message: e.to_string(),
                    },
                });
            }
            q.tokens.lock().unwrap().remove(&id);
            drop(permit);
        });
        TransferInfo {
            id,
            name,
            direction,
            is_dir,
        }
    }

    /// Upload local files/folders into `remote_dir`. One transfer per top-level path.
    pub async fn upload(
        &self,
        local_paths: Vec<PathBuf>,
        remote_dir: String,
    ) -> Result<Vec<TransferInfo>> {
        let mut infos = vec![];
        for lp in local_paths {
            let md = tokio::fs::metadata(&lp).await?;
            let name = lp
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .ok_or_else(|| CoreError::Invalid(format!("bad path {}", lp.display())))?;
            let dir = remote_dir.clone();
            let n2 = name.clone();
            infos.push(self.spawn(
                name,
                Direction::Upload,
                md.is_dir(),
                move |mut ctx| async move {
                    let r = upload_one(&mut ctx, &lp, &dir, &n2).await;
                    (ctx, r)
                },
            ));
        }
        Ok(infos)
    }

    /// Download remote files/folders into `local_dir`.
    pub async fn download(
        &self,
        remote_paths: Vec<String>,
        local_dir: PathBuf,
    ) -> Result<Vec<TransferInfo>> {
        let mut infos = vec![];
        for rp in remote_paths {
            let m = self.sftp.s.metadata(rp.clone()).await?;
            let (_, name) = split_remote(&rp);
            let dir = local_dir.clone();
            infos.push(self.spawn(
                name.clone(),
                Direction::Download,
                m.is_dir(),
                move |mut ctx| async move {
                    let r = download_one(&mut ctx, &rp, &dir, &name).await;
                    (ctx, r)
                },
            ));
        }
        Ok(infos)
    }
}

async fn upload_one(ctx: &mut Ctx, local: &Path, remote_dir: &str, name: &str) -> Result<()> {
    let root = local.to_path_buf();
    let (items, skipped) = tokio::task::spawn_blocking(move || walk_local(&root))
        .await
        .map_err(|_| CoreError::Closed)??;
    ctx.skipped += skipped;
    ctx.total = items
        .iter()
        .map(|i| {
            if let LocalItem::File { size, .. } = i {
                *size
            } else {
                0
            }
        })
        .sum();
    ctx.progress(true);

    let is_dir = matches!(items.first(), Some(LocalItem::Dir(_)));
    // For a folder, the root directory name may itself conflict (merge is fine for dirs).
    let base = join_remote(remote_dir, name);
    if is_dir {
        ensure_remote_dir(&ctx.sftp, &base).await?;
    }
    for item in items {
        ctx.check_cancel()?;
        match item {
            LocalItem::Dir(rel) if rel.as_os_str().is_empty() => {}
            LocalItem::Dir(rel) => {
                ensure_remote_dir(&ctx.sftp, &rel_to_remote(&base, &rel)).await?
            }
            LocalItem::File { rel, size, mode } => {
                let (src, target) = if is_dir {
                    (local.join(&rel), rel_to_remote(&base, &rel))
                } else {
                    (local.to_path_buf(), base.clone())
                };
                upload_file(ctx, &src, &target, size, mode).await?;
            }
        }
    }
    Ok(())
}

async fn ensure_remote_dir(sftp: &Sftp, path: &str) -> Result<()> {
    match sftp.s.metadata(path).await {
        Ok(m) if m.is_dir() => Ok(()),
        Ok(_) => Err(CoreError::Exists(format!("{path} (not a directory)"))),
        Err(_) => sftp.mkdir(path).await,
    }
}

async fn upload_file(ctx: &mut Ctx, src: &Path, target: &str, size: u64, mode: u32) -> Result<()> {
    let sftp = ctx.sftp.clone();
    let mut target = target.to_string();
    let mut overwrite = false;
    if sftp.exists(&target).await? {
        let (_, fname) = split_remote(&target);
        match ctx.resolve(&fname, &target).await? {
            Resolution::Skip => {
                ctx.skipped += 1;
                ctx.done += size;
                ctx.progress(false);
                return Ok(());
            }
            Resolution::Overwrite => overwrite = true,
            Resolution::Rename => {
                let (dir, fname) = split_remote(&target);
                let mut n = 1;
                loop {
                    let cand = join_remote(&dir, &numbered(&fname, n));
                    if !sftp.exists(&cand).await? {
                        target = cand;
                        break;
                    }
                    n += 1;
                }
            }
        }
    }
    let part = format!("{target}{PART_SUFFIX}");
    let res = upload_stream(ctx, src, &part, &target, mode, overwrite).await;
    if res.is_err() {
        // Clean up the temp file on cancel or failure.
        let _ = sftp.s.remove_file(part).await;
    }
    res
}

async fn upload_stream(
    ctx: &mut Ctx,
    src: &Path,
    part: &str,
    target: &str,
    mode: u32,
    overwrite: bool,
) -> Result<()> {
    let mut file = tokio::fs::File::open(src).await?;
    let mut remote = ctx
        .sftp
        .s
        .open_with_flags(
            part,
            OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE,
        )
        .await?;
    ctx.pump(&mut file, &mut remote).await?;
    remote.shutdown().await?; // flush pipelined writes and close the handle
    ctx.check_cancel()?;
    let attrs = Metadata {
        permissions: Some(mode),
        ..Metadata::empty()
    };
    ctx.sftp.s.set_metadata(part, attrs).await?;
    if overwrite {
        // Atomic replace when the server supports it, else remove + rename.
        if !ctx.sftp.s.posix_rename(part, target).await? {
            ctx.sftp.s.remove_file(target).await?;
            ctx.sftp.s.rename(part, target).await?;
        }
    } else {
        ctx.sftp.s.rename(part, target).await?;
    }
    Ok(())
}

// ---- download ----

enum RemoteItem {
    Dir(String),
    File { rel: String, size: u64, mode: u32 },
}

async fn walk_remote(sftp: &Sftp, root: &str) -> Result<(Vec<RemoteItem>, u32)> {
    let m = sftp.s.metadata(root).await?;
    if !m.is_dir() {
        return Ok((
            vec![RemoteItem::File {
                rel: String::new(),
                size: m.size.unwrap_or(0),
                mode: m.permissions.unwrap_or(0o644) & 0o777,
            }],
            0,
        ));
    }
    let mut out = vec![RemoteItem::Dir(String::new())];
    let mut skipped = 0;
    let mut stack = vec![String::new()];
    while let Some(rel) = stack.pop() {
        let dir = if rel.is_empty() {
            root.to_string()
        } else {
            join_remote(root, &rel)
        };
        let mut entries: Vec<_> = sftp.s.read_dir(dir).await?.collect();
        entries.sort_by_key(|e| e.file_name().to_string());
        for e in entries {
            let name = e.file_name().to_string();
            let child = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            let mut meta = e.metadata();
            let mut ft = e.file_type();
            if ft == FileType::Symlink {
                // Follow symlinks to files; skip symlinked directories (loop risk).
                match sftp.s.metadata(e.path().to_string()).await {
                    Ok(t) if t.is_dir() => {
                        skipped += 1;
                        continue;
                    }
                    Ok(t) => {
                        meta = t;
                        ft = FileType::File;
                    }
                    Err(_) => {
                        skipped += 1;
                        continue;
                    }
                }
            }
            match ft {
                FileType::Dir => {
                    out.push(RemoteItem::Dir(child.clone()));
                    stack.push(child);
                }
                FileType::File => out.push(RemoteItem::File {
                    rel: child,
                    size: meta.size.unwrap_or(0),
                    mode: meta.permissions.unwrap_or(0o644) & 0o777,
                }),
                _ => skipped += 1,
            }
        }
    }
    Ok((out, skipped))
}

fn safe_component(s: &str) -> bool {
    !s.is_empty() && s != "." && s != ".." && !s.contains('/') && !s.contains('\0')
}

/// Map a remote relative path to a local one, refusing anything that could escape `base`.
fn rel_to_local(base: &Path, rel: &str) -> Result<PathBuf> {
    let mut p = base.to_path_buf();
    for c in rel.split('/').filter(|c| !c.is_empty()) {
        if !safe_component(c) {
            return Err(CoreError::Invalid(format!(
                "unsafe remote file name: {c:?}"
            )));
        }
        p.push(c);
    }
    Ok(p)
}

async fn download_one(ctx: &mut Ctx, remote: &str, local_dir: &Path, name: &str) -> Result<()> {
    if !safe_component(name) {
        return Err(CoreError::Invalid(format!(
            "unsafe remote file name: {name:?}"
        )));
    }
    let (items, skipped) = walk_remote(&ctx.sftp, remote).await?;
    ctx.skipped += skipped;
    ctx.total = items
        .iter()
        .map(|i| {
            if let RemoteItem::File { size, .. } = i {
                *size
            } else {
                0
            }
        })
        .sum();
    ctx.progress(true);
    let base = local_dir.join(name);
    let is_dir = matches!(items.first(), Some(RemoteItem::Dir(_)));
    if is_dir {
        tokio::fs::create_dir_all(&base).await?;
    }
    for item in items {
        ctx.check_cancel()?;
        match item {
            RemoteItem::Dir(rel) => {
                if !rel.is_empty() {
                    tokio::fs::create_dir_all(rel_to_local(&base, &rel)?).await?;
                }
            }
            RemoteItem::File { rel, size, mode } => {
                let (rsrc, target) = if is_dir {
                    (join_remote(remote, &rel), rel_to_local(&base, &rel)?)
                } else {
                    (remote.to_string(), base.clone())
                };
                download_file(ctx, &rsrc, target, size, mode).await?;
            }
        }
    }
    Ok(())
}

async fn download_file(
    ctx: &mut Ctx,
    rsrc: &str,
    mut target: PathBuf,
    size: u64,
    mode: u32,
) -> Result<()> {
    let mut overwrite = false;
    if tokio::fs::try_exists(&target).await? {
        let fname = target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match ctx.resolve(&fname, &target.to_string_lossy()).await? {
            Resolution::Skip => {
                ctx.skipped += 1;
                ctx.done += size;
                ctx.progress(false);
                return Ok(());
            }
            Resolution::Overwrite => overwrite = true,
            Resolution::Rename => {
                let dir = target.parent().map(Path::to_path_buf).unwrap_or_default();
                let mut n = 1;
                loop {
                    let cand = dir.join(numbered(&fname, n));
                    if !tokio::fs::try_exists(&cand).await? {
                        target = cand;
                        break;
                    }
                    n += 1;
                }
            }
        }
    }
    let mut part_name = target.file_name().unwrap_or_default().to_os_string();
    part_name.push(PART_SUFFIX);
    let part = target.with_file_name(part_name);
    let res = download_stream(ctx, rsrc, &part, &target, mode, overwrite).await;
    if res.is_err() {
        let _ = tokio::fs::remove_file(&part).await;
    }
    res
}

async fn download_stream(
    ctx: &mut Ctx,
    rsrc: &str,
    part: &Path,
    target: &Path,
    mode: u32,
    overwrite: bool,
) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut remote = ctx.sftp.s.open(rsrc).await?;
    let mut file = tokio::fs::File::create(part).await?;
    ctx.pump(&mut remote, &mut file).await?;
    file.flush().await?;
    file.sync_all().await?;
    drop(file);
    ctx.check_cancel()?;
    tokio::fs::set_permissions(part, std::fs::Permissions::from_mode(mode)).await?;
    if overwrite {
        // rename(2) replaces atomically on POSIX.
    }
    tokio::fs::rename(part, target).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbered_names_keep_extension() {
        assert_eq!(numbered("a.txt", 1), "a (1).txt");
        assert_eq!(numbered("archive.tar.gz", 2), "archive.tar (2).gz");
        assert_eq!(numbered("noext", 3), "noext (3)");
        assert_eq!(numbered(".bashrc", 1), ".bashrc (1)");
    }

    #[test]
    fn remote_path_helpers() {
        assert_eq!(join_remote("/a", "b"), "/a/b");
        assert_eq!(join_remote("/", "b"), "/b");
        assert_eq!(split_remote("/a/b"), ("/a".into(), "b".into()));
        assert_eq!(split_remote("/b"), ("/".into(), "b".into()));
        assert_eq!(rel_to_remote("/x", Path::new("d/f")), "/x/d/f");
    }

    #[test]
    fn unsafe_remote_names_are_rejected() {
        let base = Path::new("/tmp/dl");
        assert!(rel_to_local(base, "ok/file").is_ok());
        assert!(rel_to_local(base, "../etc/passwd").is_err());
        assert!(rel_to_local(base, "a/../../b").is_err());
        assert!(!safe_component(".."));
        assert!(!safe_component("a/b"));
    }

    #[test]
    fn walk_local_includes_empty_dirs_and_modes() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("tree");
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::create_dir_all(root.join("empty")).unwrap();
        std::fs::write(root.join("a/f.txt"), b"hello").unwrap();
        std::fs::set_permissions(root.join("a/f.txt"), std::fs::Permissions::from_mode(0o750))
            .unwrap();
        std::os::unix::fs::symlink("a/f.txt", root.join("link")).unwrap();
        let (items, skipped) = walk_local(&root).unwrap();
        assert_eq!(skipped, 1, "symlink skipped");
        let dirs: Vec<_> = items
            .iter()
            .filter_map(|i| {
                if let LocalItem::Dir(p) = i {
                    Some(p.to_string_lossy().into_owned())
                } else {
                    None
                }
            })
            .collect();
        assert!(dirs.contains(&"empty".to_string()) && dirs.contains(&"a/b".to_string()));
        let f = items
            .iter()
            .find_map(|i| {
                if let LocalItem::File { rel, size, mode } = i {
                    Some((rel.clone(), *size, *mode))
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!((f.1, f.2), (5, 0o750));
    }
}

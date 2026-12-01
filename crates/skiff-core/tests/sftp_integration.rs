//! SFTP integration tests against a real sshd (see ssh_integration.rs for setup).

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use skiff_core::session::*;
use skiff_core::sftp::*;
use tokio::sync::mpsc;

struct Ui;
impl Interaction for Ui {
    fn host_key(&self, _: HostKeyInfo) -> BoxFuture<HostKeyDecision> {
        Box::pin(async {
            HostKeyDecision {
                accept: true,
                persist: false,
            }
        })
    }
    fn keyboard_interactive(
        &self,
        _: String,
        _: String,
        _: Vec<KbdPrompt>,
    ) -> BoxFuture<Option<Vec<String>>> {
        Box::pin(async { None })
    }
}

struct Fixture {
    sftp: Sftp,
    q: TransferQueue,
    ev: mpsc::UnboundedReceiver<TransferEvent>,
    /// Unique remote working directory.
    remote: String,
    _session: SessionHandle,
}

macro_rules! fixture {
    () => {
        match fixture().await {
            Some(f) => f,
            None => {
                eprintln!("SKIFF_TEST_SSH_PORT not set; skipping");
                return;
            }
        }
    };
}

async fn fixture() -> Option<Fixture> {
    let port: u16 = std::env::var("SKIFF_TEST_SSH_PORT").ok()?.parse().ok()?;
    let kh = tempfile::tempdir().unwrap().keep().join("known_hosts");
    let (tx, mut rx) = mpsc::channel(1024);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let session = open(
        ConnectParams {
            host: "127.0.0.1".into(),
            port,
            username: "skiff".into(),
            auth: AuthMethod::Password(Secret::new("skiff")),
            cols: 80,
            rows: 24,
            known_hosts: Some(kh),
        },
        Arc::new(Ui),
        tx,
    )
    .await
    .unwrap();
    let sftp = Sftp::new(session.open_sftp().await.unwrap());
    let home = sftp.list(".").await.unwrap().path;
    let remote = format!("{home}/t-{}", uuid());
    sftp.mkdir(&remote).await.unwrap();
    let (etx, ev) = mpsc::unbounded_channel();
    let q = TransferQueue::new(sftp.clone(), etx);
    Some(Fixture {
        sftp,
        q,
        ev,
        remote,
        _session: session,
    })
}

fn uuid() -> String {
    format!(
        "{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )
}

/// Collect events until `n` transfers finished; answer conflicts with `answer`.
async fn drain(
    f: &mut Fixture,
    n: usize,
    answer: Option<(Resolution, bool)>,
) -> Vec<TransferEvent> {
    let mut finished = vec![];
    tokio::time::timeout(Duration::from_secs(120), async {
        while finished.len() < n {
            let e = f.ev.recv().await.expect("event channel closed");
            if let TransferEvent::Conflict { conflict_id, .. } = &e {
                let (r, all) = answer.expect("unexpected conflict");
                f.q.resolve_conflict(*conflict_id, r, all);
            }
            if matches!(
                e,
                TransferEvent::Done { .. }
                    | TransferEvent::Error { .. }
                    | TransferEvent::Cancelled { .. }
            ) {
                finished.push(e);
            }
        }
    })
    .await
    .expect("timed out waiting for transfers");
    finished
}

fn local_tree(root: &Path) {
    std::fs::create_dir_all(root.join("sub/deeper")).unwrap();
    std::fs::create_dir_all(root.join("empty_dir")).unwrap();
    std::fs::write(root.join("top.txt"), b"top").unwrap();
    std::fs::write(root.join("sub/a.bin"), vec![7u8; 300_000]).unwrap();
    std::fs::write(root.join("sub/deeper/run.sh"), b"#!/bin/sh\n").unwrap();
    std::fs::set_permissions(
        root.join("sub/deeper/run.sh"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
}

#[tokio::test]
async fn browse_mkdir_rename_chmod_delete() {
    let f = fixture!();
    let dir = format!("{}/ops", f.remote);
    f.sftp.mkdir(&dir).await.unwrap();
    f.sftp.mkdir(&format!("{dir}/child")).await.unwrap();
    let l = f.sftp.list(&dir).await.unwrap();
    assert_eq!(l.path, dir);
    assert_eq!(l.entries.len(), 1);
    assert_eq!(l.entries[0].kind, EntryKind::Dir);

    f.sftp
        .rename(&format!("{dir}/child"), &format!("{dir}/kid"))
        .await
        .unwrap();
    assert!(
        f.sftp
            .rename(&format!("{dir}/kid"), &format!("{dir}/kid"))
            .await
            .is_err(),
        "no clobber on rename"
    );
    f.sftp.chmod(&format!("{dir}/kid"), 0o700).await.unwrap();
    assert_eq!(
        f.sftp.stat(&format!("{dir}/kid")).await.unwrap().mode,
        Some(0o700)
    );
    assert!(f.sftp.chmod(&dir, 0o17777).await.is_err());

    // non-recursive delete of a non-empty dir fails; recursive succeeds
    f.sftp.mkdir(&format!("{dir}/kid/x")).await.unwrap();
    assert!(f.sftp.delete(&format!("{dir}/kid"), false).await.is_err());
    f.sftp.delete(&dir, true).await.unwrap();
    assert!(!f.sftp.exists(&dir).await.unwrap());
    f.sftp.delete(&f.remote, true).await.unwrap();
}

#[tokio::test]
async fn upload_folder_reproduces_tree_with_empty_dirs_and_modes() {
    let mut f = fixture!();
    let tmp = tempfile::tempdir().unwrap();
    let tree = tmp.path().join("proj");
    local_tree(&tree);
    let infos =
        f.q.upload(vec![tree.clone()], f.remote.clone())
            .await
            .unwrap();
    assert_eq!(infos.len(), 1);
    assert!(infos[0].is_dir);
    let done = drain(&mut f, 1, None).await;
    assert!(
        matches!(done[0], TransferEvent::Done { skipped: 0, .. }),
        "{done:?}"
    );

    let root = format!("{}/proj", f.remote);
    let names = |p: String| {
        let sftp = f.sftp.clone();
        async move {
            let mut v: Vec<_> = sftp
                .list(&p)
                .await
                .unwrap()
                .entries
                .into_iter()
                .map(|e| e.name)
                .collect();
            v.sort();
            v
        }
    };
    assert_eq!(names(root.clone()).await, ["empty_dir", "sub", "top.txt"]);
    assert_eq!(names(format!("{root}/sub")).await, ["a.bin", "deeper"]);
    let run = f
        .sftp
        .stat(&format!("{root}/sub/deeper/run.sh"))
        .await
        .unwrap();
    assert_eq!(run.mode, Some(0o755), "file mode preserved");
    assert_eq!(
        f.sftp
            .stat(&format!("{root}/sub/a.bin"))
            .await
            .unwrap()
            .size,
        300_000
    );
    assert!(f
        .sftp
        .list(&format!("{root}/empty_dir"))
        .await
        .unwrap()
        .entries
        .is_empty());
    // no temp files left behind
    assert!(names(format!("{root}/sub"))
        .await
        .iter()
        .all(|n| !n.ends_with(".skiff-part")));

    // Round trip: download it back and compare.
    let out = tempfile::tempdir().unwrap();
    f.q.download(vec![root.clone()], out.path().to_path_buf())
        .await
        .unwrap();
    drain(&mut f, 1, None).await;
    let back = out.path().join("proj");
    assert_eq!(std::fs::read(back.join("top.txt")).unwrap(), b"top");
    assert_eq!(
        std::fs::read(back.join("sub/a.bin")).unwrap(),
        vec![7u8; 300_000]
    );
    assert!(back.join("empty_dir").is_dir());
    assert!(back.join("sub/deeper").is_dir());
    assert_eq!(
        std::fs::metadata(back.join("sub/deeper/run.sh"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o755
    );
    f.sftp.delete(&f.remote, true).await.unwrap();
}

#[tokio::test]
async fn conflicts_skip_rename_overwrite() {
    let mut f = fixture!();
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("note.txt");
    std::fs::write(&file, b"v1").unwrap();
    f.q.upload(vec![file.clone()], f.remote.clone())
        .await
        .unwrap();
    drain(&mut f, 1, None).await;
    std::fs::write(&file, b"version-two").unwrap();
    let sftp = f.sftp.clone();
    let read = move |p: String| {
        let sftp = sftp.clone();
        async move { sftp.read_all(&p).await.unwrap() }
    };
    let target = format!("{}/note.txt", f.remote);

    // Skip: remote keeps v1
    f.q.upload(vec![file.clone()], f.remote.clone())
        .await
        .unwrap();
    let r = drain(&mut f, 1, Some((Resolution::Skip, false))).await;
    assert!(matches!(r[0], TransferEvent::Done { skipped: 1, .. }));
    assert_eq!(read(target.clone()).await, b"v1");

    // Rename: new file "note (1).txt"
    f.q.upload(vec![file.clone()], f.remote.clone())
        .await
        .unwrap();
    drain(&mut f, 1, Some((Resolution::Rename, false))).await;
    assert_eq!(read(target.clone()).await, b"v1");
    assert_eq!(
        read(format!("{}/note (1).txt", f.remote)).await,
        b"version-two"
    );

    // Overwrite: replaced atomically
    f.q.upload(vec![file.clone()], f.remote.clone())
        .await
        .unwrap();
    drain(&mut f, 1, Some((Resolution::Overwrite, false))).await;
    assert_eq!(read(target.clone()).await, b"version-two");

    // Download conflict: local file exists -> skip keeps local content
    let out = tempfile::tempdir().unwrap();
    std::fs::write(out.path().join("note.txt"), b"local").unwrap();
    f.q.download(vec![target.clone()], out.path().to_path_buf())
        .await
        .unwrap();
    drain(&mut f, 1, Some((Resolution::Skip, false))).await;
    assert_eq!(
        std::fs::read(out.path().join("note.txt")).unwrap(),
        b"local"
    );
    f.q.download(vec![target.clone()], out.path().to_path_buf())
        .await
        .unwrap();
    drain(&mut f, 1, Some((Resolution::Rename, false))).await;
    assert_eq!(
        std::fs::read(out.path().join("note (1).txt")).unwrap(),
        b"version-two"
    );
    f.sftp.delete(&f.remote, true).await.unwrap();
}

#[tokio::test]
async fn cancel_stops_promptly_and_cleans_up_temp() {
    let mut f = fixture!();
    let tmp = tempfile::tempdir().unwrap();
    let big = tmp.path().join("big.bin");
    // 1 GiB sparse file: far more than can finish before we cancel.
    std::fs::File::create(&big)
        .unwrap()
        .set_len(1 << 30)
        .unwrap();
    let info =
        f.q.upload(vec![big], f.remote.clone())
            .await
            .unwrap()
            .remove(0);
    // wait until bytes are flowing
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            if let Some(TransferEvent::Progress { bytes_done, .. }) = f.ev.recv().await {
                if bytes_done > 4 << 20 {
                    break;
                }
            }
        }
    })
    .await
    .unwrap();
    let t0 = std::time::Instant::now();
    f.q.cancel(info.id);
    let r = drain(&mut f, 1, None).await;
    assert!(matches!(r[0], TransferEvent::Cancelled { .. }), "{r:?}");
    assert!(
        t0.elapsed() < Duration::from_secs(3),
        "cancel took {:?}",
        t0.elapsed()
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    let left = f.sftp.list(&f.remote).await.unwrap().entries;
    assert!(
        left.is_empty(),
        "temp/partial file must be removed, found {:?}",
        left.iter().map(|e| &e.name).collect::<Vec<_>>()
    );
    f.sftp.delete(&f.remote, true).await.unwrap();
}

/// Run manually: SKIFF_TEST_BIG=1 cargo test ... large_upload_keeps_memory_flat -- --nocapture
#[tokio::test]
async fn large_upload_keeps_memory_flat() {
    let mut f = fixture!();
    if std::env::var("SKIFF_TEST_BIG").is_err() {
        eprintln!("SKIFF_TEST_BIG not set; skipping");
        return;
    }
    fn rss_kb() -> u64 {
        std::fs::read_to_string("/proc/self/status")
            .unwrap()
            .lines()
            .find(|l| l.starts_with("VmRSS:"))
            .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
            .unwrap()
    }
    let tmp = tempfile::tempdir().unwrap();
    let big = tmp.path().join("2g.bin");
    // Non-sparse enough content isn't needed for memory; length is what matters.
    std::fs::File::create(&big)
        .unwrap()
        .set_len(2 << 30)
        .unwrap();
    let before = rss_kb();
    let mut peak = before;
    f.q.upload(vec![big], f.remote.clone()).await.unwrap();
    let t0 = std::time::Instant::now();
    tokio::time::timeout(Duration::from_secs(600), async {
        loop {
            match f.ev.recv().await.unwrap() {
                TransferEvent::Progress { .. } => peak = peak.max(rss_kb()),
                TransferEvent::Done { .. } => break,
                TransferEvent::Error { message, .. } => panic!("{message}"),
                _ => {}
            }
        }
    })
    .await
    .unwrap();
    let secs = t0.elapsed().as_secs_f64();
    println!(
        "2 GiB upload: {:.1} MiB/s, RSS before {} MiB, peak {} MiB, growth {} MiB",
        2048.0 / secs,
        before / 1024,
        peak / 1024,
        (peak - before) / 1024
    );
    assert!(
        (peak - before) / 1024 < 50,
        "memory grew by more than 50 MiB"
    );

    // Download it back and time it.
    let out = tempfile::tempdir().unwrap();
    f.q.download(
        vec![format!("{}/2g.bin", f.remote)],
        out.path().to_path_buf(),
    )
    .await
    .unwrap();
    let t1 = std::time::Instant::now();
    let mut peak = rss_kb();
    loop {
        match f.ev.recv().await.unwrap() {
            TransferEvent::Progress { .. } => peak = peak.max(rss_kb()),
            TransferEvent::Done { .. } => break,
            TransferEvent::Error { message, .. } => panic!("{message}"),
            _ => {}
        }
    }
    println!(
        "2 GiB download: {:.1} MiB/s, peak RSS {} MiB",
        2048.0 / t1.elapsed().as_secs_f64(),
        peak / 1024
    );
    f.sftp.delete(&f.remote, true).await.unwrap();
}

#[allow(dead_code)]
fn _unused(_: PathBuf) {}

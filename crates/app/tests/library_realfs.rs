//! 真实文件系统上的"存在 / 缺失 / 已变更 / 无法访问"（P3 清单第 9 项：三平台都正确）。
//!
//! 只在 `BILI23_REAL_FS=1` 时运行（发布前由 `cargo xtask pre-release` 在本机运行，只覆盖本机平台，ADR-009）：
//! - Windows：`subst` 建一个虚拟盘符，再删掉；
//! - macOS：`hdiutil` 挂载一个 2 MB 的 dmg，再卸载；
//! - Linux：`sudo mount -t tmpfs` 挂载，再卸载（需要免密 sudo，GitHub runner 满足）。
//!
//! 断言：同一个卷上删除文件 → Missing；改内容 → Changed；卸载后 → Unreachable（不是 Missing）；
//! 重新挂载后恢复。平台分支在运行时按 `std::env::consts::OS` 判断（D6：平台条件编译只允许在 platform 中）。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use bili23_app::library_ops::platform_ports;
use bili23_app::{App, AppOptions, MemorySecrets};
use bili23_domain::{
    CheckScope, ContentKind, FileRole, FileState, ItemStatus, TaskId, VariantKind, VariantProfile,
};
use bili23_library::{Library, LibraryConfig, RegFile, Registration};
use tokio_util::sync::CancellationToken;

fn run(program: &str, args: &[&str]) {
    let out = Command::new(program)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{program}: {e}"));
    assert!(
        out.status.success(),
        "{program} {args:?} 失败：{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// 一个可以卸载、再挂载的卷。
struct Mount {
    /// 挂载后的根（卷内路径的起点）
    path: PathBuf,
    os: &'static str,
    backing: PathBuf,
    letter: String,
}

impl Mount {
    fn create(work: &Path) -> Self {
        let os = std::env::consts::OS;
        match os {
            "windows" => {
                let backing = work.join("backing");
                std::fs::create_dir_all(&backing).unwrap();
                let letter = ('M'..='Z')
                    .rev()
                    .map(|c| format!("{c}:"))
                    .find(|l| !Path::new(&format!("{l}\\")).exists())
                    .expect("没有空闲盘符");
                let m = Self {
                    path: PathBuf::from(format!("{letter}\\")),
                    os,
                    backing,
                    letter,
                };
                m.mount();
                m
            }
            "macos" => {
                let dmg = work.join("vol.dmg");
                run(
                    "hdiutil",
                    &[
                        "create", "-size", "2m", "-fs", "HFS+", "-volname", "B23T", "-layout",
                        "NONE",
                    ]
                    .iter()
                    .copied()
                    .chain([dmg.to_str().unwrap()])
                    .collect::<Vec<_>>(),
                );
                let m = Self {
                    path: work.join("mnt"),
                    os,
                    backing: dmg,
                    letter: String::new(),
                };
                m.mount();
                m
            }
            _ => {
                let m = Self {
                    path: work.join("mnt"),
                    os,
                    backing: PathBuf::new(),
                    letter: String::new(),
                };
                std::fs::create_dir_all(&m.path).unwrap();
                m.mount();
                m
            }
        }
    }

    fn mount(&self) {
        match self.os {
            "windows" => run("subst", &[&self.letter, self.backing.to_str().unwrap()]),
            "macos" => run(
                "hdiutil",
                &[
                    "attach",
                    self.backing.to_str().unwrap(),
                    "-nobrowse",
                    "-mountpoint",
                    self.path.to_str().unwrap(),
                ],
            ),
            _ => {
                let uid = String::from_utf8(Command::new("id").arg("-u").output().unwrap().stdout)
                    .unwrap();
                let gid = String::from_utf8(Command::new("id").arg("-g").output().unwrap().stdout)
                    .unwrap();
                let opts = format!("size=8m,uid={},gid={}", uid.trim(), gid.trim());
                run(
                    "sudo",
                    &[
                        "mount",
                        "-t",
                        "tmpfs",
                        "-o",
                        &opts,
                        "tmpfs",
                        self.path.to_str().unwrap(),
                    ],
                );
            }
        }
    }

    fn unmount(&self) {
        match self.os {
            "windows" => run("subst", &[&self.letter, "/d"]),
            "macos" => run("hdiutil", &["detach", self.path.to_str().unwrap()]),
            _ => run("sudo", &["umount", self.path.to_str().unwrap()]),
        }
    }
}

fn noop(_: u64, _: u64) {}

async fn states(lib: &Library) -> (Vec<FileState>, Vec<bool>) {
    let ch = lib
        .check(CheckScope::All, true, &CancellationToken::new(), &noop)
        .await
        .unwrap();
    let item = lib.item("bili:ugc:1:1").await.unwrap();
    let mut fs: Vec<(String, FileState)> = item.variants[0]
        .files
        .iter()
        .map(|f| (f.rel_path.clone(), f.state))
        .collect();
    fs.sort();
    (
        fs.into_iter().map(|(_, s)| s).collect(),
        ch.roots.iter().map(|(_, r)| *r).collect(),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn realfs_present_missing_changed_unreachable() {
    if std::env::var_os("BILI23_REAL_FS").is_none() {
        return;
    }
    let work = tempfile::tempdir().unwrap();
    let mount = Mount::create(work.path());
    let root = mount.path.join("lib");
    std::fs::create_dir_all(&root).unwrap();
    let a = root.join("a.mp4");
    let b = root.join("b.mp4");
    std::fs::write(&a, b"aaaa").unwrap();
    std::fs::write(&b, b"bbbb").unwrap();
    let (lib, _) = Library::open(
        &work.path().join("data").join("library.db"),
        platform_ports(),
        LibraryConfig {
            root_timeout: Duration::from_secs(3),
            ..LibraryConfig::default()
        },
    )
    .unwrap();
    lib.register(Registration {
        task_id: TaskId::from_u128(1),
        source_key: "bili:ugc:1:1".into(),
        content_kind: ContentKind::Ugc,
        title: "t".into(),
        groups: vec![],
        meta: bili23_domain::MediaMeta::default(),
        profile: VariantProfile::of_kind(VariantKind::Av),
        embedded: vec![],
        completed_at_ms: 1,
        download_root: root.clone(),
        files: vec![
            RegFile {
                path: a.clone(),
                role: FileRole::Main,
                group_key: None,
            },
            RegFile {
                path: b.clone(),
                role: FileRole::OriginalAudio,
                group_key: None,
            },
        ],
    })
    .await
    .unwrap();
    let (s, _) = states(&lib).await;
    assert_eq!(s, vec![FileState::Present, FileState::Present]);

    // 同一个卷上删除 → Missing；改内容 → Changed
    std::fs::remove_file(&b).unwrap();
    std::fs::write(&a, b"AAAA-changed").unwrap();
    let (s, _) = states(&lib).await;
    assert_eq!(s, vec![FileState::Changed, FileState::Missing]);
    let fid = lib.item("bili:ugc:1:1").await.unwrap().variants[0]
        .files
        .iter()
        .find(|f| f.rel_path == "a.mp4")
        .unwrap()
        .file_id;
    lib.accept_changed(vec![fid]).await.unwrap();

    // 卸载 → Unreachable（不是 Missing），并在 3 秒左右内得出结论
    mount.unmount();
    let t = std::time::Instant::now();
    let (s, roots) = states(&lib).await;
    assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
    assert_eq!(s, vec![FileState::Unreachable, FileState::Unreachable]);
    assert_eq!(roots, vec![false]);

    // 重新挂载 → 恢复（tmpfs 的内容不会保留：按原内容重新写入，修改时间变了但快速哈希一致）
    mount.mount();
    if !a.exists() {
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(&a, b"AAAA-changed").unwrap();
    }
    let (s, roots) = states(&lib).await;
    assert_eq!(s, vec![FileState::Present, FileState::Missing]);
    assert_eq!(roots, vec![true]);
    mount.unmount();
}

/// 审查后修复：媒体库文件夹就在用户目录（或盘符）下一层时，监听打开的是它自己。它被删掉、重建之后，
/// 要能发现并重新监听；不能一直守着已经不在的那一个。
#[tokio::test(flavor = "multi_thread")]
async fn realfs_watch_recovers_a_recreated_folder() {
    if std::env::var_os("BILI23_REAL_FS").is_none() {
        return;
    }
    let work = tempfile::tempdir().unwrap();
    let home = std::env::home_dir().unwrap();
    let holder = tempfile::Builder::new()
        .prefix("bili23-test-")
        .tempdir_in(home)
        .unwrap();
    let root = holder.path().to_path_buf();
    if !bili23_platform::volume::is_fixed_disk(&root) {
        eprintln!("用户目录不在固定磁盘上，跳过");
        return;
    }
    let app = App::start(AppOptions {
        data_dir: Some(work.path().join("data")),
        locale: "zh-CN".into(),
        secrets: Some(std::sync::Arc::new(MemorySecrets::default())),
        ..AppOptions::default()
    })
    .unwrap();
    let file = root.join("a.mp4");
    std::fs::write(&file, b"video").unwrap();
    app.library()
        .register(Registration {
            task_id: TaskId::from_u128(1),
            source_key: "bili:ugc:1:1".into(),
            content_kind: ContentKind::Ugc,
            title: "t".into(),
            groups: vec![],
            meta: bili23_domain::MediaMeta::default(),
            profile: VariantProfile::of_kind(VariantKind::Av),
            embedded: vec![],
            completed_at_ms: 1,
            download_root: root.clone(),
            files: vec![RegFile {
                path: file.clone(),
                role: FileRole::Main,
                group_key: None,
            }],
        })
        .await
        .unwrap();
    let becomes = async |want: ItemStatus, secs: u64| {
        let t = std::time::Instant::now();
        while t.elapsed() < Duration::from_secs(secs) {
            if app.library_item("bili:ugc:1:1").await.unwrap().status == want {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        false
    };
    let watcher = tokio::spawn({
        let app = app.clone();
        async move { app.library_watch().await }
    });
    tokio::time::sleep(Duration::from_millis(500)).await;

    // 文件夹还在不在每 30 秒核对一次
    std::fs::remove_dir_all(&root).unwrap();
    assert!(becomes(ItemStatus::Missing, 40).await, "删除");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(&file, b"video").unwrap();
    assert!(becomes(ItemStatus::Complete, 40).await, "重建");
    // 已经重新监听：之后的变化马上能看到
    std::fs::remove_file(&file).unwrap();
    assert!(becomes(ItemStatus::Missing, 5).await, "重新监听");
    // 两次核对之间删掉又重建的，同样换成新的
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::create_dir(&root).unwrap();
    std::fs::write(&file, b"video").unwrap();
    assert!(becomes(ItemStatus::Complete, 40).await, "马上重建");
    std::fs::remove_file(&file).unwrap();
    assert!(becomes(ItemStatus::Missing, 5).await, "再次重新监听");

    app.shutdown(Duration::from_secs(5)).await;
    watcher.await.unwrap();
}

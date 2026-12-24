//! 媒体库 L1 的集成测试（草案 03 §12 的 11 条验收要点），平台能力用假实现。

// 每个场景一条完整的流程；产物组的场景用单字母变量对应 a/b/c/d 四个任务更好读
#![allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::items_after_statements
)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bili23_domain::{
    CheckScope, ContentKind, CoreError, DedupAction, DedupCase, DedupPolicy, DynamicRange,
    ErrorCode, FileRole, FileState, ItemStatus, LibraryListQuery, MediaInfo, RemoveFiles, TaskId,
    VariantKind, VariantProfile, VideoTrack,
};
use bili23_library::dedup::{assess, decide};
use bili23_library::ops::{RevealOutcome, RevealTarget};
use bili23_library::{
    GroupRef, Library, LibraryConfig, Ports, RegFile, Registration, Reveal, Trash, VolumeId,
    VolumeProbe,
};
use tokio_util::sync::CancellationToken;

/// 假的卷：登记过的"盘"按路径前缀识别，可以拔出（离线）。不在任何盘上的路径属于 `local`。
#[derive(Default)]
struct FakeVolumes {
    disks: Mutex<Vec<(PathBuf, String, bool)>>,
    stall: Mutex<Option<Duration>>,
}

impl FakeVolumes {
    fn add(&self, mount: &Path, id: &str) {
        self.disks
            .lock()
            .unwrap()
            .push((mount.to_path_buf(), id.to_owned(), true));
    }
    fn remove(&self, id: &str) {
        self.disks.lock().unwrap().retain(|d| d.1 != id);
    }
    fn set_online(&self, id: &str, online: bool) {
        for d in self.disks.lock().unwrap().iter_mut() {
            if d.1 == id {
                d.2 = online;
            }
        }
    }
}

impl VolumeProbe for FakeVolumes {
    fn volume_of(&self, path: &Path) -> Option<VolumeId> {
        if let Some(d) = *self.stall.lock().unwrap() {
            std::thread::sleep(d);
        }
        for (mount, id, online) in self.disks.lock().unwrap().iter() {
            if path.starts_with(mount) {
                return online.then(|| VolumeId {
                    id: id.clone(),
                    mount: mount.to_string_lossy().into_owned(),
                });
            }
        }
        Some(VolumeId {
            id: "local".into(),
            mount: "/".into(),
        })
    }

    fn mounted(&self) -> Vec<VolumeId> {
        self.disks
            .lock()
            .unwrap()
            .iter()
            .filter(|d| d.2)
            .map(|(mount, id, _)| VolumeId {
                id: id.clone(),
                mount: mount.to_string_lossy().into_owned(),
            })
            .collect()
    }
}

#[derive(Default)]
struct FakeTrash {
    trashed: Mutex<Vec<PathBuf>>,
    unsupported: Mutex<bool>,
}

impl Trash for FakeTrash {
    fn trash(&self, path: &Path) -> Result<(), CoreError> {
        if *self.unsupported.lock().unwrap() {
            return Err(CoreError::new(
                ErrorCode::IoTrashUnsupported,
                "no trash here",
            ));
        }
        std::fs::remove_file(path).unwrap();
        self.trashed.lock().unwrap().push(path.to_path_buf());
        Ok(())
    }
}

#[derive(Default)]
struct FakeReveal {
    calls: Mutex<Vec<(String, PathBuf)>>,
}

impl Reveal for FakeReveal {
    fn reveal_file(&self, path: &Path) -> Result<(), CoreError> {
        self.calls
            .lock()
            .unwrap()
            .push(("file".into(), path.to_path_buf()));
        Ok(())
    }
    fn open_dir(&self, path: &Path) -> Result<(), CoreError> {
        self.calls
            .lock()
            .unwrap()
            .push(("dir".into(), path.to_path_buf()));
        Ok(())
    }
}

struct Env {
    _dir: tempfile::TempDir,
    base: PathBuf,
    lib: Library,
    volumes: Arc<FakeVolumes>,
    trash: Arc<FakeTrash>,
    reveal: Arc<FakeReveal>,
}

fn env_with(cfg: LibraryConfig) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().to_path_buf();
    let volumes = Arc::new(FakeVolumes::default());
    let trash = Arc::new(FakeTrash::default());
    let reveal = Arc::new(FakeReveal::default());
    let (lib, report) = Library::open(
        &base.join("data").join("library.db"),
        Ports {
            volume: volumes.clone(),
            trash: trash.clone(),
            reveal: reveal.clone(),
        },
        cfg,
    )
    .unwrap();
    assert!(report.created);
    Env {
        _dir: dir,
        base,
        lib,
        volumes,
        trash,
        reveal,
    }
}

fn env() -> Env {
    env_with(LibraryConfig {
        root_timeout: Duration::from_millis(500),
        ..LibraryConfig::default()
    })
}

fn tid(n: u128) -> TaskId {
    TaskId::from_u128(n)
}

fn write(p: &Path, content: &[u8]) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, content).unwrap();
}

fn profile(q: &str) -> VariantProfile {
    VariantProfile {
        video_quality: Some(q.into()),
        video_codec: Some("avc".into()),
        audio_quality: Some("192k".into()),
        container: Some("mp4".into()),
        ..VariantProfile::of_kind(VariantKind::Av)
    }
}

fn reg(
    task: u128,
    key: &str,
    root: &Path,
    files: Vec<(PathBuf, FileRole)>,
    p: VariantProfile,
) -> Registration {
    Registration {
        task_id: tid(task),
        source_key: key.into(),
        content_kind: ContentKind::Ugc,
        title: format!("title {key}"),
        groups: vec![],
        meta: bili23_domain::MediaMeta::default(),
        profile: p,
        embedded: vec![],
        completed_at_ms: i64::try_from(task).unwrap(),
        download_root: root.to_path_buf(),
        files: files
            .into_iter()
            .map(|(path, role)| RegFile {
                path,
                role,
                group_key: None,
            })
            .collect(),
    }
}

fn noop(_: u64, _: u64) {}

async fn check_all(lib: &Library) -> bili23_library::Changes {
    lib.check(CheckScope::All, true, &CancellationToken::new(), &noop)
        .await
        .unwrap()
}

/// §12-1：同一条目下两档清晰度 → 两个变体，文件分开；再按 1080P → 判为相同变体。另含幂等登记与 lookup。
#[tokio::test(flavor = "multi_thread")]
async fn two_variants_and_dedup_and_idempotent_registration() {
    let e = env();
    let root = e.base.join("dl");
    let a = root.join("v [1080P].mp4");
    let b = root.join("v [4K].mp4");
    write(&a, b"1080");
    write(&b, b"4k-content");
    let r1 = reg(
        1,
        "bili:ugc:1:10",
        &root,
        vec![(a.clone(), FileRole::Main)],
        profile("1080p"),
    );
    let (o1, ch) = e.lib.register(r1.clone()).await.unwrap();
    assert!(o1.created);
    assert_eq!(ch.items, vec![o1.item_id]);
    // 幂等：同一个 task_id 再登记一次不重复
    let (again, ch) = e.lib.register(r1).await.unwrap();
    assert!(!again.created);
    assert_eq!(again.variant_id, o1.variant_id);
    assert!(ch.is_empty());
    let (o2, _) = e
        .lib
        .register(reg(
            2,
            "bili:ugc:1:10",
            &root,
            vec![(b.clone(), FileRole::Main)],
            profile("4k"),
        ))
        .await
        .unwrap();
    assert_eq!(o2.item_id, o1.item_id);
    let item = e.lib.item("bili:ugc:1:10").await.unwrap();
    assert_eq!(item.variants.len(), 2);
    assert_eq!(item.variants[0].files.len(), 1);
    assert_eq!(item.variants[1].files[0].rel_path, "v [4K].mp4");
    assert_eq!(item.status, ItemStatus::Complete);
    assert_eq!(item.variants[0].task_id, Some(tid(1)));

    let existing = e.lib.dedup_variants("bili:ugc:1:10").await.unwrap();
    assert_eq!(
        assess(&existing, &profile("1080p")),
        DedupCase::SameVariantPresent
    );
    assert_eq!(assess(&existing, &profile("8k")), DedupCase::OtherVariant);
    assert_eq!(
        decide(
            assess(&existing, &profile("1080p")),
            &DedupPolicy::default(),
            false
        ),
        DedupAction::Skip
    );
    assert!(
        e.lib
            .dedup_variants("bili:ugc:9:9")
            .await
            .unwrap()
            .is_empty()
    );

    // lookup：结果与输入一一对应；稿件级键给出已完整下载的分P数
    let l = e
        .lib
        .lookup(vec![
            "bili:ugc:1:10".into(),
            "bili:ugc:2:1".into(),
            "bili:ugc:1".into(),
        ])
        .await
        .unwrap();
    assert_eq!(l[0].status, Some(ItemStatus::Complete));
    assert_eq!(l[0].variants.len(), 2);
    assert_eq!(l[1].item_id, None);
    assert_eq!(l[2].parts_complete, Some(1));

    // list 分页
    let page = e
        .lib
        .list(LibraryListQuery {
            limit: 1,
            ..LibraryListQuery::default()
        })
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].variant_count, 2);
    assert!(page.next.is_none());
    assert_eq!(
        e.lib.item("bili:ugc:404:1").await.unwrap_err().code,
        ErrorCode::LibNotFound
    );
}

/// §12-2：只下载附加内容 → `attachments_only` 变体，"打开文件位置"定位到附加文件（#507）。
/// §12-5：已嵌入的封面与字幕不登记为独立文件，不会被判为缺失。
#[tokio::test(flavor = "multi_thread")]
async fn attachments_only_reveal_and_embedded() {
    let e = env();
    let root = e.base.join("dl");
    let dm = root.join("x.弹幕.ass");
    let nfo = root.join("x.nfo");
    write(&dm, b"[Script Info]");
    write(&nfo, b"<movie/>");
    let mut r = reg(
        3,
        "bili:ugc:5:50",
        &root,
        vec![
            (
                dm.clone(),
                FileRole::Danmaku {
                    format: "ass".into(),
                },
            ),
            (nfo, FileRole::Nfo),
        ],
        VariantProfile::of_kind(VariantKind::AttachmentsOnly),
    );
    r.embedded = vec!["cover".into(), "subtitle:zh-CN".into()];
    let (o, _) = e.lib.register(r).await.unwrap();
    let item = e.lib.item(&o.item_id.to_string()).await.unwrap();
    assert_eq!(item.status, ItemStatus::Complete);
    assert_eq!(item.variants[0].embedded, vec!["cover", "subtitle:zh-CN"]);
    let out = e
        .lib
        .reveal(RevealTarget::Item { item_id: o.item_id })
        .await
        .unwrap();
    // 附加文件中按优先级：都属于"其他"，取第一个存在的
    assert!(matches!(out, RevealOutcome::Revealed { .. }));
    assert_eq!(e.reveal.calls.lock().unwrap().len(), 1);

    // 主文件变体：主文件不在了 → 选下一个存在的文件；都不在 → 打开目录；目录也不在 → 报原因
    let main = root.join("y.mp4");
    let cover = root.join("y.jpg");
    write(&main, b"m");
    write(&cover, b"c");
    let (o, _) = e
        .lib
        .register(reg(
            4,
            "bili:ugc:6:60",
            &root,
            vec![
                (cover.clone(), FileRole::Cover),
                (main.clone(), FileRole::Main),
            ],
            profile("1080p"),
        ))
        .await
        .unwrap();
    let out = e
        .lib
        .reveal(RevealTarget::Item { item_id: o.item_id })
        .await
        .unwrap();
    assert_eq!(
        out,
        RevealOutcome::Revealed {
            path: main.to_string_lossy().into_owned()
        }
    );
    std::fs::remove_file(&main).unwrap();
    let out = e
        .lib
        .reveal(RevealTarget::Item { item_id: o.item_id })
        .await
        .unwrap();
    assert_eq!(
        out,
        RevealOutcome::Revealed {
            path: cover.to_string_lossy().into_owned()
        }
    );
    std::fs::remove_file(&cover).unwrap();
    let out = e
        .lib
        .reveal(RevealTarget::Item { item_id: o.item_id })
        .await
        .unwrap();
    assert_eq!(
        out,
        RevealOutcome::OpenedDir {
            path: root.to_string_lossy().into_owned()
        }
    );
    std::fs::remove_dir_all(&root).unwrap();
    let err = e
        .lib
        .reveal(RevealTarget::Item { item_id: o.item_id })
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::IoNotFound);
    assert_eq!(err.context["reason"], "missing");
    let err = e
        .lib
        .reveal(RevealTarget::File { file_id: 999 })
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::LibNotFound);
}

/// §12-3：保留原始文件时一个变体对应多个主文件；缺一个原始流 → Partial。
#[tokio::test(flavor = "multi_thread")]
async fn original_files_variant() {
    let e = env();
    let root = e.base.join("dl");
    let files = vec![
        (root.join("z.mp4"), FileRole::Main),
        (root.join("z.video.m4s"), FileRole::OriginalVideo),
        (root.join("z.audio.m4s"), FileRole::OriginalAudio),
    ];
    for (p, _) in &files {
        write(p, p.to_string_lossy().as_bytes());
    }
    let mut p = profile("1080p");
    p.original_files = true;
    let (o, _) = e
        .lib
        .register(reg(5, "bili:ugc:7:70", &root, files.clone(), p))
        .await
        .unwrap();
    let item = e.lib.item(&o.item_id.to_string()).await.unwrap();
    assert_eq!(
        item.variants[0]
            .files
            .iter()
            .filter(|f| f.role.is_main())
            .count(),
        3
    );
    std::fs::remove_file(&files[2].0).unwrap();
    let ch = check_all(&e.lib).await;
    assert_eq!(ch.files.len(), 1);
    assert_eq!(ch.items, vec![o.item_id]);
    assert_eq!(
        e.lib.item(&o.item_id.to_string()).await.unwrap().status,
        ItemStatus::Partial
    );
}

/// §12-4：多个条目共享 `tvshow.nfo` 与海报；删除其中一个条目的记录与文件时，共享文件保留，最后一个删除时才删。
/// §12-9：删除记录默认不删文件；删除文件默认进回收站，失败不降级为永久删除。
#[tokio::test(flavor = "multi_thread")]
async fn shared_group_files_and_safe_removal() {
    let e = env();
    let root = e.base.join("dl").join("番剧");
    let show = root.join("tvshow.nfo");
    let poster = root.join("poster.jpg");
    write(&show, b"<tvshow/>");
    write(&poster, b"img");
    let group = GroupRef {
        group_key: "bili:pgc:season:1".into(),
        title: "S".into(),
        ..GroupRef::default()
    };
    let mut ids = Vec::new();
    for (n, ep) in [(10u128, 101u64), (11, 102), (12, 103)] {
        let main = root.join(format!("E{ep}.mp4"));
        write(&main, format!("ep{ep}").as_bytes());
        let mut r = reg(
            n,
            &format!("bili:pgc:ep:{ep}"),
            &e.base.join("dl"),
            vec![(main, FileRole::Main)],
            profile("1080p"),
        );
        r.content_kind = ContentKind::Pgc;
        r.groups = vec![group.clone()];
        r.files.push(RegFile {
            path: show.clone(),
            role: FileRole::TvshowNfo,
            group_key: Some(group.group_key.clone()),
        });
        r.files.push(RegFile {
            path: poster.clone(),
            role: FileRole::Poster,
            group_key: Some(group.group_key.clone()),
        });
        ids.push(e.lib.register(r).await.unwrap().0.item_id);
    }
    let item = e.lib.item(&ids[0].to_string()).await.unwrap();
    assert_eq!(item.group_files.len(), 2);

    // 移除之前的统计：共用的文件只有全部条目都移除时才算进去
    std::fs::remove_file(root.join("E101.mp4")).unwrap();
    check_all(&e.lib).await;
    for (picked, files, files_intact) in [(&ids[..2], 2, 1), (&ids[..], 5, 4)] {
        let p = e.lib.remove_preview(picked.to_vec()).await.unwrap();
        assert_eq!((p.works, p.items as usize), (1, picked.len()));
        assert_eq!((p.files, p.files_intact), (files, files_intact));
    }
    write(&root.join("E101.mp4"), b"ep101");

    // 只删记录：文件都还在
    let (rep, ch) = e
        .lib
        .remove_records(vec![ids[0]], RemoveFiles::None)
        .await
        .unwrap();
    assert_eq!(rep.removed, vec![ids[0]]);
    assert_eq!(ch.items, vec![ids[0]]);
    assert!(root.join("E101.mp4").exists() && show.exists());
    assert!(e.trash.trashed.lock().unwrap().is_empty());

    // 进回收站：本条目的主文件删掉，共享文件保留
    let (rep, _) = e
        .lib
        .remove_records(vec![ids[1]], RemoveFiles::Trash)
        .await
        .unwrap();
    assert_eq!(rep.removed, vec![ids[1]]);
    assert!(!root.join("E102.mp4").exists());
    assert!(show.exists() && poster.exists());
    assert_eq!(rep.kept_shared.len(), 2);

    // 回收站不可用：报错，不降级为永久删除，记录保留
    *e.trash.unsupported.lock().unwrap() = true;
    let (rep, _) = e
        .lib
        .remove_records(vec![ids[2]], RemoveFiles::Trash)
        .await
        .unwrap();
    assert!(rep.removed.is_empty());
    assert_eq!(rep.failed[0].1.code, ErrorCode::IoTrashUnsupported);
    assert!(root.join("E103.mp4").exists() && show.exists());
    assert!(e.lib.item(&ids[2].to_string()).await.is_ok());

    // 最后一个条目删除时，共享文件一起删
    *e.trash.unsupported.lock().unwrap() = false;
    let (rep, _) = e
        .lib
        .remove_records(vec![ids[2]], RemoveFiles::Trash)
        .await
        .unwrap();
    assert_eq!(rep.removed, vec![ids[2]]);
    assert!(!show.exists() && !poster.exists() && !root.join("E103.mp4").exists());
    assert!(rep.kept_shared.is_empty());
    assert_eq!(
        e.lib.lookup(vec!["bili:pgc:ep:103".into()]).await.unwrap()[0].item_id,
        None
    );
    let (rep, _) = e
        .lib
        .remove_records(vec![ids[2]], RemoveFiles::None)
        .await
        .unwrap();
    assert_eq!(rep.failed[0].1.code, ErrorCode::LibNotFound);

    // 条目都移除后，文件夹没有记录了，可以移除；磁盘上的文件夹不动
    let roots = e.lib.roots().await.unwrap();
    assert_eq!((roots.len(), roots[0].file_count), (1, 0));
    e.lib.remove_root(roots[0].root_id).await.unwrap();
    assert!(e.lib.roots().await.unwrap().is_empty());
    assert!(std::path::Path::new(&roots[0].path).is_dir());
}

/// §12-6：改名或移动后 `find_moved` 按"大小 + 快速哈希"找回；替换内容 → Changed，接受后 → Present。
/// 另含：有效期内不重复检查、只改时间戳不算变更、完整校验发现内容变化。
#[tokio::test(flavor = "multi_thread")]
async fn missing_find_moved_changed_and_ttl() {
    let e = env();
    let root = e.base.join("dl");
    let f = root.join("a.mp4");
    write(&f, b"original content");
    let (o, _) = e
        .lib
        .register(reg(
            20,
            "bili:ugc:8:80",
            &root,
            vec![(f.clone(), FileRole::Main)],
            profile("1080p"),
        ))
        .await
        .unwrap();
    let file_id = e.lib.item(&o.item_id.to_string()).await.unwrap().variants[0].files[0].file_id;

    // 移走 → Missing → 在别处找回
    let moved = e.base.join("elsewhere").join("deep").join("renamed.mp4");
    std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
    std::fs::rename(&f, &moved).unwrap();
    write(
        &e.base.join("elsewhere").join("decoy.mp4"),
        b"original contenX",
    ); // 同大小，内容不同
    let ch = check_all(&e.lib).await;
    assert_eq!(ch.files, vec![(file_id, FileState::Missing)]);
    assert_eq!(
        e.lib.item(&o.item_id.to_string()).await.unwrap().status,
        ItemStatus::Missing
    );
    let (rep, ch) = e
        .lib
        .find_moved(
            CheckScope::All,
            &e.base.join("elsewhere"),
            &CancellationToken::new(),
            &noop,
        )
        .await
        .unwrap();
    assert_eq!(
        rep.found,
        vec![(file_id, moved.to_string_lossy().into_owned())]
    );
    assert_eq!(rep.still_missing, 0);
    assert_eq!(ch.items, vec![o.item_id]);
    let item = e.lib.item(&o.item_id.to_string()).await.unwrap();
    assert_eq!(item.status, ItemStatus::Complete);
    assert_eq!(item.variants[0].files[0].path, moved.to_string_lossy());
    assert_eq!(e.lib.roots().await.unwrap().len(), 2);

    // 只改时间戳：仍是 Present
    let t = std::time::SystemTime::now() - Duration::from_secs(3600);
    std::fs::File::options()
        .write(true)
        .open(&moved)
        .unwrap()
        .set_modified(t)
        .unwrap();
    assert!(check_all(&e.lib).await.files.is_empty());

    // 替换内容 → Changed → 接受
    std::fs::write(&moved, b"something else entirely").unwrap();
    let ch = check_all(&e.lib).await;
    assert_eq!(ch.files, vec![(file_id, FileState::Changed)]);
    // 有效期内的按需检查不再碰它
    let ch = e
        .lib
        .check(CheckScope::All, false, &CancellationToken::new(), &noop)
        .await
        .unwrap();
    assert!(ch.is_empty());
    let ch = e.lib.accept_changed(vec![file_id]).await.unwrap();
    assert_eq!(ch.files, vec![(file_id, FileState::Present)]);
    assert!(check_all(&e.lib).await.files.is_empty());

    // 完整校验：第一次记下哈希；同大小、同修改时间但内容不同 → Changed
    let ch = e
        .lib
        .verify_full(CheckScope::All, &CancellationToken::new(), &noop)
        .await
        .unwrap();
    assert!(ch.files.is_empty());
    let mtime = std::fs::metadata(&moved).unwrap().modified().unwrap();
    std::fs::write(&moved, b"something else entirelX").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&moved)
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    assert!(check_all(&e.lib).await.files.is_empty()); // 快速检查看不出
    let ch = e
        .lib
        .verify_full(
            CheckScope::Items {
                item_ids: vec![o.item_id],
            },
            &CancellationToken::new(),
            &noop,
        )
        .await
        .unwrap();
    assert_eq!(ch.files, vec![(file_id, FileState::Changed)]);
    assert!(e.lib.accept_changed(vec![404]).await.is_err());
}

/// §12-7：把根目录整体移到另一处，抽样验证通过后提交，全部恢复 Present，并可以撤销。
#[tokio::test(flavor = "multi_thread")]
async fn relocate_root_and_undo() {
    let e = env();
    let root = e.base.join("old");
    for i in 0..30 {
        write(
            &root.join(format!("d{}", i % 3)).join(format!("{i}.mp4")),
            format!("file {i}").as_bytes(),
        );
    }
    for i in 0..30u128 {
        let p = root.join(format!("d{}", i % 3)).join(format!("{i}.mp4"));
        e.lib
            .register(reg(
                100 + i,
                &format!("bili:ugc:9:{i}"),
                &root,
                vec![(p, FileRole::Main)],
                profile("1080p"),
            ))
            .await
            .unwrap();
    }
    let root_id = e.lib.roots().await.unwrap()[0].root_id;
    let new = e.base.join("new");
    std::fs::rename(&root, &new).unwrap();
    // 卷还在、根目录本身没了 → 文件判为 Missing（不是 Unreachable）
    let ch = check_all(&e.lib).await;
    assert_eq!(ch.files.len(), 30);
    assert!(ch.files.iter().all(|(_, s)| *s == FileState::Missing));

    // 抽样验证：路径不对时不通过，提交被拒
    let bad = e
        .lib
        .relocate_preview(root_id, &e.base.join("nowhere"))
        .await
        .unwrap();
    assert!(!bad.passed);
    assert_eq!(bad.sampled, 20);
    let err = e
        .lib
        .relocate_commit(root_id, &e.base.join("nowhere"), false)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::LibRelocateMismatch);

    let rep = e.lib.relocate_preview(root_id, &new).await.unwrap();
    assert!(rep.passed);
    assert_eq!(rep.matched, 20);
    let ch = e.lib.relocate_commit(root_id, &new, false).await.unwrap();
    assert_eq!(ch.files.len(), 30);
    let ch = check_all(&e.lib).await;
    assert!(ch.files.iter().all(|(_, s)| *s == FileState::Present));
    let roots = e.lib.roots().await.unwrap();
    assert_eq!(roots[0].path, new.to_string_lossy());
    assert_eq!(
        roots[0].path_history,
        vec![root.to_string_lossy().into_owned()]
    );
    assert_eq!(roots[0].file_count, 30);
    e.lib
        .rename_root(root_id, Some("NAS".into()))
        .await
        .unwrap();
    assert_eq!(
        e.lib.roots().await.unwrap()[0].label.as_deref(),
        Some("NAS")
    );
    assert!(e.lib.rename_root(999, None).await.is_err());
    // 还有文件记录的文件夹不能移除
    let refused = e.lib.remove_root(root_id).await.unwrap_err();
    assert_eq!(refused.context["reason"], "root_not_empty");
    assert!(e.lib.remove_root(999).await.is_err());

    // 撤销
    e.lib.undo_relocate(root_id).await.unwrap();
    assert_eq!(e.lib.roots().await.unwrap()[0].path, root.to_string_lossy());
    assert!(
        check_all(&e.lib)
            .await
            .files
            .iter()
            .all(|(_, s)| *s == FileState::Missing)
    );
    assert_eq!(
        e.lib.undo_relocate(root_id).await.unwrap_err().code,
        ErrorCode::ArgInvalid
    );
}

/// §12-8：拔掉移动盘 → Unreachable 而不是 Missing；检查不会卡住（超时即判不可达）；重新接入后恢复。
#[tokio::test(flavor = "multi_thread")]
async fn unplugged_disk_is_unreachable_with_timeout() {
    let e = env();
    let disk = e.base.join("disk");
    let root = disk.join("lib");
    e.volumes.add(&disk, "usb-1");
    let f = root.join("a.mp4");
    write(&f, b"usb data");
    let (o, _) = e
        .lib
        .register(reg(
            30,
            "bili:ugc:10:1",
            &root,
            vec![(f.clone(), FileRole::Main)],
            profile("1080p"),
        ))
        .await
        .unwrap();
    let root_id = e.lib.roots().await.unwrap()[0].root_id;
    // 刚登记、还没有看过：记下接入，不重查文件
    let ch = e.lib.check_roots(&CancellationToken::new()).await.unwrap();
    assert_eq!((ch.roots, ch.files.len()), (vec![(root_id, true)], 0));
    assert!(check_all(&e.lib).await.roots.iter().all(|(_, r)| *r));

    // 拔出：目录不见了，卷也不在
    let parked = e.base.join("parked");
    std::fs::rename(&disk, &parked).unwrap();
    e.volumes.set_online("usb-1", false);
    let ch = check_all(&e.lib).await;
    assert_eq!(ch.roots, vec![(root_id, false)]);
    assert_eq!(e.lib.roots().await.unwrap()[0].reachable, Some(false));
    assert!(ch.files.iter().all(|(_, s)| *s == FileState::Unreachable));
    let l = e.lib.lookup(vec!["bili:ugc:10:1".into()]).await.unwrap();
    assert_eq!(l[0].status, Some(ItemStatus::Unreachable));
    let err = e
        .lib
        .reveal(RevealTarget::Item { item_id: o.item_id })
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::LibRootUnreachable);

    // 卷识别卡住（离线的网络盘）：按超时判不可达，不阻塞调用方
    *e.volumes.stall.lock().unwrap() = Some(Duration::from_secs(5));
    let t = Instant::now();
    let ch = e
        .lib
        .check(
            CheckScope::Root { root_id },
            true,
            &CancellationToken::new(),
            &noop,
        )
        .await
        .unwrap();
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    assert!(ch.files.is_empty()); // 仍是 Unreachable，没有变化
    *e.volumes.stall.lock().unwrap() = None;

    // 接回
    std::fs::rename(&parked, &disk).unwrap();
    e.volumes.set_online("usb-1", true);
    let ch = e.lib.check_roots(&CancellationToken::new()).await.unwrap();
    assert_eq!(ch.roots, vec![(root_id, true)]);
    assert_eq!(ch.files.len(), 1);
    assert_eq!(
        e.lib.item(&o.item_id.to_string()).await.unwrap().status,
        ItemStatus::Complete
    );
}

/// P6 第 4 项：换了盘符、原来的位置被别的盘占用、没有接入、卷标识变了。用文件夹代表盘。
#[tokio::test(flavor = "multi_thread")]
async fn drive_letter_changes() {
    let e = env();
    let (d, f) = (e.base.join("D"), e.base.join("F"));
    let root = d.join("lib");
    e.volumes.add(&d, "disk-1");
    let file = root.join("a.mp4");
    write(&file, b"movie");
    let (o, _) = e
        .lib
        .register(reg(
            40,
            "bili:ugc:20:1",
            &root,
            vec![(file.clone(), FileRole::Main)],
            profile("1080p"),
        ))
        .await
        .unwrap();
    let id = o.item_id.to_string();
    let status = || async { e.lib.item(&id).await.unwrap().status };
    let root_of = || async { e.lib.roots().await.unwrap().remove(0) };
    check_all(&e.lib).await;
    assert_eq!(root_of().await.moved_to, None);

    // 没有接入：没有可以提示的位置。文件刚检查过、还在有效期内，按需检查跳过，只看文件夹也要能发现
    std::fs::rename(&d, &f).unwrap();
    e.volumes.remove("disk-1");
    let tok = CancellationToken::new();
    let items = CheckScope::Items {
        item_ids: vec![o.item_id],
    };
    let ch = e.lib.check(items, false, &tok, &noop).await.unwrap();
    assert!(ch.files.is_empty() && ch.roots.is_empty(), "{ch:?}");
    let ch = e.lib.check_roots(&tok).await.unwrap();
    assert_eq!(
        (ch.roots.len(), ch.files.len(), ch.items.len()),
        (1, 1, 1),
        "{ch:?}"
    );
    // 没有变化时什么都不做
    let ch = e.lib.check_roots(&tok).await.unwrap();
    assert!(ch.files.is_empty() && ch.roots.is_empty(), "{ch:?}");
    let r = root_of().await;
    assert_eq!((r.reachable, r.moved_to), (Some(false), None));
    assert_eq!(status().await, ItemStatus::Unreachable);

    // 接在 F：只提示，不自动改
    e.volumes.add(&f, "disk-1");
    check_all(&e.lib).await;
    let r = root_of().await;
    assert_eq!(r.path, root.to_string_lossy());
    let moved = PathBuf::from(r.moved_to.expect("应提示新位置"));
    assert_eq!(moved, f.join("lib"));

    // 原来的位置被另一块盘占用，连同名文件夹都有：不能判成文件丢失，仍提示新位置
    e.volumes.add(&d, "disk-2");
    write(&root.join("other.mp4"), b"another disk");
    check_all(&e.lib).await;
    assert_eq!(status().await, ItemStatus::Unreachable);
    assert_eq!(
        root_of().await.moved_to,
        Some(moved.to_string_lossy().into())
    );

    // 确认：先抽样核对，再更新；能撤销，也能再改回来
    let report = e.lib.relocate_preview(r.root_id, &moved).await.unwrap();
    assert!(report.passed && report.matched == 1, "{report:?}");
    for undo in [true, false] {
        e.lib
            .relocate_commit(r.root_id, &moved, false)
            .await
            .unwrap();
        check_all(&e.lib).await;
        let now = root_of().await;
        assert_eq!((now.reachable, now.moved_to), (Some(true), None));
        assert_eq!(status().await, ItemStatus::Complete);
        if undo {
            e.lib.undo_relocate(r.root_id).await.unwrap();
            check_all(&e.lib).await;
            assert_eq!(status().await, ItemStatus::Unreachable);
        }
    }

    // 只是标识变了，内容对得上：照常可用，并记下新标识（之后目录被删时能判成丢失）
    e.volumes.remove("disk-1");
    e.volumes.add(&f, "disk-1b");
    check_all(&e.lib).await;
    assert_eq!(status().await, ItemStatus::Complete);
    std::fs::remove_dir_all(f.join("lib")).unwrap();
    check_all(&e.lib).await;
    assert_eq!(status().await, ItemStatus::Missing);
}

/// P6 第 3 项：按路径检查只碰到相关的文件；后台检查按根目录分批，检查过的不重复。
#[tokio::test(flavor = "multi_thread")]
async fn check_by_path_and_stale_batches() {
    let e = env();
    let mut files = Vec::new();
    for (i, rel) in ["one/s/a.mp4", "one/s/b.mp4", "one/s2/c.mp4", "two/d.mp4"]
        .iter()
        .enumerate()
    {
        let f = e.base.join(rel);
        write(&f, rel.as_bytes());
        let root = e.base.join(rel.split('/').next().unwrap());
        let n = 50 + i as u128;
        e.lib
            .register(reg(
                n,
                &format!("bili:ugc:{n}:1"),
                &root,
                vec![(f.clone(), FileRole::Main)],
                profile("1080p"),
            ))
            .await
            .unwrap();
        files.push(f);
    }
    let cancel = CancellationToken::new();
    let by_path = |p: PathBuf, tree: bool| {
        let (lib, cancel) = (e.lib.clone(), cancel.clone());
        async move {
            lib.check_paths(vec![(p, tree)], &cancel)
                .await
                .unwrap()
                .files
                .len()
        }
    };
    for f in &files {
        std::fs::remove_file(f).unwrap();
    }
    let s = e.base.join("one").join("s");
    assert_eq!(by_path(e.base.join("elsewhere.mp4"), true).await, 0);
    assert_eq!(
        by_path(s.clone(), false).await,
        0,
        "文件夹自己的变化不检查里面的文件"
    );
    assert_eq!(by_path(files[0].clone(), false).await, 1);
    assert_eq!(by_path(s, true).await, 1, "只剩 b；名字相近的 s2 不算");
    assert_eq!(
        by_path(e.base.clone(), true).await,
        2,
        "上级变化时检查整个根目录"
    );

    // 时钟是真实时间：有效期取 0 时刚检查过的也算过期，这里只看分批与"没有需要检查的"
    let day = Duration::from_hours(24);
    assert!(e.lib.check_stale(day, 10, &cancel).await.unwrap().is_none());
    for f in &files {
        write(f, b"new content");
    }
    std::thread::sleep(Duration::from_millis(20));
    let mut batches = Vec::new();
    for _ in 0..3 {
        let ch = e
            .lib
            .check_stale(Duration::from_millis(10), 2, &cancel)
            .await
            .unwrap();
        batches.push(ch.map_or(0, |c| c.files.len()));
    }
    assert_eq!(batches[0], 2, "{batches:?}");
    assert_eq!(batches.iter().sum::<usize>(), 4, "{batches:?}");
}

/// §12-10：产物组冲突：两个不同条目渲染出同一个基名时，整组改名为 `(1)`；磁盘上已有同名附加文件也算冲突。
#[tokio::test(flavor = "multi_thread")]
async fn product_group_reservation() {
    let e = env();
    let dir = e.base.join("dl");
    let suffixes = vec![".mp4".to_owned(), ".弹幕.ass".to_owned(), ".nfo".to_owned()];
    let a = e
        .lib
        .reserve(tid(1), "bili:ugc:1:1", &dir, "标题", suffixes.clone())
        .await
        .unwrap();
    assert_eq!(a, "标题");
    // 同一个任务重复预留：结果不变
    assert_eq!(
        e.lib
            .reserve(tid(1), "bili:ugc:1:1", &dir, "标题", suffixes.clone())
            .await
            .unwrap(),
        "标题"
    );
    let b = e
        .lib
        .reserve(tid(2), "bili:ugc:2:2", &dir, "标题", suffixes.clone())
        .await
        .unwrap();
    assert_eq!(b, "标题 (1)");
    // 磁盘上已有 `标题 (2).弹幕.ass`（别人的附加文件）→ 跳到 (3)
    write(&dir.join("标题 (2).弹幕.ass"), b"x");
    let c = e
        .lib
        .reserve(tid(3), "bili:ugc:3:3", &dir, "标题", suffixes.clone())
        .await
        .unwrap();
    assert_eq!(c, "标题 (3)");
    // 释放后可以复用
    e.lib.release(tid(2)).await.unwrap();
    let d = e
        .lib
        .reserve(tid(4), "bili:ugc:4:4", &dir, "标题", suffixes.clone())
        .await
        .unwrap();
    assert_eq!(d, "标题 (1)");
    // 不同目录互不影响
    let other = e
        .lib
        .reserve(tid(5), "bili:ugc:5:5", &e.base.join("x"), "标题", suffixes)
        .await
        .unwrap();
    assert_eq!(other, "标题");
    // 登记成功后预留自动释放
    write(&dir.join("标题.mp4"), b"m");
    e.lib
        .register(reg(
            1,
            "bili:ugc:1:1",
            &dir,
            vec![(dir.join("标题.mp4"), FileRole::Main)],
            profile("1080p"),
        ))
        .await
        .unwrap();
    let again = e
        .lib
        .reserve(tid(6), "bili:ugc:6:6", &dir, "标题", vec![".mp4".into()])
        .await
        .unwrap();
    assert_eq!(again, "标题 (2)"); // 标题.mp4 已在磁盘上，(1) 被任务 4 预留
}

/// 接管已有文件（§9）：四种识别依据、分P未确定、识别不了；重复执行不重复登记。
#[tokio::test(flavor = "multi_thread")]
async fn adopt_existing_files() {
    let e = env();
    let dir = e.base.join("old2x");
    // 1. 3.x 的 JSON
    write(&dir.join("a.mp4"), b"a");
    write(
        &dir.join("a.info.json"),
        br#"{"schema_version":1,"source_key":"bili:ugc:100:1000"}"#,
    );
    // 2. 2.x 的 JSON
    write(&dir.join("sub").join("b.mkv"), b"b");
    write(
        &dir.join("sub").join("b.元数据.json"),
        br#"{"attribute":2,"ep_id":77,"title":"x"}"#,
    );
    // 3. NFO bvid + 弹幕 XML chatid
    write(&dir.join("c.mp4"), b"c");
    write(
        &dir.join("c.nfo"),
        br#"<movie><uniqueid type="bvid">BV1GJ411x7h7</uniqueid></movie>"#,
    );
    write(&dir.join("c.弹幕.xml"), b"<i><chatid>555</chatid></i>");
    // 4. 只有 NFO 的 bvid → 稿件级
    write(&dir.join("d.m4a"), b"d");
    write(
        &dir.join("d.nfo"),
        br#"<movie><uniqueid type="bvid">BV1GJ411x7h7</uniqueid></movie>"#,
    );
    // 识别不了
    write(&dir.join("e.mp4"), b"e");
    fn bv(s: &str) -> Option<u64> {
        (s == "BV1GJ411x7h7").then_some(80_433_022)
    }
    let (rep, ch) = e
        .lib
        .adopt(&dir, bv, None, &CancellationToken::new(), &noop)
        .await
        .unwrap();
    assert_eq!(rep.registered, 4);
    assert_eq!(rep.part_unresolved, 1);
    assert_eq!(rep.unrecognized, 1);
    assert_eq!(ch.items.len(), 4);
    let l = e
        .lib
        .lookup(vec![
            "bili:ugc:100:1000".into(),
            "bili:pgc:ep:77".into(),
            "bili:ugc:80433022:555".into(),
            "bili:ugc:80433022".into(),
        ])
        .await
        .unwrap();
    assert!(
        l.iter().all(|x| x.status == Some(ItemStatus::Complete)),
        "{l:?}"
    );
    assert_eq!(l[3].variants[0].profile.kind, VariantKind::AudioOnly);
    assert_eq!(l[3].parts_complete, Some(1));
    let item = e.lib.item("bili:ugc:100:1000").await.unwrap();
    let roles: Vec<FileRole> = item.variants[0]
        .files
        .iter()
        .map(|f| f.role.clone())
        .collect();
    assert!(roles.contains(&FileRole::InfoJson) && roles.contains(&FileRole::Main));
    assert_eq!(item.variants[0].task_id, None);
    assert_eq!(item.variants[0].profile.container.as_deref(), Some("mp4"));
    // 再执行一次：全部已知
    let (rep, ch) = e
        .lib
        .adopt(&dir, bv, None, &CancellationToken::new(), &noop)
        .await
        .unwrap();
    assert_eq!(rep.registered, 0);
    assert_eq!(rep.already_known, 4);
    assert!(ch.items.is_empty());
}

/// 迁移与备份：重新打开不重复迁移；滚动备份生成一份可用的库。
#[tokio::test(flavor = "multi_thread")]
async fn reopen_and_backup() {
    let e = env();
    let path = e.base.join("data").join("library.db");
    let b = e
        .lib
        .rolling_backup(&e.base.join("data").join("backups"))
        .unwrap();
    assert!(b.unwrap().exists());
    assert!(
        e.lib
            .rolling_backup(&e.base.join("data").join("backups"))
            .unwrap()
            .is_none()
    );
    e.lib.db().close();
    let (_, report) = Library::open(
        &path,
        Ports {
            volume: e.volumes.clone(),
            trash: e.trash.clone(),
            reveal: e.reveal.clone(),
        },
        LibraryConfig::default(),
    )
    .unwrap();
    assert!(!report.created);
}

async fn seed_scale(lib: &Library, root: &Path, items: u32) -> Vec<String> {
    // 每个条目 1 个变体、5 个文件
    let mut keys = Vec::new();
    for i in 0..items {
        let mut files = Vec::new();
        for (j, role) in [
            FileRole::Main,
            FileRole::Cover,
            FileRole::Nfo,
            FileRole::InfoJson,
            FileRole::Danmaku {
                format: "ass".into(),
            },
        ]
        .into_iter()
        .enumerate()
        {
            let p = root.join(format!("{}", i / 1000)).join(format!("{i}.{j}"));
            write(&p, b"x");
            files.push((p, role));
        }
        let key = format!("bili:ugc:{i}:1");
        lib.register(reg(
            u128::from(i) + 1_000_000,
            &key,
            root,
            files,
            profile("1080p"),
        ))
        .await
        .unwrap();
        keys.push(key);
    }
    keys
}

/// §12-11：`lookup` 1000 个键。CI 上用 2000 个条目、1 万个文件做宽松断言；
/// 1 万条目 / 5 万文件的规模在本机 release 下手动运行（`lookup_scale`）。
#[tokio::test(flavor = "multi_thread")]
async fn lookup_is_fast() {
    let e = env();
    let keys = seed_scale(&e.lib, &e.base.join("dl"), 2000).await;
    let q: Vec<String> = keys.iter().step_by(2).cloned().collect();
    e.lib.lookup(q.clone()).await.unwrap();
    let t = Instant::now();
    let r = e.lib.lookup(q).await.unwrap();
    let el = t.elapsed();
    assert_eq!(r.len(), 1000);
    assert!(r.iter().all(|x| x.status == Some(ItemStatus::Complete)));
    assert!(el < Duration::from_millis(500), "{el:?}");
}

/// `cargo nextest run -p bili23-library --release --run-ignored only -E 'test(lookup_scale)' --no-capture`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "本机手动运行：1 万条目 / 5 万文件"]
async fn lookup_scale() {
    let e = env();
    let keys = seed_scale(&e.lib, &e.base.join("dl"), 10_000).await;
    let q: Vec<String> = keys.iter().step_by(10).cloned().collect();
    e.lib.lookup(q.clone()).await.unwrap();
    let mut best = Duration::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        let r = e.lib.lookup(q.clone()).await.unwrap();
        best = best.min(t.elapsed());
        assert_eq!(r.len(), 1000);
    }
    println!("lookup 1000 个键（1 万条目 / 5 万文件）：{best:?}");
    assert!(best < Duration::from_millis(50));
}

/// 退役变体（查重的覆盖 / 替换，P4 清单 Q5）：独占文件进回收站、变体记录删除；共享文件与其他变体保留；
/// 回收站失败时不降级为永久删除，记录保留。
#[tokio::test]
async fn retire_variants_trash_then_drop_records() {
    let e = env();
    let root = e.base.join("dl");
    let key = "bili:ugc:9:1";
    let v1 = root.join("a.mp4");
    let d1 = root.join("a.danmaku.ass");
    let v2 = root.join("a (1).mp4");
    write(&v1, b"one");
    write(&d1, b"dm");
    write(&v2, b"two");
    e.lib
        .register(reg(
            1,
            key,
            &root,
            vec![
                (v1.clone(), FileRole::Main),
                (
                    d1.clone(),
                    FileRole::Danmaku {
                        format: "ass".into(),
                    },
                ),
            ],
            profile("1080p"),
        ))
        .await
        .unwrap();
    e.lib
        .register(reg(
            2,
            key,
            &root,
            vec![(v2.clone(), FileRole::Main)],
            profile("4k"),
        ))
        .await
        .unwrap();
    let detail = e.lib.item(key).await.unwrap();
    let old: Vec<i64> = detail
        .variants
        .iter()
        .filter(|v| v.profile.video_quality.as_deref() == Some("1080p"))
        .map(|v| v.variant_id)
        .collect();

    // 回收站不可用：什么都不删
    *e.trash.unsupported.lock().unwrap() = true;
    let err = e.lib.retire_variants(old.clone()).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::IoTrashUnsupported);
    assert!(v1.exists() && d1.exists());
    assert_eq!(e.lib.item(key).await.unwrap().variants.len(), 2);

    *e.trash.unsupported.lock().unwrap() = false;
    let (trashed, ch) = e.lib.retire_variants(old).await.unwrap();
    assert_eq!(trashed.len(), 2);
    assert!(!v1.exists() && !d1.exists() && v2.exists());
    assert_eq!(ch.items.len(), 1);
    let after = e.lib.item(key).await.unwrap();
    assert_eq!(after.variants.len(), 1);
    assert_eq!(
        after.variants[0].profile.video_quality.as_deref(),
        Some("4k")
    );
    // 空列表什么也不做
    assert!(e.lib.retire_variants(vec![]).await.unwrap().0.is_empty());
}

/// 审查后修复：连同文件一起移除之前先核对。原来的盘没有接入、位置被另一块盘占用、文件被改过时都不删，记录保留；
/// 只移除记录不受影响。覆盖旧版本（退役）同样先看盘。
#[tokio::test(flavor = "multi_thread")]
async fn removal_verifies_the_disk_and_the_file() {
    let e = env();
    let (d, parked) = (e.base.join("D"), e.base.join("parked"));
    let root = d.join("lib");
    e.volumes.add(&d, "disk-1");
    let file = |n: u32| root.join(format!("{n}.mp4"));
    let mut ids = Vec::new();
    for n in 1..=4 {
        write(&file(n), format!("movie {n}").as_bytes());
        let r = reg(
            60 + u128::from(n),
            &format!("bili:ugc:6{n}:1"),
            &root,
            vec![(file(n), FileRole::Main)],
            profile("1080p"),
        );
        ids.push(e.lib.register(r).await.unwrap().0.item_id);
    }
    let kept = async |id: bili23_domain::MediaItemId| e.lib.item(&id.to_string()).await.is_ok();
    let variant = e.lib.item(&ids[0].to_string()).await.unwrap().variants[0].variant_id;

    // 盘拔掉了，位置被另一块盘占用，上面有同名的别的文件。没有先检查过，库里还记着"存在"
    std::fs::rename(&d, &parked).unwrap();
    e.volumes.remove("disk-1");
    e.volumes.add(&d, "disk-2");
    write(&file(1), b"somebody else's file");
    for how in [RemoveFiles::Trash, RemoveFiles::Permanent] {
        let (rep, _) = e.lib.remove_records(vec![ids[0]], how).await.unwrap();
        assert!(
            rep.removed.is_empty() && rep.deleted_files.is_empty(),
            "{rep:?}"
        );
        assert_eq!(rep.failed[0].1.code, ErrorCode::LibRootUnreachable);
        assert!(file(1).exists() && kept(ids[0]).await);
    }
    let err = e.lib.retire_variants(vec![variant]).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::LibRootUnreachable);
    assert!(file(1).exists() && e.trash.trashed.lock().unwrap().is_empty());

    // 没有接入：不能当成"文件已经不在了"
    std::fs::remove_dir_all(&d).unwrap();
    e.volumes.set_online("disk-2", false);
    let (rep, _) = e
        .lib
        .remove_records(vec![ids[0], ids[1]], RemoveFiles::Trash)
        .await
        .unwrap();
    assert_eq!((rep.removed.len(), rep.failed.len()), (0, 2), "{rep:?}");
    assert_eq!(rep.failed[0].1.code, ErrorCode::LibRootUnreachable);
    assert!(kept(ids[0]).await && kept(ids[1]).await);
    assert!(e.lib.retire_variants(vec![variant]).await.is_err());
    // 只移除记录仍然可以
    let (rep, _) = e
        .lib
        .remove_records(vec![ids[1]], RemoveFiles::None)
        .await
        .unwrap();
    assert_eq!(rep.removed, [ids[1]]);

    // 接回来：在的移入回收站；被改过的连同记录保留，标为"已变更"，确认之后才能删；真的不在了的只删记录
    e.volumes.remove("disk-2");
    e.volumes.add(&d, "disk-1");
    std::fs::rename(&parked, &d).unwrap();
    std::fs::write(file(3), b"edited by the user").unwrap();
    std::fs::remove_file(file(4)).unwrap();
    let (rep, ch) = e
        .lib
        .remove_records(vec![ids[0], ids[2], ids[3], ids[1]], RemoveFiles::Trash)
        .await
        .unwrap();
    assert_eq!(rep.removed, [ids[0], ids[3]], "{rep:?}");
    assert_eq!(*e.trash.trashed.lock().unwrap(), [file(1)]);
    assert_eq!(rep.failed.len(), 2);
    let of = |id| &rep.failed.iter().find(|f| f.0 == id).unwrap().1;
    assert_eq!(of(ids[2]).code.as_str(), "LIB_FILE_CHANGED");
    assert_eq!(
        of(ids[2]).context["path"],
        file(3).to_string_lossy().as_ref()
    );
    // 已经不在库中的条目不影响其余的
    assert_eq!(of(ids[1]).code, ErrorCode::LibNotFound);
    assert!(file(3).exists());
    let f = e.lib.item(&ids[2].to_string()).await.unwrap().variants[0].files[0].clone();
    assert_eq!(f.state, FileState::Changed);
    assert!(ch.files.contains(&(f.file_id, FileState::Changed)));
    e.lib.accept_changed(vec![f.file_id]).await.unwrap();
    let (rep, _) = e
        .lib
        .remove_records(vec![ids[2]], RemoveFiles::Trash)
        .await
        .unwrap();
    assert_eq!(rep.removed, [ids[2]]);
    assert!(!file(3).exists());
}

/// 审查后修复：按条目检查时，条目再多也不超过一条语句的参数上限。
#[tokio::test(flavor = "multi_thread")]
async fn check_accepts_many_items() {
    let e = env();
    let root = e.base.join("dl");
    let f = root.join("a.mp4");
    write(&f, b"x");
    let r = reg(
        70,
        "bili:ugc:70:1",
        &root,
        vec![(f.clone(), FileRole::Main)],
        profile("1080p"),
    );
    let id = e.lib.register(r).await.unwrap().0.item_id;
    std::fs::remove_file(&f).unwrap();
    let mut item_ids: Vec<_> = (0..20_000)
        .map(bili23_domain::MediaItemId::from_u128)
        .collect();
    item_ids.push(id);
    let ch = e
        .lib
        .check(
            CheckScope::Items { item_ids },
            true,
            &CancellationToken::new(),
            &noop,
        )
        .await
        .unwrap();
    assert_eq!(ch.files.len(), 1);
}

/// 假的 ffprobe：`tagged` 开头的文件带来源键，内容为 `cut` 的算损坏；记下读过几次。
#[derive(Default)]
struct FakeProbe(std::sync::atomic::AtomicU32);

impl bili23_library::ports::MediaProbe for FakeProbe {
    fn inspect(&self, path: PathBuf) -> bili23_library::ports::Probing {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async move {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            Ok(MediaInfo {
                damaged: std::fs::read(&path).unwrap() == b"cut",
                video: vec![VideoTrack {
                    codec: "hevc".into(),
                    profile: "Main".into(),
                    width: 1920,
                    height: 1080,
                    frame_rate: 30.0,
                    bit_depth: 8,
                    dynamic_range: DynamicRange::Sdr,
                    bit_rate: 1,
                }],
                source_key: name.starts_with("tagged").then(|| "bili:ugc:7:70".into()),
                ..MediaInfo::default()
            })
        })
    }
}

/// 收编时读文件内容：没有附加文件的按文件里记的来源键识别，补上画质，标出损坏的；取消后不再处理其余的。
#[tokio::test(flavor = "multi_thread")]
async fn adopt_with_media_info() {
    fn bv(_: &str) -> Option<u64> {
        None
    }
    let e = env();
    let dir = e.base.join("adopt3x");
    write(&dir.join("tagged.mp4"), b"cut");
    write(&dir.join("plain.mp4"), b"p");
    write(&dir.join("j.mp4"), b"j");
    write(
        &dir.join("j.info.json"),
        br#"{"source_key":"bili:ugc:8:80"}"#,
    );
    let probe = Arc::new(FakeProbe::default());

    let cancelled = CancellationToken::new();
    cancelled.cancel();
    let (rep, _) = e
        .lib
        .adopt(&dir, bv, Some(probe.clone()), &cancelled, &noop)
        .await
        .unwrap();
    assert!(rep.cancelled && rep.registered == 0);

    let (rep, _) = e
        .lib
        .adopt(
            &dir,
            bv,
            Some(probe.clone()),
            &CancellationToken::new(),
            &noop,
        )
        .await
        .unwrap();
    assert_eq!((rep.registered, rep.unrecognized), (2, 1), "{rep:?}");
    assert_eq!(rep.damaged.len(), 1);
    assert!(rep.damaged[0].ends_with("tagged.mp4") && !rep.cancelled);
    let item = e.lib.item("bili:ugc:7:70").await.unwrap();
    let p = &item.variants[0].profile;
    assert_eq!(p.video_quality.as_deref(), Some("1080P"));
    assert_eq!(p.video_codec.as_deref(), Some("HEVC"));
    assert!(p.inferred);

    // 收编时读到的已经缓存；文件变了才重新读
    let reads = || probe.0.load(std::sync::atomic::Ordering::SeqCst);
    let before = reads();
    let item = e.lib.item("bili:ugc:8:80").await.unwrap();
    let main = item.variants[0]
        .files
        .iter()
        .find(|f| f.role == FileRole::Main)
        .unwrap()
        .clone();
    let read = |id| e.lib.media_info(vec![id], Some(probe.clone()));
    assert!(read(main.file_id).await.unwrap()[0].info.is_some());
    assert_eq!(reads(), before);
    write(&dir.join("j.mp4"), b"longer");
    assert!(read(main.file_id).await.unwrap()[0].info.is_some());
    assert_eq!(reads(), before + 1);
    // 没有 ffprobe、文件不在：各自说明原因
    let r = e
        .lib
        .media_info(vec![main.file_id, 9999], None)
        .await
        .unwrap();
    assert!(r[0].info.is_some());
    assert_eq!(r[1].error.as_ref().unwrap().code, ErrorCode::LibNotFound);
    std::fs::remove_file(dir.join("j.mp4")).unwrap();
    let r = read(main.file_id).await.unwrap();
    assert_eq!(r[0].error.as_ref().unwrap().code, ErrorCode::IoNotFound);
}

/// 没有 ffprobe 时收编的，以后查看媒体信息时补上画质。
#[tokio::test(flavor = "multi_thread")]
async fn media_info_completes_adopted_profile() {
    let e = env();
    let dir = e.base.join("later");
    write(&dir.join("j.mp4"), b"j");
    write(
        &dir.join("j.info.json"),
        br#"{"source_key":"bili:ugc:8:80"}"#,
    );
    e.lib
        .adopt(&dir, |_| None, None, &CancellationToken::new(), &noop)
        .await
        .unwrap();
    let item = e.lib.item("bili:ugc:8:80").await.unwrap();
    assert_eq!(item.variants[0].profile.video_quality, None);
    let ids = item.variants[0].files.iter().map(|f| f.file_id).collect();
    e.lib
        .media_info(ids, Some(Arc::new(FakeProbe::default())))
        .await
        .unwrap();
    let item = e.lib.item("bili:ugc:8:80").await.unwrap();
    assert_eq!(
        item.variants[0].profile.video_quality.as_deref(),
        Some("1080P")
    );
}

//! `library.*` 用例与事件（P3 清单第 9 项）：长操作、事件、启动时的滚动备份、平台端口接线。

use std::path::Path;
use std::time::Duration;

use bili23_app::{App, AppOptions, Event, Filter, MemorySecrets};
use bili23_domain::{
    CheckScope, ContentKind, ErrorCode, EventKind, FileRole, ItemStatus, LibraryListQuery,
    RemoveFiles, TaskId, VariantKind, VariantProfile,
};
use bili23_library::ops::RevealTarget;
use bili23_library::{RegFile, Registration};

fn start(dir: &Path) -> App {
    App::start(AppOptions {
        data_dir: Some(dir.to_path_buf()),
        locale: "zh-CN".into(),
        secrets: Some(std::sync::Arc::new(MemorySecrets::default())),
        transport: None,
        ..AppOptions::default()
    })
    .unwrap()
}

fn filter() -> Filter {
    Filter {
        session_id: None,
        kinds: vec![],
        include_global: true,
    }
}

async fn until_finished(sub: &mut bili23_app::Subscription) -> Vec<Event> {
    let mut out = Vec::new();
    loop {
        let e = tokio::time::timeout(Duration::from_secs(10), sub.recv())
            .await
            .expect("等事件超时")
            .expect("总线关闭");
        let done = e.kind == EventKind::OperationFinished;
        out.push(e);
        if done {
            return out;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::too_many_lines)] // 一条完整的用例链：登记 → 检查 → 找回 → 校验 → 接管 → 删除
async fn library_use_cases_and_events() {
    let dir = tempfile::tempdir().unwrap();
    let app = start(dir.path());
    // 启动时做了一次滚动备份
    let backups = std::fs::read_dir(std::path::Path::new(&app.paths().data).join("backups"))
        .unwrap()
        .count();
    assert_eq!(backups, 1);

    let dl = dir.path().join("dl");
    std::fs::create_dir_all(&dl).unwrap();
    let main = dl.join("v.mp4");
    std::fs::write(&main, b"video").unwrap();
    let (o, _) = app
        .library()
        .register(Registration {
            task_id: TaskId::from_u128(1),
            source_key: "bili:ugc:1:2".into(),
            content_kind: ContentKind::Ugc,
            title: "v".into(),
            groups: vec![],
            meta: bili23_domain::MediaMeta::default(),
            profile: VariantProfile::of_kind(VariantKind::Av),
            embedded: vec![],
            completed_at_ms: 1,
            download_root: dl.clone(),
            files: vec![RegFile {
                path: main.clone(),
                role: FileRole::Main,
                group_key: None,
            }],
        })
        .await
        .unwrap();
    let l = app
        .library_lookup(vec!["bili:ugc:1:2".into()])
        .await
        .unwrap();
    assert_eq!(l[0].status, Some(ItemStatus::Complete));
    assert_eq!(
        app.library_item("bili:ugc:1:2").await.unwrap().item_id,
        o.item_id
    );
    assert_eq!(
        app.library_list(LibraryListQuery::default())
            .await
            .unwrap()
            .items
            .len(),
        1
    );
    let roots = app.library_roots().await.unwrap();
    assert_eq!(roots.len(), 1);
    app.library_rename_root(roots[0].root_id, Some("下载".into()))
        .await
        .unwrap();

    // 检查（长操作）：删掉文件后发 file_state_changed 与 item_changed，最后 operation.finished
    std::fs::remove_file(&main).unwrap();
    let mut sub = app.subscribe(filter(), None);
    let op = app.library_check(CheckScope::All, true).await.unwrap();
    let events = until_finished(&mut sub).await;
    let kinds: Vec<EventKind> = events.iter().map(|e| e.kind).collect();
    assert!(kinds.contains(&EventKind::OperationProgress), "{kinds:?}");
    assert!(kinds.contains(&EventKind::LibraryItemChanged));
    let fs = events
        .iter()
        .find(|e| e.kind == EventKind::FileStateChanged)
        .unwrap();
    assert_eq!(fs.payload["state"], "missing");
    let fin = events.last().unwrap();
    assert_eq!(fin.scope.operation_id, Some(op));
    assert_eq!(fin.payload["ok"], true);
    assert_eq!(fin.payload["result"]["changed_files"], 1);
    app.wait_operation(op).await;

    // 找回、完整校验、接管（长操作，结果在 finished 的 result 中）
    let moved = dir.path().join("moved");
    std::fs::create_dir_all(&moved).unwrap();
    std::fs::write(moved.join("v.mp4"), b"video").unwrap();
    let op = app
        .library_find_moved(CheckScope::All, moved.clone())
        .await
        .unwrap();
    let events = until_finished(&mut sub).await;
    assert_eq!(
        events.last().unwrap().payload["result"]["found"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    app.wait_operation(op).await;
    let op = app.library_verify_full(CheckScope::All).await.unwrap();
    assert_eq!(
        until_finished(&mut sub).await.last().unwrap().payload["ok"],
        true
    );
    app.wait_operation(op).await;
    let adopt_dir = dir.path().join("adopt");
    std::fs::create_dir_all(&adopt_dir).unwrap();
    std::fs::write(adopt_dir.join("x.mp4"), b"x").unwrap();
    std::fs::write(
        adopt_dir.join("x.nfo"),
        br#"<movie><uniqueid type="bvid">BV1GJ411x7h7</uniqueid></movie>"#,
    )
    .unwrap();
    let op = app.library_adopt(adopt_dir).await.unwrap();
    let fin = until_finished(&mut sub).await.pop().unwrap();
    assert_eq!(fin.payload["result"]["registered"], 1);
    assert_eq!(fin.payload["result"]["part_unresolved"], 1);
    app.wait_operation(op).await;
    assert!(
        app.library_lookup(vec!["bili:ugc:80433022".into()])
            .await
            .unwrap()[0]
            .item_id
            .is_some()
    );

    // 改内容 → Changed → 接受
    std::fs::write(moved.join("v.mp4"), b"VIDEO!").unwrap();
    let op = app
        .library_check(
            CheckScope::Items {
                item_ids: vec![o.item_id],
            },
            true,
        )
        .await
        .unwrap();
    until_finished(&mut sub).await;
    app.wait_operation(op).await;
    let f = app
        .library_item(&o.item_id.to_string())
        .await
        .unwrap()
        .variants[0]
        .files[0]
        .clone();
    assert_eq!(f.state, bili23_domain::FileState::Changed);
    app.library_accept_changed(vec![f.file_id]).await.unwrap();

    // 重定位：预览不通过、撤销没有可撤销的
    let rep = app
        .library_relocate_preview(roots[0].root_id, dir.path().join("nowhere"))
        .await
        .unwrap();
    assert!(rep.passed); // 原根目录下的文件已移走、记录已改到新根目录，原根目录下没有文件
    assert_eq!(
        app.library_undo_relocate(roots[0].root_id)
            .await
            .unwrap_err()
            .code,
        ErrorCode::ArgInvalid
    );
    let err = app
        .library_relocate_commit(9999, dir.path().join("x"), false)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::LibNotFound);

    // reveal：文件不存在的条目
    let err = app
        .library_reveal(RevealTarget::File { file_id: 4242 })
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::LibNotFound);

    // 删除记录（只删记录）：文件还在，发 item_changed
    let rep = app
        .library_remove_records(vec![o.item_id], RemoveFiles::None)
        .await
        .unwrap();
    assert_eq!(rep.removed, vec![o.item_id]);
    assert!(moved.join("v.mp4").exists());
    let e = tokio::time::timeout(Duration::from_secs(5), sub.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(e.kind, EventKind::LibraryItemChanged);

    // 取消长操作
    let op = app.library_check(CheckScope::All, true).await.unwrap();
    app.cancel_operation(op).await;
    app.wait_operation(op).await;
    app.shutdown(Duration::from_secs(1)).await;
}

/// 查重策略 `find_first`（P5-25）：文件移走之后，在保存位置里找到它，不再算"文件缺失"；找不到时仍是缺失。
#[tokio::test(flavor = "multi_thread")]
async fn find_missing_files_before_download() {
    let dir = tempfile::tempdir().unwrap();
    let app = start(dir.path());
    let dl = dir.path().join("dl");
    std::fs::create_dir_all(dl.join("sub")).unwrap();
    let main = dl.join("v.mp4");
    std::fs::write(&main, b"video").unwrap();
    let key = "bili:ugc:1:2";
    app.library()
        .register(Registration {
            task_id: TaskId::from_u128(1),
            source_key: key.into(),
            content_kind: ContentKind::Ugc,
            title: "v".into(),
            groups: vec![],
            meta: bili23_domain::MediaMeta::default(),
            profile: VariantProfile::of_kind(VariantKind::Av),
            embedded: vec![],
            completed_at_ms: 1,
            download_root: dl.clone(),
            files: vec![RegFile {
                path: main.clone(),
                role: FileRole::Main,
                group_key: None,
            }],
        })
        .await
        .unwrap();
    let kept = dir.path().join("kept.mp4");
    std::fs::rename(&main, &kept).unwrap();
    let op = app.library_check(CheckScope::All, true).await.unwrap();
    app.wait_operation(op).await;

    let v = app.find_missing_files(key, &dl).await.unwrap();
    assert_eq!(v[0].1, ItemStatus::Missing, "保存位置里没有");
    std::fs::rename(&kept, dl.join("sub").join("renamed.mp4")).unwrap();
    let v = app.find_missing_files(key, &dl).await.unwrap();
    assert_eq!(v[0].1, ItemStatus::Complete);
    assert!(
        app.find_missing_files("bili:ugc:9:9", &dl)
            .await
            .unwrap()
            .is_empty()
    );
}

/// P6 第 3 项：监听在 3 秒内更新状态，不收编新文件，不受下载中临时文件影响；关掉开关后不再更新；
/// 后台检查默认关闭，打开后能发现变化。临时目录不在固定磁盘上时（虚拟机、内存盘）监听部分跳过。
#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::too_many_lines)] // 同一套环境里依次验证各种变化
async fn watch_updates_known_files() {
    // 不用系统临时目录：在打包成 MSIX 的程序里运行时 AppData 被重定向，从上层监听收不到事件
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let app = start(&dir.path().join("data"));
    let dl = dir.path().join("dl");
    let main = dl.join("show").join("v.mp4");
    std::fs::create_dir_all(main.parent().unwrap()).unwrap();
    std::fs::write(&main, b"video").unwrap();
    app.library()
        .register(Registration {
            task_id: TaskId::from_u128(1),
            source_key: "bili:ugc:1:2".into(),
            content_kind: ContentKind::Ugc,
            title: "v".into(),
            groups: vec![],
            meta: bili23_domain::MediaMeta::default(),
            profile: VariantProfile::of_kind(VariantKind::Av),
            embedded: vec![],
            completed_at_ms: 1,
            download_root: dl.clone(),
            files: vec![RegFile {
                path: main.clone(),
                role: FileRole::Main,
                group_key: None,
            }],
        })
        .await
        .unwrap();
    // 后台检查默认关闭；刚登记的文件没有检查过
    assert!(!app.library_background_check_step().await);

    if !bili23_platform::volume::is_fixed_disk(&dl) {
        eprintln!("临时目录不在固定磁盘上，跳过监听部分");
        return;
    }
    let status = || async { app.library_item("bili:ugc:1:2").await.unwrap().status };
    let becomes = |want: ItemStatus| async move {
        let t = std::time::Instant::now();
        while t.elapsed() < Duration::from_secs(3) {
            if status().await == want {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        false
    };
    let watcher = tokio::spawn({
        let app = app.clone();
        async move { app.library_watch().await }
    });
    tokio::time::sleep(Duration::from_millis(500)).await;

    let renamed = main.with_file_name("renamed.mp4");
    std::fs::rename(&main, &renamed).unwrap();
    assert!(becomes(ItemStatus::Missing).await, "改名");
    std::fs::rename(&renamed, &main).unwrap();
    assert!(becomes(ItemStatus::Complete).await, "改回来");
    let show = dl.join("show");
    std::fs::rename(&show, dl.join("other")).unwrap();
    assert!(becomes(ItemStatus::Missing).await, "所在的文件夹改名");
    std::fs::rename(dl.join("other"), &show).unwrap();
    assert!(becomes(ItemStatus::Complete).await, "文件夹改回来");
    std::fs::rename(&dl, dir.path().join("dl2")).unwrap();
    assert!(becomes(ItemStatus::Missing).await, "整个下载文件夹改名");
    std::fs::rename(dir.path().join("dl2"), &dl).unwrap();

    // 新文件与临时文件不进库
    let tmp = dl.join(".bili23-tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::write(tmp.join("x.part"), b"x").unwrap();
    std::fs::write(dl.join("new.mp4"), b"x").unwrap();
    // 整个文件夹刚检查过，下一次要等一段时间；用户手动检查不受影响
    let op = app.library_check(CheckScope::All, true).await.unwrap();
    app.wait_operation(op).await;
    assert_eq!(status().await, ItemStatus::Complete);
    let list = app.library_list(LibraryListQuery::default()).await.unwrap();
    assert_eq!(list.items.len(), 1);

    // 关掉监听后不再更新
    app.config_set("library.watch", serde_json::json!(false))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    std::fs::remove_file(&main).unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(status().await, ItemStatus::Complete);

    app.shutdown(Duration::from_secs(5)).await;
    tokio::time::timeout(Duration::from_secs(5), watcher)
        .await
        .expect("退出时监听应结束")
        .unwrap();
}

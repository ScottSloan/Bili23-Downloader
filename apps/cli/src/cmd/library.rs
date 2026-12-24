//! `library`（草案 03 §10；名称以 app 的用例为准）。长操作在前台等待 `operation.finished`。

use bili23_app::{App, Filter};
use bili23_domain::{
    AdoptReport, CheckScope, ContentKind, CoreError, ErrorCode, EventKind, FileView, ItemStatus,
    LibraryListQuery, LibraryWorksQuery, MediaInfo, MediaItemId, OperationId, RefreshReport,
    RemoveFiles, RevealTarget, WorkSelection, WorkSort,
};
use serde_json::{Value, json};

use crate::cli::{LibraryCmd, RemoveFilesArg, ScopeArgs};
use crate::ctx::Ctx;
use crate::{exit, msg, t};

fn item_id(s: &str) -> Result<MediaItemId, CoreError> {
    s.parse().map_err(|e: bili23_domain::IdParseError| {
        CoreError::new(ErrorCode::ArgInvalid, e.to_string()).with("item_id", s.to_owned())
    })
}

fn scope(a: &ScopeArgs) -> Result<CheckScope, CoreError> {
    if let Some(root_id) = a.root {
        return Ok(CheckScope::Root { root_id });
    }
    if !a.item.is_empty() {
        return Ok(CheckScope::Items {
            item_ids: a
                .item
                .iter()
                .map(|s| item_id(s))
                .collect::<Result<_, _>>()?,
        });
    }
    Ok(CheckScope::All)
}

/// 启动一个长操作并等它结束，返回 `operation.finished` 中的结果（失败时返回其中的错误）。
async fn wait_op<F, Fut>(ctx: &Ctx, app: &App, start: F) -> Result<Value, CoreError>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<OperationId, CoreError>>,
{
    let mut sub = app.subscribe(
        Filter {
            kinds: vec![EventKind::OperationProgress, EventKind::OperationFinished],
            ..Filter::default()
        },
        None,
    );
    let op = start().await?;
    loop {
        let Some(e) = sub.recv().await else {
            return Err(CoreError::new(ErrorCode::Internal, "event stream closed"));
        };
        if e.scope.operation_id != Some(op) {
            continue;
        }
        ctx.event(&e);
        if e.kind == EventKind::OperationFinished {
            if e.payload["ok"] == json!(true) {
                return Ok(e.payload["result"].clone());
            }
            return Err(
                serde_json::from_value(e.payload["error"].clone()).unwrap_or_else(|_| {
                    CoreError::new(ErrorCode::Internal, "operation failed without error")
                }),
            );
        }
    }
}

fn show(ctx: &Ctx, v: &Value) {
    ctx.result(v, |c| {
        c.out(&serde_json::to_string_pretty(v).unwrap_or_default());
    });
}

fn adopted(c: &Ctx, r: &AdoptReport) {
    c.out(&t!(
        c.lang,
        "新登记 {0} 组，已在库中 {1} 组，没有认出 {2} 组",
        r.registered,
        r.already_known,
        r.unrecognized
    ));
    if r.part_unresolved > 0 {
        c.out(&t!(
            c.lang,
            "其中 {0} 组只认出稿件，不确定是哪个分P",
            r.part_unresolved
        ));
    }
    if r.cancelled {
        c.note(t!(c.lang, "已取消，其余的没有处理"));
    }
    if !r.damaged.is_empty() {
        c.note(t!(c.lang, "以下文件可能损坏："));
        for p in &r.damaged {
            c.note(&format!("  {p}"));
        }
    }
}

fn refreshed(c: &Ctx, r: &RefreshReport) {
    c.out(&t!(
        c.lang,
        "共 {0} 个条目，已更新 {1} 个，没有成功 {2} 个；重写 {3} 个 NFO 或 JSON 文件",
        r.total,
        r.refreshed,
        r.failed,
        r.files_written
    ));
    for p in &r.problems {
        c.note(&format!(
            "  {}",
            t!(c.lang, "{0}：{1}", p.title, msg::message(c.lang, &p.error))
        ));
    }
    if !r.files_failed.is_empty() {
        c.note(t!(c.lang, "以下文件没能写入："));
        for e in &r.files_failed {
            c.note(&format!("  {}", msg::message(c.lang, e)));
        }
    }
    if !r.files_skipped.is_empty() {
        c.note(t!(c.lang, "以下文件被改过或不是本程序写的，没有改动："));
        for p in &r.files_skipped {
            c.note(&format!("  {p}"));
        }
    }
    if let Some(e) = &r.stopped {
        c.note(&t!(
            c.lang,
            "提前停止：{0}。已经更新的保留",
            msg::message(c.lang, e)
        ));
    }
    if r.cancelled {
        c.note(t!(c.lang, "已取消，其余的没有处理"));
    }
}

/// 路径写成命令行参数：加引号，但不能以反斜杠结尾——`"F:\"` 中的 `\"` 会被当成引号字符。
/// 盘符根目录去掉反斜杠就变成"这个盘的当前目录"了，所以不加引号。
fn path_arg(p: &str) -> String {
    let b = p.as_bytes();
    if b.len() == 3 && b[1] == b':' && b[2] == b'\\' {
        return p.to_owned();
    }
    format!("\"{}\"", p.trim_end_matches('\\'))
}

fn media_info(c: &Ctx, i: &MediaInfo) {
    if i.damaged {
        c.out(&format!("  {}", t!(c.lang, "文件可能损坏")));
    }
    for v in &i.video {
        c.out(&format!(
            "  {} {}  {}×{}  {} fps  {}  {} kbps",
            v.codec,
            v.profile,
            v.width,
            v.height,
            v.frame_rate,
            v.dynamic_range.as_str(),
            v.bit_rate / 1000
        ));
    }
    for a in &i.audio {
        c.out(&format!(
            "  {}{}  {} Hz  {}  {} kbps",
            a.codec,
            if a.atmos { " Atmos" } else { "" },
            a.sample_rate,
            t!(c.lang, "{0} 声道", a.channels),
            a.bit_rate / 1000
        ));
    }
    if i.duration_ms > 0 {
        c.out(&format!(
            "  {}",
            t!(c.lang, "时长 {0} 秒", i.duration_ms / 1000)
        ));
    }
}

#[allow(clippy::too_many_lines)] // 每个子命令一段，按草案 03 §10 的顺序排列
pub async fn run(ctx: &mut Ctx, c: LibraryCmd) -> Result<u8, CoreError> {
    let app = ctx.app()?;
    match c {
        LibraryCmd::Lookup { keys } => {
            let r = app.library_lookup(keys).await?;
            ctx.result(&r, |c| {
                for e in &r {
                    c.out(&format!(
                        "{}  {}{}",
                        e.source_key,
                        e.status.map_or(t!(c.lang, "不在库中"), |s| s.as_str()),
                        e.item_id.map(|i| format!("  {i}")).unwrap_or_default()
                    ));
                }
            });
        }
        LibraryCmd::Item { id } => {
            let d = app.library_item(&id).await?;
            ctx.result(&d, |c| {
                c.out(&format!(
                    "{}  {}  [{}]",
                    d.item_id,
                    d.title,
                    d.status.as_str()
                ));
                for v in &d.variants {
                    c.out(&format!(
                        "  {}  {}  [{}]",
                        t!(c.lang, "版本 {0}", v.variant_id),
                        serde_json::to_string(&v.profile).unwrap_or_default(),
                        v.status.as_str()
                    ));
                    for f in &v.files {
                        c.out(&format!(
                            "    {}  {}  [{}]",
                            f.file_id,
                            f.path,
                            f.state.as_str()
                        ));
                    }
                }
            });
        }
        LibraryCmd::List { limit, after } => {
            let p = app
                .library_list(LibraryListQuery {
                    after,
                    limit: limit.clamp(1, 1000),
                    ..LibraryListQuery::default()
                })
                .await?;
            ctx.result(&p, |c| {
                for i in &p.items {
                    c.out(&format!(
                        "{}  {:<11}  {:<10}  {}  {}",
                        i.item_id,
                        i.status.as_str(),
                        app.display_date(i.first_added_at_ms / 1000)
                            .unwrap_or_default(),
                        t!(c.lang, "{0} 个版本", i.variant_count),
                        i.title
                    ));
                }
                if let Some(n) = &p.next {
                    c.note(&t!(c.lang, "还有更多：--after {0}", n));
                }
            });
        }
        LibraryCmd::Works {
            search,
            kind,
            status,
            sort,
            reverse,
            offset,
            limit,
        } => {
            let p = app
                .library_works(LibraryWorksQuery {
                    text: search,
                    content_kind: kind.as_deref().and_then(ContentKind::from_code),
                    status: status.as_deref().and_then(ItemStatus::from_code),
                    sort: WorkSort::from_code(&sort).unwrap_or(WorkSort::Added),
                    reverse,
                    offset,
                    limit: limit.clamp(1, 1000),
                    ..LibraryWorksQuery::default()
                })
                .await?;
            ctx.result(&p, |c| {
                for w in &p.works {
                    c.out(&format!(
                        "{}  {:<11}  {}  {}{}",
                        w.work_id,
                        w.status.as_str(),
                        t!(c.lang, "{0} 个条目", w.item_count),
                        w.title,
                        if w.uploader.is_empty() {
                            String::new()
                        } else {
                            format!("  {}", w.uploader)
                        }
                    ));
                }
                let shown = offset + u32::try_from(p.works.len()).unwrap_or(u32::MAX);
                if shown < p.total {
                    c.note(&t!(
                        c.lang,
                        "共 {0} 项，继续列出：--offset {1}",
                        p.total,
                        shown
                    ));
                }
            });
        }
        LibraryCmd::Refresh { scope: s, work } => {
            let sc = if work.is_empty() {
                scope(&s)?
            } else {
                // 批量选择会跳过不存在的作品；这里是用户写出来的 ID，写错了要告诉用户
                for w in &work {
                    app.library_work(w).await?;
                }
                CheckScope::Items {
                    item_ids: app
                        .library_select(WorkSelection::Works { work_ids: work })
                        .await?,
                }
            };
            let v = wait_op(ctx, &app, || app.library_refresh(sc)).await?;
            let r: RefreshReport = serde_json::from_value(v.clone()).unwrap_or_default();
            ctx.result(&v, |c| refreshed(c, &r));
            if r.stopped.is_some() || !r.files_failed.is_empty() {
                return Ok(exit::ERROR);
            }
        }
        LibraryCmd::Probe { id } => {
            let d = app.library_item(&id).await?;
            let files: Vec<&FileView> = d
                .variants
                .iter()
                .flat_map(|v| &v.files)
                .filter(|f| f.role.is_main())
                .collect();
            let r = app
                .library_media_info(files.iter().map(|f| f.file_id).collect())
                .await?;
            ctx.result(&r, |c| {
                for (f, e) in files.iter().zip(&r) {
                    c.out(&f.path);
                    match (&e.info, &e.error) {
                        (Some(i), _) => media_info(c, i),
                        (None, Some(e)) => c.out(&format!("  {}", msg::message(c.lang, e))),
                        (None, None) => {}
                    }
                }
            });
            let errors: Vec<&CoreError> = r.iter().filter_map(|e| e.error.as_ref()).collect();
            if !errors.is_empty() {
                return Ok(exit::for_errors(&errors));
            }
        }
        LibraryCmd::Roots => {
            let r = app.library_roots().await?;
            ctx.result(&r, |c| {
                for x in &r {
                    c.out(&format!(
                        "{}  {}  {}",
                        x.root_id,
                        match &x.label {
                            Some(label) => t!(c.lang, "{0}（{1}）", x.path, label),
                            None => x.path.clone(),
                        },
                        t!(c.lang, "{0} 个文件", x.file_count)
                    ));
                    if let Some(to) = &x.moved_to {
                        c.note(&t!(
                            c.lang,
                            "这个文件夹所在的磁盘现在的位置是 {0}，更新位置：bili23 library relocate {1} {2}",
                            to,
                            x.root_id,
                            path_arg(to)
                        ));
                    }
                }
            });
        }
        LibraryCmd::Check { scope: s, force } => {
            let sc = scope(&s)?;
            let v = wait_op(ctx, &app, || app.library_check(sc, force)).await?;
            show(ctx, &v);
        }
        LibraryCmd::Verify { scope: s } => {
            let sc = scope(&s)?;
            let v = wait_op(ctx, &app, || app.library_verify_full(sc)).await?;
            show(ctx, &v);
        }
        LibraryCmd::FindMoved {
            search_dir,
            scope: s,
        } => {
            let sc = scope(&s)?;
            let v = wait_op(ctx, &app, || app.library_find_moved(sc, search_dir)).await?;
            show(ctx, &v);
        }
        LibraryCmd::Adopt { dir } => {
            let v = wait_op(ctx, &app, || app.library_adopt(dir)).await?;
            let r: AdoptReport = serde_json::from_value(v.clone()).unwrap_or_default();
            ctx.result(&v, |c| adopted(c, &r));
        }
        LibraryCmd::Relocate {
            root_id,
            new_path,
            yes,
            force,
        } => {
            let report = app
                .library_relocate_preview(root_id, new_path.clone())
                .await?;
            let (sampled, matched) = (report.sampled, report.matched);
            ctx.note(&if report.passed {
                t!(ctx.lang, "抽样 {0} 个，一致 {1} 个", sampled, matched)
            } else {
                t!(
                    ctx.lang,
                    "抽样 {0} 个，一致 {1} 个（未达阈值）",
                    sampled,
                    matched
                )
            });
            let go = if yes {
                true
            } else if ctx.interactive() {
                ctx.ask(t!(ctx.lang, "提交重新指定位置？[y/N] "))
                    .is_some_and(|a| a.eq_ignore_ascii_case("y"))
            } else {
                return Err(CoreError::new(
                    ErrorCode::ArgInvalid,
                    "relocate needs --yes in non-interactive mode",
                )
                .with("field", "yes")
                .with("reason", "relocate"));
            };
            if !go {
                ctx.result(&json!({"committed": false, "report": report}), |c| {
                    c.out(t!(c.lang, "未提交"));
                });
                return Ok(exit::OK);
            }
            app.library_relocate_commit(root_id, new_path, force)
                .await?;
            ctx.result(&json!({"committed": true, "report": report}), |c| {
                c.out(t!(c.lang, "已提交"));
            });
        }
        LibraryCmd::UndoRelocate { root_id } => {
            app.library_undo_relocate(root_id).await?;
            ctx.result(&json!({"root_id": root_id}), |c| {
                c.out(t!(c.lang, "已撤销"));
            });
        }
        LibraryCmd::RenameRoot { root_id, label } => {
            app.library_rename_root(root_id, label.clone()).await?;
            ctx.result(&json!({"root_id": root_id, "label": label}), |c| {
                c.out(t!(c.lang, "已更新"));
            });
        }
        LibraryCmd::RemoveRoot { root_id } => {
            app.library_remove_root(root_id).await?;
            ctx.result(&json!({"root_id": root_id}), |c| {
                c.out(t!(c.lang, "已移除"));
            });
        }
        LibraryCmd::AcceptChanged { file_ids } => {
            app.library_accept_changed(file_ids.clone()).await?;
            ctx.result(&json!({"file_ids": file_ids}), |c| {
                c.out(t!(c.lang, "已接受"));
            });
        }
        LibraryCmd::Remove {
            item_ids,
            files,
            yes,
        } => {
            if files == RemoveFilesArg::Permanent && !yes {
                return Err(CoreError::new(
                    ErrorCode::ArgInvalid,
                    "permanent deletion needs --yes",
                )
                .with("field", "yes")
                .with("reason", "permanent_delete"));
            }
            let ids = item_ids
                .iter()
                .map(|s| item_id(s))
                .collect::<Result<_, _>>()?;
            let how = match files {
                RemoveFilesArg::None => RemoveFiles::None,
                RemoveFilesArg::Trash => RemoveFiles::Trash,
                RemoveFilesArg::Permanent => RemoveFiles::Permanent,
            };
            let r = app.library_remove_records(ids, how).await?;
            ctx.result(&r, |c| {
                let (removed, deleted, kept) =
                    (r.removed.len(), r.deleted_files.len(), r.kept_shared.len());
                c.out(&match files {
                    RemoveFilesArg::None => {
                        t!(c.lang, "删除记录 {0} 条（文件保留）", removed)
                    }
                    RemoveFilesArg::Trash => t!(
                        c.lang,
                        "删除记录 {0} 条，移入回收站 {1} 个文件，保留共享文件 {2} 个",
                        removed,
                        deleted,
                        kept
                    ),
                    RemoveFilesArg::Permanent => t!(
                        c.lang,
                        "删除记录 {0} 条，永久删除 {1} 个文件，保留共享文件 {2} 个",
                        removed,
                        deleted,
                        kept
                    ),
                });
                for (id, e) in &r.failed {
                    c.note(&format!(
                        "  {}",
                        t!(c.lang, "{0}：{1}", id, msg::message(c.lang, e))
                    ));
                }
            });
            if !r.failed.is_empty() {
                return Ok(exit::ERROR);
            }
        }
        LibraryCmd::Reveal { item, file } => {
            let target = match (item, file) {
                (Some(i), _) => RevealTarget::Item {
                    item_id: item_id(&i)?,
                },
                (None, Some(f)) => RevealTarget::File { file_id: f },
                (None, None) => return Err(super::usage("--item or --file is required")),
            };
            let r = app.library_reveal(target).await?;
            ctx.result(&r, |c| {
                c.out(&serde_json::to_string(&r).unwrap_or_default());
            });
        }
    }
    Ok(exit::OK)
}

#[cfg(test)]
mod tests {
    use super::path_arg;

    #[test]
    fn path_as_an_argument() {
        for (p, want) in [
            ("F:\\", "F:\\"),
            ("F:\\我的 视频", "\"F:\\我的 视频\""),
            ("C:\\mnt\\my disk\\", "\"C:\\mnt\\my disk\""),
            ("/Volumes/My Disk", "\"/Volumes/My Disk\""),
        ] {
            assert_eq!(path_arg(p), want);
        }
    }
}

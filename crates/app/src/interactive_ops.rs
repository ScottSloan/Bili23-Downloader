//! 互动视频的增量探查（`parse.explore_interactive`，P3 清单第 4 项；草案 01 §8、§10）。
//!
//! 解析到互动视频时，来源只有一个剧情图（`InteractiveGraph`）根分组，并在 `SourceStateChanged` 中带
//! `interactive_explorable` 提示。用户确认后调用 [`App::explore_interactive`]，传入这个根分组的节点 ID：
//!
//! - 长操作，立即返回 `OperationId`；每发现一个节点就发一条 `NodesAppended`；
//! - 节点之间按 `parse.batch_interval_ms` 节流（2.x 连续请求，3.x 按批量解析的间隔放慢）；
//! - 可以取消（`operation.cancel`），已探查到的节点保留；
//! - 节点数达到上限（默认 [`DEFAULT_MAX_NODES`]）时停止，`SourceStateChanged` 的提示中 `complete = false`（"未探查完"）；
//! - 节点 ID 由 SourceKey（`bili:ugc:{aid}:{cid}`）得出，重复探查、刷新后不变。

use std::time::Duration;

use bili23_api::interactive::{DEFAULT_MAX_NODES, Explorer};
use bili23_domain::{CoreError, ErrorCode, EventKind, NodeId, NodeKind, OperationId, SessionId};
use serde_json::json;

use crate::App;
use crate::session::{Viewer, build_nodes};

fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl App {
    /// 增量探查互动视频（`parse.explore_interactive(session, node, budget)`）。`node` 是剧情图根分组的节点 ID；
    /// `budget` 是节点上限，`None` 时为 [`DEFAULT_MAX_NODES`]。
    ///
    /// # Errors
    ///
    /// 会话不存在；节点不是可以探查的互动视频剧情图（`ARG_INVALID`）。
    pub async fn explore_interactive(
        &self,
        session: SessionId,
        node: NodeId,
        budget: Option<usize>,
    ) -> Result<OperationId, CoreError> {
        let s = self.session(session)?;
        let found = lock(&s.sources).iter().find_map(|e| {
            let info = e.interactive.clone()?;
            let root = build_nodes(
                session,
                e,
                &std::collections::HashSet::new(),
                Viewer::default(),
            )
            .into_iter()
            .next()?;
            (root.node_id == node && root.kind == NodeKind::InteractiveGraph)
                .then_some((e.id, info))
        });
        let Some((source, info)) = found else {
            return Err(CoreError::new(
                ErrorCode::ArgInvalid,
                "node is not an explorable interactive graph",
            )
            .with("node_id", node.to_string()));
        };
        let budget = budget.unwrap_or(DEFAULT_MAX_NODES).max(1);
        let interval = Duration::from_millis(self.config().parse.batch_interval_ms);
        let (op, cancel, done) = self.begin_op(&s);
        let app = self.clone();
        self.spawn(async move {
            let api = &app.inner.api;
            let result: Result<(), CoreError> = async {
                let mut ex = tokio::select! {
                    () = cancel.cancelled() => return Ok(()),
                    r = Explorer::start(api, info) => r?,
                };
                let mut first = true;
                while !ex.is_done() && ex.node_count() < budget {
                    if !first {
                        tokio::select! {
                            () = cancel.cancelled() => break,
                            () = tokio::time::sleep(interval) => {}
                        }
                    }
                    first = false;
                    let before = app.node_ids(&s, source);
                    let step = tokio::select! {
                        () = cancel.cancelled() => break,
                        r = ex.step(api) => r?,
                    };
                    if step.is_none() {
                        continue;
                    }
                    if let Some(e) = lock(&s.sources).iter_mut().find(|e| e.id == source) {
                        // 再次探查时按同样的顺序重新发现已有节点：超过已有的数量后才替换，已有的节点不会先消失再出现
                        let known = e.pages.get(&1).map_or(0, |p| p.root.items().len());
                        if ex.node_count() > known {
                            e.pages.insert(1, ex.source());
                        }
                    }
                    let nodes = app.source_nodes(&s, source);
                    let new: Vec<_> = nodes
                        .iter()
                        .filter(|n| !before.contains(&n.node_id))
                        .collect();
                    app.publish(
                        session,
                        Some(op),
                        EventKind::NodesAppended,
                        json!({"source_id": source, "page": 1, "nodes": new}),
                    );
                }
                app.emit_state_with(
                    &s,
                    source,
                    op,
                    Some(json!({"interactive_explored": {
                        "nodes": ex.node_count(),
                        "complete": ex.is_done(),
                        "cancelled": cancel.is_cancelled(),
                    }})),
                );
                Ok(())
            }
            .await;
            let result = match result {
                Err(e) if cancel.is_cancelled() => Err(e.with("cancelled", true)),
                other => other,
            };
            app.finish_op(session, op, &done, &result);
        });
        Ok(op)
    }
}

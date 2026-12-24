//! 媒体信息（ADR-006 `media.*`；P3 清单 Q4）：`media.stream_options`。
//!
//! 对传入的节点（GUI 传"代表条目"：每种内容类型取第一个选中的节点）逐个取流，返回各自的可选流与预计大小。
//! 结果在会话内缓存 [`STREAM_OPTIONS_TTL`]；`refresh`、休眠、二次解析会让缓存失效，也可以用 `force` 绕过缓存。
//! 任务只固化偏好，不固化具体的 `qn`：实际选流在下载阶段按 [`bili23_domain::select`] 进行。

use std::time::Duration;

use bili23_domain::select::{estimate_bytes, select_audio, select_video};
use bili23_domain::{
    AudioQuality, CoreError, ErrorCode, NodeId, SessionId, StreamOptions, StreamPreference,
    StreamTarget, SubtitleOption, VideoCodec, VideoQuality,
};
use tokio::time::Instant;

use crate::App;

/// 一次最多查询的节点数。
pub const STREAM_OPTIONS_MAX_NODES: usize = 4;
/// 会话内缓存的有效期。
pub const STREAM_OPTIONS_TTL: Duration = Duration::from_secs(600);

/// 会话内的取流缓存：节点 → (取流时间, 可选流)。
pub(crate) type StreamCache =
    std::sync::Mutex<std::collections::HashMap<NodeId, (Instant, bili23_domain::StreamInfo)>>;

fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl App {
    /// 按当前配置得到选流偏好：画质 / 编码 / 音质都是"自动"，优先级来自配置 `stream.*`（码表中没有的代码忽略）。
    pub fn stream_preference(&self) -> StreamPreference {
        let cfg = self.config();
        StreamPreference {
            video_quality: None,
            video_codec: None,
            audio_quality: None,
            video_quality_priority: cfg
                .stream
                .video_quality_priority
                .iter()
                .filter_map(|c| VideoQuality::from_code(c).map(VideoQuality::qn))
                .collect(),
            video_codec_priority: cfg
                .stream
                .video_codec_priority
                .iter()
                .filter_map(|c| VideoCodec::from_code(c).map(VideoCodec::codecid))
                .collect(),
            audio_quality_priority: cfg
                .stream
                .audio_quality_priority
                .iter()
                .filter_map(|c| AudioQuality::from_code(c).map(AudioQuality::id))
                .collect(),
        }
    }

    /// 可选流（`media.stream_options`）。每个节点各自成功或失败，互不影响；节点不是可下载的条目、或要先二次解析时，
    /// 该节点的 `error` 为 `ARG_INVALID`。
    ///
    /// # Errors
    ///
    /// 会话不存在；节点数超过 [`STREAM_OPTIONS_MAX_NODES`]（`ARG_INVALID`）。
    pub async fn stream_options(
        &self,
        session: SessionId,
        node_ids: Vec<NodeId>,
        force: bool,
    ) -> Result<Vec<StreamOptions>, CoreError> {
        if node_ids.len() > STREAM_OPTIONS_MAX_NODES {
            return Err(CoreError::new(ErrorCode::ArgInvalid, "too many nodes")
                .with("max", STREAM_OPTIONS_MAX_NODES)
                .with("got", node_ids.len()));
        }
        let s = self.session(session)?;
        let pref = self.stream_preference();
        let mut out = Vec::with_capacity(node_ids.len());
        for node in node_ids {
            let cached = if force {
                None
            } else {
                lock(&s.streams)
                    .get(&node)
                    .filter(|(at, _)| at.elapsed() < STREAM_OPTIONS_TTL)
                    .map(|(_, info)| info.clone())
            };
            let result = match cached {
                Some(info) => Ok(info),
                None => self.fetch_stream_info(session, node).await.inspect(|info| {
                    lock(&s.streams).insert(node, (Instant::now(), info.clone()));
                }),
            };
            out.push(match result {
                Ok(info) => {
                    let video = select_video(&info, &pref);
                    let audio = select_audio(&info, &pref);
                    StreamOptions {
                        node_id: node,
                        estimated_bytes: estimate_bytes(&info, video, audio),
                        info: Some(info),
                        error: None,
                    }
                }
                Err(e) => StreamOptions {
                    node_id: node,
                    info: None,
                    error: Some(e),
                    estimated_bytes: None,
                },
            });
        }
        Ok(out)
    }

    /// 条目有哪些字幕（`media.subtitle_options`），供下载选项选择语言。未登录时接口可能不给出字幕。
    ///
    /// # Errors
    ///
    /// 会话或节点不存在，节点不是已展开的条目（`ARG_INVALID`）；网络与接口错误。
    pub async fn subtitle_options(
        &self,
        session: SessionId,
        node: NodeId,
    ) -> Result<Vec<SubtitleOption>, CoreError> {
        let (view, meta) = self.node_detail(session, node).await?;
        let item = view.item.filter(|it| !it.item.unresolved).ok_or_else(|| {
            CoreError::new(ErrorCode::ArgInvalid, "node has no subtitles")
                .with("node_id", node.to_string())
        })?;
        let target = bili23_api::extras::ExtrasTarget::from_item(
            &item.item,
            &meta.unwrap_or(serde_json::Value::Null),
        );
        bili23_api::extras::subtitle_options(&self.inner.api, &target).await
    }

    async fn fetch_stream_info(
        &self,
        session: SessionId,
        node: NodeId,
    ) -> Result<bili23_domain::StreamInfo, CoreError> {
        let (view, _) = self.node_detail(session, node).await?;
        let target = view
            .item
            .as_ref()
            .and_then(|it| StreamTarget::from_item(&it.item))
            .ok_or_else(|| {
                CoreError::new(ErrorCode::ArgInvalid, "node cannot fetch streams")
                    .with("node_id", node.to_string())
            })?;
        bili23_api::playurl::fetch(&self.inner.api, &target, None).await
    }
}

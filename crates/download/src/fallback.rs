//! 任务级的回退链（#486；R6 §2.5 第 2 条；P3 清单 Q5；2.x #569 之后取消地区，见有意差异 D22）。
//!
//! 原始地址 → 镜像 → 重新请求一次取流接口（拿新的地址集合）→ 同画质的其他编码（可配置，默认开）→ 失败。
//! **不自动降画质**。
//!
//! 前两级在同一份候选列表内完成：候选顺序是"原始地址 → 镜像改写"（镜像表不分地区，国内在前、海外在后），
//! 探测与分片下载会自然地走到镜像；胜出节点所在的层决定记为哪一级。后两级需要重新取流，由 [`StreamResolver`]
//! 提供（第 B6 批用 `bili23-api` 实现）。每一级失败时的全部节点诊断都保留在最终错误的 `context.stages` 中。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bili23_api::net::BoxFuture;
use bili23_domain::{CoreError, ErrorCode};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::cdn::Tier;
use crate::fetch::{
    FetchConfig, FetchError, Fetcher, FileOutcome, FileSpec, ProgressSink, ResumeState,
};

/// 取流的步骤。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolveStep {
    /// 第一次取流
    Initial,
    /// 重新请求一次取流接口
    Refetch,
    /// 同画质的第 n 个其他编码（从 1 开始）
    OtherCodec(u32),
}

/// 成功时走到的回退级别（写进事件与日志的 `fallback_stage`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FallbackStage {
    /// B 站下发的原始地址
    Original,
    /// 镜像改写的地址
    Mirror,
    /// 重新取流后
    Refetch,
    /// 换了编码
    OtherCodec,
}

/// 提供各步骤的文件清单。
pub trait StreamResolver: Send + Sync {
    /// 返回这一步要下载的文件；`Ok(None)` 表示这一步没有可用的选项（例如没有其他编码了）。
    fn resolve(&self, step: ResolveStep)
    -> BoxFuture<'_, Result<Option<Vec<FileSpec>>, CoreError>>;
}

/// 成功的结果。
#[derive(Debug, Clone)]
pub struct FallbackOutcome {
    /// 走到的级别
    pub stage: FallbackStage,
    /// 成功时使用的取流步骤
    pub step: ResolveStep,
    /// 每个文件及其结果
    pub files: Vec<(FileSpec, FileOutcome)>,
}

/// 其他编码最多试几个（B 站同画质最多 AVC / HEVC / AV1 三种）。
const MAX_OTHER_CODECS: u32 = 4;

/// 记住每个文件最后一次落盘的续传状态，回退到下一步时接着用。
struct Recorder {
    inner: Arc<dyn ProgressSink>,
    last: Mutex<HashMap<String, ResumeState>>,
}

impl ProgressSink for Recorder {
    fn progress(&self, key: &str, done: u64, total: u64) {
        self.inner.progress(key, done, total);
    }

    fn persist<'a>(
        &'a self,
        key: &'a str,
        state: &'a ResumeState,
    ) -> BoxFuture<'a, Result<(), CoreError>> {
        self.last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key.to_owned(), state.clone());
        self.inner.persist(key, state)
    }
}

fn stage_of(step: ResolveStep, files: &[(FileSpec, FileOutcome)]) -> FallbackStage {
    match step {
        ResolveStep::Initial if files.iter().any(|(_, o)| o.winner_tier == Tier::Mirror) => {
            FallbackStage::Mirror
        }
        ResolveStep::Initial => FallbackStage::Original,
        ResolveStep::Refetch => FallbackStage::Refetch,
        ResolveStep::OtherCodec(_) => FallbackStage::OtherCodec,
    }
}

fn step_name(step: ResolveStep) -> String {
    match step {
        ResolveStep::Initial => "initial".into(),
        ResolveStep::Refetch => "refetch".into(),
        ResolveStep::OtherCodec(n) => format!("other_codec_{n}"),
    }
}

/// 按回退链下载一个任务的全部文件。
///
/// `resume` 是启动时从任务库读出的续传状态（按文件键）。已经完成的文件（键与 `.part` 路径都相同）在后续步骤中不重下。
///
/// # Errors
///
/// - 每一步都有文件下不了：`DL_ALL_CDN_FAILED`，`context.stages` 为各步骤的节点诊断；
/// - 其他错误（磁盘满、完整性、取流失败）原样返回，不再回退；
/// - 被取消：[`FetchError::Cancelled`]。
#[allow(clippy::implicit_hasher)] // 调用方总是用标准的 HashMap
pub async fn download_with_fallback(
    fetcher: &Fetcher,
    resolver: &dyn StreamResolver,
    resume: HashMap<String, ResumeState>,
    sink: Arc<dyn ProgressSink>,
    cfg: &FetchConfig,
    other_codec: bool,
    cancel: &CancellationToken,
) -> Result<FallbackOutcome, FetchError> {
    let recorder = Arc::new(Recorder {
        inner: sink,
        last: Mutex::new(resume),
    });
    let mut done: HashMap<(String, std::path::PathBuf), FileOutcome> = HashMap::new();
    let mut stages = Vec::new();
    let mut step = ResolveStep::Initial;
    loop {
        let specs = resolver.resolve(step).await?;
        let specs_found = specs.is_some();
        if let Some(specs) = specs {
            let mut results = Vec::with_capacity(specs.len());
            let mut failed = None;
            for spec in specs {
                let id = (spec.key.clone(), spec.part_path.clone());
                if let Some(o) = done.get(&id) {
                    results.push((spec, o.clone()));
                    continue;
                }
                let resume = recorder
                    .last
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .get(&spec.key)
                    .cloned();
                let sink: Arc<dyn ProgressSink> = recorder.clone();
                match fetcher.fetch_file(&spec, resume, sink, cfg, cancel).await {
                    Ok(o) => {
                        done.insert(id, o.clone());
                        results.push((spec, o));
                    }
                    Err(FetchError::Failed(e)) if e.code == ErrorCode::DlAllCdnFailed => {
                        failed = Some(e);
                        break;
                    }
                    Err(e) => return Err(e),
                }
            }
            match failed {
                None => {
                    return Ok(FallbackOutcome {
                        stage: stage_of(step, &results),
                        step,
                        files: results,
                    });
                }
                Some(e) => stages.push(serde_json::json!({
                    "step": step_name(step),
                    "file": e.context.get("file").cloned().unwrap_or_default(),
                    "nodes": e.context.get("nodes").cloned().unwrap_or_default(),
                })),
            }
        }
        step = match step {
            ResolveStep::Initial => ResolveStep::Refetch,
            ResolveStep::Refetch if other_codec => ResolveStep::OtherCodec(1),
            // 解析器对某个编码步骤返回 None 表示没有更多编码了
            ResolveStep::OtherCodec(n) if specs_found && n < MAX_OTHER_CODECS => {
                ResolveStep::OtherCodec(n + 1)
            }
            _ => break,
        };
    }
    Err(FetchError::Failed(
        CoreError::new(ErrorCode::DlAllCdnFailed, "all fallback stages failed")
            .with("stages", serde_json::Value::Array(stages))
            .retryable(true),
    ))
}

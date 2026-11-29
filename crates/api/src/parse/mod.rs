//! parser：13 类链接（P2 清单第 6 项；R5 第 1 组）。
//!
//! 入口 [`parse`]：识别链接 → 展开短链、活动页 → 按类型分派 → 跟随稿件的跳转（稿件跳转到番剧等）。
//! 每类链接一个模块，结构与 2.22 的解析树一一对应（必须等价，ADR-001），由 `tests/parse_golden.rs`
//! 用录制回放、经规范化树（`bili23_testkit::norm`）与 2.22 的黄金样例比对。

pub mod bangumi;
pub mod build;
pub mod cheese;
pub mod favlist;
pub mod flat;
pub mod history;
pub mod lesson;
pub mod list;
pub mod popular;
pub mod redirect;
pub mod space;
pub mod video;
pub mod watch_later;

use bili23_domain::{CoreError, ErrorCode, LinkKind, LinkTarget, ParsedSource};

use crate::net::ApiClient;

/// 解析选项。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParseOptions {
    /// 页码（分页的来源），从 1 开始；0 视为 1
    pub page: u32,
    /// 批量模式（`TargetOnly`）：合集中只保留这个稿件（2.22 `21829991`，草案 01 §4.1）
    pub target_bvid: Option<String>,
    /// 搜索关键词（支持服务端搜索的来源）
    pub keyword: Option<String>,
}

/// 一个 parser 的结果。
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// 解析出的来源
    Source(Box<ParsedSource>),
    /// 需要换一个链接重新解析（稿件的 `redirect_url`，例如跳转到番剧）
    Redirect(String),
    /// 互动视频，等待用户确认后增量探查
    Interactive(video::Interactive),
}

/// 跟随跳转的上限。
const MAX_HOPS: usize = 4;

fn unsupported(kind: LinkKind) -> CoreError {
    CoreError::new(
        ErrorCode::ParseUnsupported,
        format!("parser for {kind} not implemented yet"),
    )
    .with("link_kind", kind.as_str())
}

/// 解析一条链接。短链、活动页、稿件跳转都会被跟随，稿件跳转记进 `ParsedSource::redirects`。
///
/// # Errors
///
/// 无法识别的链接（`ARG_INVALID_URL`）、跳转次数过多（`PARSE_UNSUPPORTED`）、各 parser 的错误。
pub async fn parse(api: &ApiClient, url: &str, opts: &ParseOptions) -> Result<Outcome, CoreError> {
    let mut url = url.trim().to_owned();
    let mut redirects = Vec::new();
    for _ in 0..MAX_HOPS {
        let link = crate::url::recognize(&url).map_err(|e| {
            CoreError::new(ErrorCode::ArgInvalidUrl, e.to_string()).with("url", url.as_str())
        })?;
        let outcome = match &link.target {
            LinkTarget::ShortLink => {
                url = redirect::expand_short(api, &url).await?;
                continue;
            }
            LinkTarget::Festival => {
                url = redirect::expand_festival(api, &url).await?;
                continue;
            }
            LinkTarget::Video { video, .. } => video::parse(api, &url, video, opts).await?,
            LinkTarget::Bangumi { target } => bangumi::parse(api, target).await?,
            LinkTarget::Cheese { target } => cheese::parse(api, target).await?,
            LinkTarget::Lesson {
                course_id,
                lesson_id,
                item_id,
            } => lesson::parse(api, &url, *course_id, *lesson_id, *item_id).await?,
            LinkTarget::List { mid, list } => list::parse(api, &url, *mid, list, opts).await?,
            LinkTarget::Space { mid } => space::parse(api, &url, *mid, opts).await?,
            LinkTarget::Favlist { media_id, .. } => {
                favlist::parse(api, &url, *media_id, opts).await?
            }
            LinkTarget::Popular { weekly_number } => {
                popular::parse(api, &url, *weekly_number).await?
            }
            LinkTarget::WatchLater => watch_later::parse(api, &url, opts).await?,
            LinkTarget::History => history::parse(api, &url, opts).await?,
            other => return Err(unsupported(other.kind())),
        };
        match outcome {
            Outcome::Redirect(to) => {
                redirects.push(to.clone());
                url = to;
            }
            Outcome::Source(mut src) => {
                src.redirects = redirects;
                return Ok(Outcome::Source(src));
            }
            Outcome::Interactive(_) => return Ok(outcome),
        }
    }
    Err(CoreError::new(ErrorCode::ParseUnsupported, "too many redirects").with("url", url))
}

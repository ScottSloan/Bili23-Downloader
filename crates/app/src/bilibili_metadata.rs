//! 元数据来源：B 站（[`MetadataProvider`] 的第一个实现）。重新解析条目所在的稿件、季或课程，
//! 与下载时用同样的规则得出分组、快照、NFO 与 JSON。

use std::collections::BTreeMap;

use bili23_api::endpoints::{
    AUDIO_PAGE, BANGUMI_EP_PAGE, BANGUMI_SS_PAGE, CHEESE_PAGE, LESSON_PAGE, VIDEO_PAGE,
};
use bili23_api::net::ApiClient;
use bili23_api::parse::{Outcome, ParseOptions, video::Interactive};
use bili23_domain::{
    ContentKind, CoreError, ErrorCode, FileRole, LessonIds, MediaMeta, ParsedItem, ParsedSource,
    SourceKey, Tags, TagsStatus,
};
use bili23_library::metadata::{
    Answer, Fetched, Fetching, MetadataProvider, RefreshItem, Rendered,
};
use bili23_naming::Value as NValue;
use tokio::sync::OnceCell;

use crate::library_meta::{Source, groups_of, item_meta};
use crate::session::source_key;

const SEASON: &str = "bili:pgc:season:";
const COURSE: &str = "bili:cheese:season:";

/// B 站。
pub(crate) struct Bilibili {
    /// 接口客户端（全局节流在其中）
    pub(crate) api: ApiClient,
    /// 写日期用的时区
    pub(crate) tz: jiff::tz::TimeZone,
}

fn unsupported(why: &str) -> CoreError {
    CoreError::new(ErrorCode::ParseUnsupported, "cannot be refreshed").with("reason", why)
}

/// 条目所在的季（组键 `{prefix}{id}`）。
fn season_of(item: &RefreshItem, prefix: &str) -> Option<u64> {
    item.groups
        .iter()
        .find_map(|g| g.strip_prefix(prefix)?.parse().ok())
}

/// 解析用的链接与选项。
fn link_of(item: &RefreshItem) -> Result<(String, ParseOptions), CoreError> {
    let mut opts = ParseOptions::default();
    let key = item
        .key
        .as_ref()
        .ok_or_else(|| unsupported("unknown_key"))?;
    let url = match key {
        SourceKey::UgcPart { aid, .. } | SourceKey::UgcArchive { aid } => {
            // 稿件在合集里时，只要它自己
            opts.target_bvid = bili23_api::bvid::aid_to_bvid(*aid);
            let id = opts
                .target_bvid
                .clone()
                .unwrap_or_else(|| format!("av{aid}"));
            format!("{VIDEO_PAGE}{id}")
        }
        SourceKey::UgcBvid { .. } => return Err(unsupported("unknown_key")),
        SourceKey::PgcEpisode { ep_id } => season_of(item, SEASON).map_or_else(
            || format!("{BANGUMI_EP_PAGE}{ep_id}"),
            |ss| format!("{BANGUMI_SS_PAGE}{ss}"),
        ),
        SourceKey::CheeseEpisode { ep_id } => season_of(item, COURSE).map_or_else(
            || format!("{CHEESE_PAGE}ep{ep_id}"),
            |ss| format!("{CHEESE_PAGE}ss{ss}"),
        ),
        SourceKey::LessonSection { .. } => {
            // 早期版本登记的条目没有记下课程链接需要的编号
            let LessonIds {
                course_id,
                lesson_id,
                item_id,
                ..
            } = item
                .meta
                .lesson
                .ok_or_else(|| unsupported("lesson_ids_missing"))?;
            format!("{LESSON_PAGE}?courseId={course_id}&lessonId={lesson_id}&itemId={item_id}")
        }
        SourceKey::Audio { sid } => format!("{AUDIO_PAGE}{sid}"),
    };
    Ok((url, opts))
}

impl MetadataProvider for Bilibili {
    fn id(&self) -> &'static str {
        "bilibili"
    }

    fn unit(&self, item: &RefreshItem) -> Result<String, CoreError> {
        let (url, _) = link_of(item)?;
        Ok(match item.key {
            // 同一课程的各节课链接不同，返回的都是整个课程
            Some(SourceKey::LessonSection { course_id, .. }) => format!("lesson:{course_id}"),
            _ => url,
        })
    }

    fn fetch(&self, lead: RefreshItem) -> Fetching<'_, Box<dyn Answer>> {
        Box::pin(async move {
            let (url, opts) = link_of(&lead)?;
            let answer: Box<dyn Answer> =
                match bili23_api::parse::parse(&self.api, &url, &opts).await? {
                    Outcome::Source(src) => Box::new(Parsed::new(self, &src)),
                    Outcome::Interactive(i) => Box::new(Graph(i)),
                    // `parse` 会跟随跳转，不会返回这一种
                    Outcome::Redirect(_) => return Err(unsupported("redirect")),
                };
            Ok(answer)
        })
    }
}

/// 解析结果中的一个条目。
struct Entry {
    item: ParsedItem,
    meta: Option<serde_json::Value>,
    vars: BTreeMap<String, NValue>,
}

impl Entry {
    fn source(&self) -> Source<'_> {
        Source::parsed(&self.vars, self.meta.as_ref(), &self.item)
    }
}

/// 稿件、季或课程的解析结果。
struct Parsed {
    api: ApiClient,
    tz: jiff::tz::TimeZone,
    entries: Vec<(SourceKey, Entry)>,
    /// 稿件的标签：同一稿件的各分P共用，只请求一次
    tags: OnceCell<Tags>,
}

impl Parsed {
    fn new(provider: &Bilibili, src: &ParsedSource) -> Self {
        let entries = src
            .root
            .items()
            .into_iter()
            .filter_map(|it| {
                let meta = it.meta.and_then(|i| src.metas.get(i).cloned());
                let mut vars: BTreeMap<String, NValue> = it
                    .titles
                    .iter()
                    .filter_map(|(k, v)| Some((k.clone(), NValue::text(v.clone())?)))
                    .collect();
                if let Some(t) = NValue::text(src.title.clone()) {
                    vars.insert("source_title".into(), t);
                }
                if let Some(id) = meta
                    .as_ref()
                    .and_then(|m| m.get("season_id"))
                    .and_then(crate::naming_ops::from_json)
                {
                    vars.insert("season_id".into(), id);
                }
                Some((
                    source_key(it)?,
                    Entry {
                        item: it.clone(),
                        meta,
                        vars,
                    },
                ))
            })
            .collect();
        Self {
            api: provider.api.clone(),
            tz: provider.tz.clone(),
            entries,
            tags: OnceCell::new(),
        }
    }

    fn find(&self, item: &RefreshItem) -> Option<&Entry> {
        let key = item.key.as_ref()?;
        if let Some((_, e)) = self.entries.iter().find(|(k, _)| k == key) {
            return Some(e);
        }
        // 单P稿件的 UP 主替换过视频：稿件还在，cid 变了，仍然对得上。
        // 多P稿件删得只剩一个分P时不能这样对应：剩下的是另一个分P
        let SourceKey::UgcPart { aid, .. } = key else {
            return None;
        };
        if !was_single(item, *aid) {
            return None;
        }
        let mut same = self.entries.iter().filter(|(_, e)| e.item.aid == *aid);
        match (same.next(), same.next()) {
            (Some((_, e)), None) => Some(e),
            _ => None,
        }
    }
}

/// 登记时确实是单P稿件的条目：没有分P号，也不属于多P稿件的组。早期登记、收编进来的没有页面地址，
/// 不知道原来有几个分P，不算。
fn was_single(item: &RefreshItem, aid: u64) -> bool {
    let archive = format!("bili:ugc:archive:{aid}");
    !item.meta.url.is_empty() && item.meta.sort_no == 0 && !item.groups.contains(&archive)
}

/// 只确定到稿件的条目：用稿件本身的标题，不归到某一个分P。
fn archive_level(e: &Entry) -> (String, ParsedItem) {
    let mut item = e.item.clone();
    let title = item
        .titles
        .get("parent_title")
        .unwrap_or(&item.title)
        .clone();
    item.part_number = 0;
    item.duration = 0;
    (title, item)
}

impl Answer for Parsed {
    fn keys(&self) -> Vec<SourceKey> {
        self.entries.iter().map(|(k, _)| k.clone()).collect()
    }

    fn get(&self, item: &RefreshItem) -> Option<Fetched> {
        let key = item.key.as_ref()?;
        let kind = key.content_kind();
        if let SourceKey::UgcArchive { aid } = key {
            let e = self
                .entries
                .iter()
                .map(|(_, e)| e)
                .find(|e| e.item.aid == *aid)?;
            let (title, archive) = archive_level(e);
            let src = Source::parsed(&e.vars, e.meta.as_ref(), &archive);
            return Some(Fetched {
                title: Some(title),
                meta: describe(item_meta(kind, src), e),
                groups: groups_of(kind, src),
            });
        }
        let e = self.find(item)?;
        let mut groups = groups_of(kind, e.source());
        for g in &mut groups {
            // 稿件的组：这里解析的就是这个稿件，简介可以采用
            if g.group_key.starts_with("bili:ugc:archive:") {
                g.meta = describe(std::mem::take(&mut g.meta), e);
            }
        }
        let meta = item_meta(kind, e.source());
        Some(Fetched {
            title: Some(e.item.title.clone()),
            meta: if kind == ContentKind::Ugc {
                describe(meta, e)
            } else {
                meta
            },
            groups,
        })
    }

    fn render<'a>(&'a self, item: &'a RefreshItem) -> Fetching<'a, Rendered> {
        Box::pin(async move {
            let mut out = Rendered::new();
            // 只确定到稿件的是收编进来的，它的 NFO 与 JSON 不是本程序写的
            let Some((key, e)) = item.key.as_ref().and_then(|k| Some((k, self.find(item)?))) else {
                return Ok(out);
            };
            let tags = if key.content_kind() == ContentKind::Ugc && !e.item.bvid.is_empty() {
                self.tags
                    .get_or_try_init(|| bili23_api::extras::tags(&self.api, &e.item.bvid))
                    .await?
                    .clone()
            } else {
                Tags {
                    status: TagsStatus::Empty,
                    details: Vec::new(),
                }
            };
            let meta = e.meta.clone().unwrap_or(serde_json::Value::Null);
            let mut parsed = e.item.clone();
            if let SourceKey::UgcPart { cid, .. } = key {
                // 文件里记的是下载时的那一份视频
                parsed.cid = *cid;
            }
            let key = key.to_string();
            let input = bili23_media::metadata::MetadataInput {
                source_key: &key,
                title: &e.item.title,
                item: &parsed,
                meta: &meta,
                tags: &tags,
                description: None,
                tz: &self.tz,
            };
            for f in bili23_media::metadata::to_nfo(&input) {
                let role = match f.kind {
                    bili23_media::metadata::NfoKind::Item => FileRole::Nfo,
                    bili23_media::metadata::NfoKind::TvShow => FileRole::TvshowNfo,
                };
                out.insert(role, f.contents);
            }
            out.insert(FileRole::InfoJson, bili23_media::metadata::to_json(&input));
            Ok(out)
        })
    }
}

/// 补上稿件的简介：[`item_meta`] 对合集里的条目不采用简介（共用打开的那个稿件的元数据），
/// 而这里打开的就是条目自己的稿件。
fn describe(mut meta: MediaMeta, e: &Entry) -> MediaMeta {
    if let Some(d) = e
        .meta
        .as_ref()
        .and_then(|m| m.get("description"))
        .and_then(serde_json::Value::as_str)
    {
        d.clone_into(&mut meta.description);
    }
    meta
}

/// 互动视频：各节点的标题在剧情图里，不重新探查；只更新稿件级的信息。
struct Graph(Interactive);

impl Answer for Graph {
    fn keys(&self) -> Vec<SourceKey> {
        Vec::new()
    }

    fn get(&self, item: &RefreshItem) -> Option<Fetched> {
        match item.key {
            Some(SourceKey::UgcPart { aid, .. } | SourceKey::UgcArchive { aid })
                if aid == self.0.aid => {}
            _ => return None,
        }
        let parsed = ParsedItem {
            aid: self.0.aid,
            bvid: self.0.bvid.clone(),
            cover: self.0.cover.clone(),
            pubtime: self.0.pubtime,
            content: ContentKind::Ugc,
            ..ParsedItem::default()
        };
        let vars = BTreeMap::new();
        let src = Source::parsed(&vars, Some(&self.0.meta), &parsed);
        Some(Fetched {
            title: None,
            meta: item_meta(ContentKind::Ugc, src),
            groups: Vec::new(),
        })
    }

    fn render<'a>(&'a self, _: &'a RefreshItem) -> Fetching<'a, Rendered> {
        Box::pin(async { Ok(Rendered::new()) })
    }
}

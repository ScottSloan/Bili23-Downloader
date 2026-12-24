//! 元数据文件：JSON 元数据与 NFO（P3 清单第 8 项、Q10；R6 §1.5；草案 03 §9）。
//!
//! - **JSON**：顶层带 `schema_version` 与 `source_key`；ID、标题、时间、UP 主等字段名沿用 2.x（`metadata.py:83-89`
//!   是 `asdict(Episode)`），另加 `tags` / `tag_details` / `tags_status` / `category`（R6 §1.5）；`description`
//!   缺失时输出空串；番剧、课堂的季级信息放在 `series` 中；
//! - **NFO**：按 Kodi / Jellyfin 规范（ADR-001 仅参考）。投稿为 `movie`；番剧、课堂、会员购课程为
//!   `episodedetails`，另有组级的 `tvshow.nfo`（是否写入由调用方根据文件是否已存在决定，草案 03 §2 的组级文件）。
//!   除常规的 bvid / `ep_id` / `season_id` 外，都写 `<uniqueid type="bili23">{source_key}</uniqueid>`，
//!   文本一律 XML 转义（#498：2.x 只转义了部分字段）。
//!
//! 时间按调用方给出的时区换算日期（W3：默认系统本地时区，由 `bili23-platform` 读取后传入）。

use std::fmt::Write as _;

use bili23_domain::{ContentKind, ParsedItem, Tags};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Map, Value, json};

/// JSON 元数据的 schema 版本。
pub const JSON_SCHEMA_VERSION: u32 = 1;

/// 生成元数据所需的输入。
#[derive(Debug, Clone, Copy)]
pub struct MetadataInput<'a> {
    /// 来源键的规范字符串
    pub source_key: &'a str,
    /// 展示标题（任务标题，2.x `Basic.show_title`）
    pub title: &'a str,
    /// 条目
    pub item: &'a ParsedItem,
    /// 条目引用的元数据快照（稿件级 / 季级 / 课程级；没有时传 `Value::Null`）
    pub meta: &'a Value,
    /// 标签
    pub tags: &'a Tags,
    /// 按当前 bvid 重新取得的简介（合集条目，#498）；`None` 时用快照中的简介
    pub description: Option<&'a str>,
    /// 换算日期用的时区
    pub tz: &'a TimeZone,
}

impl MetadataInput<'_> {
    fn description(&self) -> String {
        self.description
            .map(str::to_owned)
            .or_else(|| {
                self.meta
                    .get("description")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_default()
    }

    fn uploader(&self) -> Option<(String, u64, String)> {
        if let Some(u) = &self.item.uploader
            && !u.name.is_empty()
        {
            return Some((u.name.clone(), u.uid, String::new()));
        }
        let name = self.meta.get("uploader").and_then(Value::as_str)?;
        if name.is_empty() {
            return None;
        }
        Some((
            name.to_owned(),
            num(self.meta.get("uploader_uid")),
            self.meta
                .get("uploader_face")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        ))
    }

    fn date(&self, ts: i64) -> Option<(String, i16)> {
        if ts <= 0 {
            return None;
        }
        let d = self.tz.to_datetime(Timestamp::from_second(ts).ok()?).date();
        Some((d.strftime("%Y-%m-%d").to_string(), d.year()))
    }

    fn season_title(&self) -> String {
        ["season_title", "series_title", "collection_title"]
            .iter()
            .find_map(|k| self.item.titles.get(*k).filter(|t| !t.is_empty()).cloned())
            .or_else(|| {
                self.meta
                    .get("series_title")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_default()
    }
}

/// 数字字段：数字或数字字符串都接受，其余为 0。
fn num(v: Option<&Value>) -> u64 {
    match v {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(Value::String(s)) => s.parse().unwrap_or(0),
        _ => 0,
    }
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

const fn is_episodic(kind: ContentKind) -> bool {
    matches!(
        kind,
        ContentKind::Pgc | ContentKind::Cheese | ContentKind::Lesson
    )
}

/// JSON 元数据（缩进 2 个空格，非 ASCII 字符原样输出）。
pub fn to_json(input: &MetadataInput<'_>) -> String {
    let it = input.item;
    let mut m = Map::new();
    m.insert("schema_version".into(), json!(JSON_SCHEMA_VERSION));
    m.insert("source_key".into(), json!(input.source_key));
    m.insert("content_kind".into(), json!(it.content.as_str()));
    m.insert("title".into(), json!(input.title));
    let mut put_num = |k: &str, v: u64| {
        if v != 0 {
            m.insert(k.into(), json!(v));
        }
    };
    put_num("aid", it.aid);
    put_num("cid", it.cid);
    put_num("ep_id", it.ep_id);
    put_num("sid", it.sid);
    put_num("season_id", num(input.meta.get("season_id")));
    put_num("duration", it.duration);
    put_num("episode_number", it.episode_number);
    put_num("part_number", it.part_number);
    if !it.bvid.is_empty() {
        m.insert("bvid".into(), json!(it.bvid));
    }
    for (k, v) in [
        ("url", &it.url),
        ("cover", &it.cover),
        ("episode_plot", &it.episode_plot),
    ] {
        if !v.is_empty() {
            m.insert(k.into(), json!(v));
        }
    }
    if it.pubtime > 0 {
        m.insert("pubtime".into(), json!(it.pubtime));
        if let Some((date, _)) = input.date(it.pubtime) {
            m.insert("pubdate".into(), json!(date));
        }
    }
    if !it.titles.is_empty() {
        m.insert("titles".into(), json!(it.titles));
    }
    if let Some((name, uid, face)) = input.uploader() {
        m.insert("uploader".into(), json!(name));
        if uid != 0 {
            m.insert("uploader_uid".into(), json!(uid));
        }
        if !face.is_empty() {
            m.insert("uploader_face".into(), json!(face));
        }
    }
    // 空串与缺失的规则：一律输出键（R6 §1.5）
    m.insert("description".into(), json!(input.description()));
    m.insert("tags".into(), json!(input.tags.names()));
    m.insert("tag_details".into(), json!(input.tags.details));
    m.insert("tags_status".into(), json!(input.tags.status.as_str()));
    let tid = num(input.meta.get("tid"));
    let tid_v2 = num(input.meta.get("tid_v2"));
    if tid != 0 || tid_v2 != 0 {
        // 分区名称：接口只给数字 ID，名称留空（R6 §1.4 第 4 条）
        m.insert(
            "category".into(),
            json!({
                "id": tid,
                "name": Value::Null,
                "id_v2": (tid_v2 != 0).then_some(tid_v2),
                "name_v2": Value::Null,
            }),
        );
    }
    if is_episodic(it.content) {
        let mut s = Map::new();
        for k in [
            "season_id",
            "media_id",
            "series_title",
            "season_number",
            "areas",
            "styles",
            "premiered",
            "poster",
            "rating",
            "rating_votes",
        ] {
            if let Some(v) = input.meta.get(k).filter(|v| !v.is_null()) {
                s.insert(k.into(), v.clone());
            }
        }
        if !s.is_empty() {
            m.insert("series".into(), Value::Object(s));
        }
    }
    serde_json::to_string_pretty(&Value::Object(m)).unwrap_or_default()
}

/// XML 文本与属性转义。
pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // XML 1.0 不允许的控制字符直接丢弃
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

struct Xml(String);

impl Xml {
    fn new(root: &str) -> Self {
        Self(format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<{root}>\n"
        ))
    }

    fn el(&mut self, name: &str, text: &str) {
        let _ = writeln!(self.0, "  <{name}>{}</{name}>", xml_escape(text));
    }

    fn el_opt(&mut self, name: &str, text: &str) {
        if !text.is_empty() {
            self.el(name, text);
        }
    }

    fn uniqueid(&mut self, kind: &str, value: &str, default: bool) {
        if !value.is_empty() && value != "0" {
            let _ = writeln!(
                self.0,
                "  <uniqueid type=\"{}\" default=\"{default}\">{}</uniqueid>",
                xml_escape(kind),
                xml_escape(value)
            );
        }
    }

    fn raw(&mut self, line: &str) {
        self.0.push_str("  ");
        self.0.push_str(line);
        self.0.push('\n');
    }

    fn finish(mut self, root: &str) -> String {
        let _ = writeln!(self.0, "</{root}>");
        self.0
    }
}

/// NFO 文件的种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NfoKind {
    /// 与主文件同名的 `stem.nfo`
    Item,
    /// 组级的 `tvshow.nfo`（番剧、课堂、会员购课程；已存在时调用方不覆盖）
    TvShow,
}

/// 一个 NFO 文件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NfoFile {
    /// 种类
    pub kind: NfoKind,
    /// 内容
    pub contents: String,
}

fn runtime_minutes(duration: u64) -> String {
    if duration == 0 {
        String::new()
    } else {
        duration.div_ceil(60).to_string()
    }
}

fn dates(x: &mut Xml, input: &MetadataInput<'_>, ts: i64) {
    if let Some((date, year)) = input.date(ts) {
        x.el("premiered", &date);
        x.el("year", &year.to_string());
    }
}

/// 生成 NFO。音频条目不生成（2.x 也只对投稿、番剧、课堂生成）。
#[allow(clippy::too_many_lines)] // 三种 NFO 的元素逐个列出，拆开反而不好对照 Kodi 的规范
pub fn to_nfo(input: &MetadataInput<'_>) -> Vec<NfoFile> {
    let it = input.item;
    match it.content {
        ContentKind::Ugc => {
            let mut x = Xml::new("movie");
            x.el("title", input.title);
            x.el("plot", &input.description());
            x.el_opt("runtime", &runtime_minutes(it.duration));
            dates(&mut x, input, it.pubtime);
            if let Some((name, uid, face)) = input.uploader() {
                x.raw("<actor>");
                x.raw(&format!("  <name>{}</name>", xml_escape(&name)));
                x.raw("  <role>UP主</role>");
                if uid != 0 {
                    x.raw(&format!(
                        "  <profile>https://space.bilibili.com/{uid}</profile>"
                    ));
                }
                if !face.is_empty() {
                    x.raw(&format!("  <thumb>{}</thumb>", xml_escape(&face)));
                }
                x.raw("</actor>");
            }
            for t in input.tags.names() {
                x.el("tag", &t);
            }
            x.el_opt("thumb", &it.cover);
            x.uniqueid("bvid", &it.bvid, true);
            x.uniqueid("bili23", input.source_key, false);
            vec![NfoFile {
                kind: NfoKind::Item,
                contents: x.finish("movie"),
            }]
        }
        ContentKind::Pgc | ContentKind::Cheese | ContentKind::Lesson => {
            let meta = input.meta;
            let genres = strings(meta.get("styles"));
            let countries = strings(meta.get("areas"));
            let director = input.uploader().map(|u| u.0).unwrap_or_default();
            let season_id = num(meta.get("season_id")).to_string();

            let mut t = Xml::new("tvshow");
            t.el("title", &input.season_title());
            t.el(
                "plot",
                meta.get("description")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            );
            dates(
                &mut t,
                input,
                i64::try_from(num(meta.get("premiered"))).unwrap_or(0),
            );
            t.el("studio", "Bilibili");
            t.el_opt("director", &director);
            for g in &genres {
                t.el("genre", g);
            }
            for c in &countries {
                t.el("country", c);
            }
            if let Some(score) = meta.get("rating").filter(|v| v.is_number()) {
                let votes = num(meta.get("rating_votes"));
                t.raw("<ratings>");
                t.raw("  <rating default=\"true\" max=\"10\" name=\"Bilibili\">");
                t.raw(&format!("    <value>{score}</value>"));
                t.raw(&format!("    <votes>{votes}</votes>"));
                t.raw("  </rating>");
                t.raw("</ratings>");
            }
            if let Some(p) = meta
                .get("poster")
                .and_then(Value::as_str)
                .filter(|p| !p.is_empty())
            {
                t.raw(&format!(
                    "<thumb aspect=\"poster\">{}</thumb>",
                    xml_escape(p)
                ));
            }
            t.uniqueid("season_id", &season_id, true);

            let mut e = Xml::new("episodedetails");
            e.el(
                "title",
                if it.title.is_empty() {
                    input.title
                } else {
                    &it.title
                },
            );
            e.el("plot", &it.episode_plot);
            e.el_opt("runtime", &runtime_minutes(it.duration));
            dates(&mut e, input, it.pubtime);
            // Kodi 的单集只认 `<aired>`，不认 `<premiered>`
            if let Some((date, _)) = input.date(it.pubtime) {
                e.el("aired", &date);
            }
            e.el("studio", "Bilibili");
            if it.episode_number != 0 {
                // 每一季（每门课程）各有一份 `tvshow.nfo`，在媒体服务器里各是一部剧，所以总是第 1 季；
                // 不写时 Jellyfin 会把文件名里认不出集号的剧集归到"未知季"
                e.el("season", "1");
                e.el("episode", &it.episode_number.to_string());
            }
            e.el_opt("director", &director);
            for g in &genres {
                e.el("genre", g);
            }
            for c in &countries {
                e.el("country", c);
            }
            e.el_opt("thumb", &it.cover);
            e.uniqueid("ep_id", &it.ep_id.to_string(), true);
            e.uniqueid("season_id", &season_id, false);
            e.uniqueid("bili23", input.source_key, false);
            vec![
                NfoFile {
                    kind: NfoKind::TvShow,
                    contents: t.finish("tvshow"),
                },
                NfoFile {
                    kind: NfoKind::Item,
                    contents: e.finish("episodedetails"),
                },
            ]
        }
        ContentKind::Audio => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bili23_domain::{TagDetail, TagKind, Uploader};

    fn tags(names: &[&str]) -> Tags {
        Tags::from_details(
            names
                .iter()
                .map(|n| TagDetail {
                    id: 7,
                    name: (*n).into(),
                    kind: TagKind::Topic,
                    raw_type: Some("topic".into()),
                })
                .collect(),
        )
    }

    fn ugc() -> ParsedItem {
        ParsedItem {
            title: "P1".into(),
            aid: 170_001,
            bvid: "BV17x411w7KC".into(),
            cid: 279_786,
            duration: 61,
            pubtime: 1_700_000_000,
            cover: "http://i0.hdslb.com/a.jpg".into(),
            url: "https://www.bilibili.com/video/BV17x411w7KC".into(),
            ..ParsedItem::default()
        }
    }

    /// 用 quick-xml 完整解析一遍，确认是合法的 XML，并取出某个元素的全部文本（实体引用还原）。
    fn texts(xml: &str, tag: &str) -> Vec<String> {
        use quick_xml::events::Event;
        let mut r = quick_xml::Reader::from_str(xml);
        let mut out = Vec::new();
        let mut cur: Option<String> = None;
        loop {
            match r.read_event().expect("合法的 XML") {
                Event::Start(e) => cur = (e.name().0 == tag).then(String::new),
                Event::Text(t) => {
                    if let Some(c) = cur.as_mut() {
                        c.push_str(&t.xml10_content());
                    }
                }
                Event::GeneralRef(g) => {
                    let name = g.xml10_content();
                    let ch = match name.as_ref() {
                        "amp" => "&",
                        "lt" => "<",
                        "gt" => ">",
                        "quot" => "\"",
                        "apos" => "'",
                        other => panic!("未知的实体引用 {other}"),
                    };
                    if let Some(c) = cur.as_mut() {
                        c.push_str(ch);
                    }
                }
                Event::End(_) => {
                    if let Some(c) = cur.take() {
                        out.push(c);
                    }
                }
                Event::Eof => break,
                _ => {}
            }
        }
        out
    }

    #[test]
    fn ugc_json_and_nfo_escape_and_tags() {
        let meta = json!({"description": "a < b & c", "tid": 17, "tid_v2": 2001,
            "uploader": "UP <主>", "uploader_uid": 42, "uploader_face": "f&g"});
        let tz = TimeZone::fixed(jiff::tz::offset(8));
        let item = ugc();
        let t = tags(&["标签<1>", "R&B"]);
        let input = MetadataInput {
            source_key: "bili:ugc:170001:279786",
            title: "标题 & 副标题",
            item: &item,
            meta: &meta,
            tags: &t,
            description: None,
            tz: &tz,
        };
        let v: Value = serde_json::from_str(&to_json(&input)).unwrap();
        assert_eq!(v["schema_version"], 1);
        assert_eq!(v["source_key"], "bili:ugc:170001:279786");
        assert_eq!(v["tags"], json!(["标签<1>", "R&B"]));
        assert_eq!(v["tag_details"][0]["kind"], "topic");
        assert_eq!(v["tags_status"], "ok");
        assert_eq!(v["description"], "a < b & c");
        assert_eq!(
            v["category"],
            json!({"id": 17, "name": null, "id_v2": 2001, "name_v2": null})
        );
        assert_eq!(v["pubdate"], "2023-11-15");
        assert_eq!(v["uploader_uid"], 42);
        assert!(v.get("series").is_none());
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys[0], "schema_version");

        let nfo = to_nfo(&input);
        assert_eq!(nfo.len(), 1);
        assert_eq!(nfo[0].kind, NfoKind::Item);
        let x = &nfo[0].contents;
        assert_eq!(texts(x, "plot"), ["a < b & c"]);
        assert_eq!(texts(x, "title"), ["标题 & 副标题"]);
        assert_eq!(texts(x, "tag"), ["标签<1>", "R&B"]);
        assert_eq!(texts(x, "name"), ["UP <主>"]);
        assert_eq!(texts(x, "runtime"), ["2"]);
        assert_eq!(texts(x, "premiered"), ["2023-11-15"]);
        assert_eq!(
            texts(x, "uniqueid"),
            ["BV17x411w7KC", "bili:ugc:170001:279786"]
        );
        assert!(x.contains(
            "<uniqueid type=\"bili23\" default=\"false\">bili:ugc:170001:279786</uniqueid>"
        ));
    }

    #[test]
    fn collection_description_override_and_empty_values() {
        // #498：合集条目用按当前 bvid 重查的简介，快照中的（入口稿件的）简介不用
        let meta = json!({"description": "入口稿件的简介"});
        let tz = TimeZone::UTC;
        let mut item = ugc();
        item.pubtime = 0;
        item.duration = 0;
        item.uploader = Some(Uploader {
            name: "条目作者".into(),
            uid: 0,
        });
        let input = MetadataInput {
            source_key: "k",
            title: "t",
            item: &item,
            meta: &meta,
            tags: &Tags::unavailable(),
            description: Some(""),
            tz: &tz,
        };
        let v: Value = serde_json::from_str(&to_json(&input)).unwrap();
        assert_eq!(v["description"], "");
        assert_eq!(v["tags"], json!([]));
        assert_eq!(v["tags_status"], "unavailable");
        assert!(v.get("pubtime").is_none() && v.get("category").is_none());
        assert_eq!(v["uploader"], "条目作者");
        assert!(v.get("uploader_uid").is_none());
        let x = &to_nfo(&input)[0].contents;
        assert_eq!(texts(x, "plot"), [""]);
        assert!(!x.contains("<premiered>") && !x.contains("<runtime>") && !x.contains("<tag>"));
    }

    #[test]
    fn episodic_has_tvshow_and_episode() {
        let meta = json!({"season_id": 33415, "series_title": "名侦探柯南", "styles": ["推理", "Bilibili Anime"],
            "areas": ["日本"], "premiered": 1_000_000_000, "description": "季简介 & 更多", "poster": "p.jpg",
            "rating": 9.8, "rating_votes": 1234, "uploader": "<官方>"});
        let mut titles = std::collections::BTreeMap::new();
        titles.insert("season_title".to_owned(), "名侦探柯南（中配）".to_owned());
        let item = ParsedItem {
            title: "第1话".into(),
            ep_id: 330_798,
            episode_number: 1,
            episode_plot: "云霄飞车 <杀人事件>".into(),
            duration: 1440,
            pubtime: 1_500_000_000,
            content: ContentKind::Pgc,
            titles,
            ..ParsedItem::default()
        };
        let tz = TimeZone::fixed(jiff::tz::offset(8));
        let input = MetadataInput {
            source_key: "bili:pgc:ep:330798",
            title: "名侦探柯南 第1话",
            item: &item,
            meta: &meta,
            tags: &Tags::from_details(vec![]),
            description: None,
            tz: &tz,
        };
        let files = to_nfo(&input);
        assert_eq!(
            files.iter().map(|f| f.kind).collect::<Vec<_>>(),
            [NfoKind::TvShow, NfoKind::Item]
        );
        let show = &files[0].contents;
        assert_eq!(texts(show, "title"), ["名侦探柯南（中配）"]);
        assert_eq!(texts(show, "plot"), ["季简介 & 更多"]);
        assert_eq!(texts(show, "genre"), ["推理", "Bilibili Anime"]);
        assert_eq!(texts(show, "director"), ["<官方>"]);
        assert_eq!(texts(show, "value"), ["9.8"]);
        assert_eq!(texts(show, "premiered"), ["2001-09-09"]);
        assert_eq!(texts(show, "uniqueid"), ["33415"]);
        let ep = &files[1].contents;
        assert_eq!(texts(ep, "plot"), ["云霄飞车 <杀人事件>"]);
        assert_eq!(texts(ep, "premiered"), ["2017-07-14"]);
        assert_eq!(texts(ep, "aired"), ["2017-07-14"]);
        assert_eq!(texts(ep, "season"), ["1"]);
        assert_eq!(texts(ep, "episode"), ["1"]);
        assert_eq!(texts(ep, "runtime"), ["24"]);
        assert_eq!(
            texts(ep, "uniqueid"),
            ["330798", "33415", "bili:pgc:ep:330798"]
        );
        let v: Value = serde_json::from_str(&to_json(&input)).unwrap();
        assert_eq!(v["series"]["season_id"], 33415);
        assert_eq!(v["tags_status"], "empty");
        assert_eq!(v["ep_id"], 330_798);
        // 音频不生成 NFO
        let audio = ParsedItem {
            content: ContentKind::Audio,
            ..ParsedItem::default()
        };
        assert!(
            to_nfo(&MetadataInput {
                item: &audio,
                ..input
            })
            .is_empty()
        );
        assert_eq!(xml_escape("a\u{1}b'\""), "ab&apos;&quot;");
    }
}

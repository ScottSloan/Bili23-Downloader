//! 接管已有文件（草案 03 §9；ADR-002 §3）：**只读**扫描用户指定的目录，识别出来源条目后登记进媒体库。
//! 不读取 2.x 的数据库，也不修改、移动任何文件。界面在 L2（P6）。
//!
//! 文件按"目录 + 文件名主干"成组：主文件（`mp4` / `mkv` / `m4a` / `mp3` / `flac` / `flv`……）的主干，
//! 以及以 `主干.` 开头的附加文件（弹幕、字幕、封面、NFO、JSON）。没有主文件时，以 NFO 或 JSON 为锚点，
//! 登记为 `attachments_only` 变体。
//!
//! 识别的优先级：
//! 1. 3.x 自己写入的 SourceKey（JSON 顶层的 `source_key`、NFO 的 `<uniqueid type="bili23">`）；
//! 2. 2.x 的 JSON 元数据（`attribute` 位 + `aid` / `bvid` / `cid` / `ep_id` / `sid`）；
//! 3. NFO 的 bvid + 弹幕 XML 的 `<chatid>`（cid）→ 确定到分P；
//! 4. 只有 NFO 的 bvid → 稿件级 `bili:ugc:{aid}`，计入"分P未确定"。NFO 只有 `ep_id` 时按番剧处理；
//! 5. 主文件里记的来源键（3.x 的产物），用于没有附加文件的情况。
//!
//! 变体的画质、编码由 ffprobe 读出的内容推断（[`bili23_domain::infer_profile`]）；没有 ffprobe 时只有
//! 扩展名对应的种类与容器，其余未知，以后查看媒体信息时再补上。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;

use bili23_domain::{
    ContentKind, CoreError, FileRole, MediaInfo, MediaItemId, SourceKey, VariantKind,
    VariantProfile,
};
use bili23_store::sqlite::rusqlite::{self, params};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::check::Progress;
use crate::media_info::{PROBES, save_media_info};
use crate::ports::{MediaProbe, VolumeId};
use crate::{
    Changes, Library, RootRow, Stat, ensure_item, ensure_root, err, join_err, load_roots, rel_of,
    stat_file, upsert_file,
};

const MAIN_EXTS: &[&str] = &["mp4", "mkv", "m4a", "mp3", "flac", "flv", "mov", "webm"];
const AUDIO_EXTS: &[&str] = &["m4a", "mp3", "flac"];
const DANMAKU_QUALIFIERS: &[&str] = &["弹幕", "彈幕", "danmaku"];

/// BV 号 → av 号（由调用方提供：算法在 `bili23-api`，library 不依赖它）。
pub type BvidToAid = fn(&str) -> Option<u64>;

pub use bili23_domain::AdoptReport;

/// 一组文件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileGroup {
    /// 文件名主干
    pub stem: String,
    /// 主文件
    pub main: Option<PathBuf>,
    /// 附加文件
    pub sidecars: Vec<PathBuf>,
}

/// 识别结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identified {
    /// 来源键
    pub key: SourceKey,
    /// 只确定到稿件级
    pub part_unresolved: bool,
    /// 哪些附加文件是元数据 JSON（其余 JSON 按弹幕处理）
    pub info_json: BTreeSet<PathBuf>,
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn ext_of(p: &Path) -> String {
    p.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// 把一个目录中的文件分组（不递归）。
pub fn group_files(files: &[PathBuf]) -> Vec<FileGroup> {
    let mut used = BTreeSet::new();
    let mut groups = Vec::new();
    let mut mains: Vec<&PathBuf> = files
        .iter()
        .filter(|p| MAIN_EXTS.contains(&ext_of(p).as_str()))
        .collect();
    // 主干长的先处理，避免 `a.mp4` 抢走 `a.b.mp4` 的附加文件
    mains.sort_by_key(|p| std::cmp::Reverse(name_of(p).len()));
    for m in mains {
        let stem = m
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let prefix = format!("{stem}.");
        let sidecars: Vec<PathBuf> = files
            .iter()
            .filter(|p| *p != m && !used.contains(*p) && !MAIN_EXTS.contains(&ext_of(p).as_str()))
            .filter(|p| name_of(p).starts_with(&prefix))
            .cloned()
            .collect();
        used.insert(m.clone());
        used.extend(sidecars.iter().cloned());
        groups.push(FileGroup {
            stem,
            main: Some(m.clone()),
            sidecars,
        });
    }
    // 没有主文件的：以 NFO（不含 tvshow.nfo）为锚点，再以 JSON 为锚点
    for anchor_ext in ["nfo", "json"] {
        let anchors: Vec<PathBuf> = files
            .iter()
            .filter(|p| !used.contains(*p) && ext_of(p) == anchor_ext && name_of(p) != "tvshow.nfo")
            .cloned()
            .collect();
        for a in anchors {
            if used.contains(&a) {
                continue;
            }
            let name = name_of(&a);
            let mut stem = name[..name.len() - anchor_ext.len() - 1].to_owned();
            if anchor_ext == "json"
                && let Some(dot) = stem.rfind('.')
            {
                stem.truncate(dot);
            }
            let prefix = format!("{stem}.");
            let members: Vec<PathBuf> = files
                .iter()
                .filter(|p| !used.contains(*p) && name_of(p).starts_with(&prefix))
                .cloned()
                .collect();
            used.extend(members.iter().cloned());
            groups.push(FileGroup {
                stem,
                main: None,
                sidecars: members,
            });
        }
    }
    groups
}

fn uniqueid(nfo: &str, kind: &str) -> Option<String> {
    let mut rest = nfo;
    while let Some(i) = rest.find("<uniqueid") {
        rest = &rest[i..];
        let close = rest.find('>')?;
        let tag = &rest[..close];
        let body_end = rest.find("</uniqueid>")?;
        if tag.contains(&format!("type=\"{kind}\"")) {
            let v = rest[close + 1..body_end].trim();
            return (!v.is_empty()).then(|| v.to_owned());
        }
        rest = &rest[body_end + 11..];
    }
    None
}

fn chatid(xml: &str) -> Option<u64> {
    let s = xml.find("<chatid>")? + 8;
    let e = xml[s..].find("</chatid>")? + s;
    xml[s..e].trim().parse().ok()
}

fn json_u64(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(Value::as_u64).unwrap_or(0)
}

/// 2.x JSON 元数据 → 来源键（第 2 优先级）。2.x 的 `attribute` 位见 `parse/episode/tree.py:65-92`。
fn from_v2_json(v: &Value, bv: BvidToAid) -> Option<(SourceKey, bool)> {
    const BANGUMI: u64 = 1 << 1;
    const CHEESE: u64 = 1 << 2;
    const AUDIO: u64 = 1 << 16;
    const LESSON: u64 = 1 << 18;
    let attr = v.get("attribute")?.as_u64()?;
    let ep_id = json_u64(v, "ep_id");
    if attr & AUDIO != 0 {
        let sid = json_u64(v, "sid");
        return (sid > 0).then_some((SourceKey::Audio { sid }, false));
    }
    if attr & LESSON != 0 {
        return None; // 2.x 的 JSON 中没有课程与小节 ID
    }
    if attr & BANGUMI != 0 && ep_id > 0 {
        return Some((SourceKey::PgcEpisode { ep_id }, false));
    }
    if attr & CHEESE != 0 && ep_id > 0 {
        return Some((SourceKey::CheeseEpisode { ep_id }, false));
    }
    let mut aid = json_u64(v, "aid");
    if aid == 0 {
        aid = v
            .get("bvid")
            .and_then(Value::as_str)
            .and_then(bv)
            .unwrap_or(0);
    }
    let cid = json_u64(v, "cid");
    match (aid, cid) {
        (0, _) => None,
        (aid, 0) => Some((SourceKey::UgcArchive { aid }, true)),
        (aid, cid) => Some((SourceKey::UgcPart { aid, cid }, false)),
    }
}

/// 识别一组文件（读附加文件的内容，阻塞）。
pub fn identify(group: &FileGroup, bv: BvidToAid) -> Option<Identified> {
    let mut v3: Option<SourceKey> = None;
    let mut v2: Option<(SourceKey, bool)> = None;
    let mut nfo_bvid: Option<String> = None;
    let mut nfo_ep: Option<u64> = None;
    let mut cid: Option<u64> = None;
    let mut info_json = BTreeSet::new();
    for p in &group.sidecars {
        match ext_of(p).as_str() {
            "json" => {
                let Ok(text) = std::fs::read_to_string(p) else {
                    continue;
                };
                let Ok(v) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                if let Some(k) = v.get("source_key").and_then(Value::as_str) {
                    info_json.insert(p.clone());
                    if let Ok(k) = SourceKey::from_str(k) {
                        v3.get_or_insert(k);
                    }
                } else if v.get("attribute").is_some() {
                    info_json.insert(p.clone());
                    if v2.is_none() {
                        v2 = from_v2_json(&v, bv);
                    }
                }
            }
            "nfo" => {
                let Ok(text) = std::fs::read_to_string(p) else {
                    continue;
                };
                if let Some(k) =
                    uniqueid(&text, "bili23").and_then(|k| SourceKey::from_str(&k).ok())
                {
                    v3.get_or_insert(k);
                }
                nfo_bvid = nfo_bvid.or_else(|| uniqueid(&text, "bvid"));
                nfo_ep = nfo_ep.or_else(|| uniqueid(&text, "ep_id").and_then(|s| s.parse().ok()));
            }
            "xml" => {
                if let Ok(text) = std::fs::read_to_string(p) {
                    cid = cid.or_else(|| chatid(&text));
                }
            }
            _ => {}
        }
    }
    let (key, part_unresolved) = if let Some(k) = v3 {
        let unresolved = !k.is_item();
        (k, unresolved)
    } else if let Some(x) = v2 {
        x
    } else if let Some(aid) = nfo_bvid.as_deref().and_then(bv) {
        match cid {
            Some(cid) => (SourceKey::UgcPart { aid, cid }, false),
            None => (SourceKey::UgcArchive { aid }, true),
        }
    } else {
        (SourceKey::PgcEpisode { ep_id: nfo_ep? }, false)
    };
    Some(Identified {
        key,
        part_unresolved,
        info_json,
    })
}

/// 附加文件的角色。
pub fn sidecar_role(stem: &str, path: &Path, info_json: &BTreeSet<PathBuf>) -> Option<FileRole> {
    let name = name_of(path);
    let rest = name.strip_prefix(stem)?.strip_prefix('.')?;
    let (qualifier, ext) = match rest.rsplit_once('.') {
        Some((q, e)) => (q, e.to_lowercase()),
        None => ("", rest.to_lowercase()),
    };
    Some(match ext.as_str() {
        "nfo" => FileRole::Nfo,
        "json" if info_json.contains(path) => FileRole::InfoJson,
        "json" | "xml" => FileRole::Danmaku { format: ext },
        "ass" if DANMAKU_QUALIFIERS.contains(&qualifier) => FileRole::Danmaku { format: ext },
        "ass" | "srt" | "lrc" | "vtt" => FileRole::Subtitle {
            lang: if qualifier.is_empty() {
                "und".into()
            } else {
                qualifier.to_owned()
            },
            format: ext,
        },
        "jpg" | "jpeg" | "png" | "webp" | "avif" => FileRole::Cover,
        _ => return None,
    })
}

/// 扫描到的一组文件。
struct Planned {
    /// 附加文件里识别出的来源；没有时再看主文件里记的
    id: Option<Identified>,
    group: FileGroup,
}

/// 读过文件的一组。
struct Loaded {
    key: Option<SourceKey>,
    title: String,
    profile: VariantProfile,
    files: Vec<(PathBuf, FileRole, Stat)>,
    part_unresolved: bool,
    /// 主文件的媒体信息
    info: Option<MediaInfo>,
}

impl Planned {
    /// 判断是否登记过时看的文件：主文件，没有时取第一个附加文件。
    fn anchor(&self) -> Option<&PathBuf> {
        self.group.main.as_ref().or_else(|| {
            let id = self.id.as_ref()?;
            self.group
                .sidecars
                .iter()
                .find(|s| sidecar_role(&self.group.stem, s, &id.info_json).is_some())
        })
    }

    /// 取文件信息（阻塞）。
    fn load(self) -> Loaded {
        let mut files = Vec::new();
        let kind = match &self.group.main {
            Some(m) => {
                if let Ok(st) = stat_file(m) {
                    files.push((m.clone(), FileRole::Main, st));
                }
                if AUDIO_EXTS.contains(&ext_of(m).as_str()) {
                    VariantKind::AudioOnly
                } else {
                    VariantKind::Av
                }
            }
            None => VariantKind::AttachmentsOnly,
        };
        let none = BTreeSet::new();
        let info_json = self.id.as_ref().map_or(&none, |i| &i.info_json);
        for s in &self.group.sidecars {
            if let (Some(role), Ok(st)) =
                (sidecar_role(&self.group.stem, s, info_json), stat_file(s))
            {
                files.push((s.clone(), role, st));
            }
        }
        Loaded {
            profile: VariantProfile {
                container: self.group.main.as_deref().map(ext_of),
                ..VariantProfile::of_kind(kind)
            },
            title: self.group.stem,
            part_unresolved: self.id.as_ref().is_some_and(|i| i.part_unresolved),
            key: self.id.map(|i| i.key),
            files,
            info: None,
        }
    }
}

/// 扫描（阻塞）：递归列出目录，分组、识别。
fn scan(dir: &Path, bv: BvidToAid, cancel: &CancellationToken) -> Vec<Planned> {
    let mut planned = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        let mut files = Vec::new();
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                stack.push(e.path());
            } else if ft.is_file() {
                files.push(e.path());
            }
        }
        files.sort();
        for group in group_files(&files) {
            if cancel.is_cancelled() {
                return planned;
            }
            planned.push(Planned {
                id: identify(&group, bv),
                group,
            });
        }
    }
    planned
}

/// 读一组文件：文件信息，以及主文件的媒体信息与里面记的来源键。
async fn load(p: Planned, probe: Option<Arc<dyn MediaProbe>>) -> Result<Loaded, CoreError> {
    let main = p.group.main.clone();
    let mut l = tokio::task::spawn_blocking(move || p.load())
        .await
        .map_err(|e| join_err(&e))?;
    if let (Some(probe), Some(main)) = (probe, main) {
        // 读不了（没有 ffprobe、文件刚被删除）时仍按附加文件登记，只是画质未知
        l.info = probe.inspect(main).await.ok();
        if l.key.is_none()
            && let Some(k) = l
                .info
                .as_ref()
                .and_then(|i| i.source_key.as_deref())
                .and_then(|k| SourceKey::from_str(k).ok())
        {
            l.part_unresolved = !k.is_item();
            l.key = Some(k);
        }
    }
    Ok(l)
}

/// `path` 是否已经登记在某个版本或分组下。
fn is_known(
    conn: &rusqlite::Connection,
    roots: &[RootRow],
    path: &Path,
) -> Result<bool, CoreError> {
    for r in roots {
        let Some(rel) = rel_of(Path::new(&r.path), path) else {
            continue;
        };
        let known = conn
            .prepare_cached(
                "SELECT 1 FROM files f JOIN file_links l ON l.file_id = f.file_id
                 WHERE f.root_id = ?1 AND f.rel_path = ?2",
            )
            .and_then(|mut st| st.exists(params![r.root_id, rel]))
            .map_err(|e| err(&e))?;
        if known {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 登记一组文件，返回条目 ID。
fn register(
    tx: &rusqlite::Connection,
    l: &Loaded,
    key: &SourceKey,
    dir: &Path,
    vol: Option<&VolumeId>,
    now: i64,
) -> Result<MediaItemId, CoreError> {
    let kind: ContentKind = key.content_kind();
    let item_id = ensure_item(tx, &key.to_string(), kind, &l.title, now)?;
    tx.execute(
        "INSERT INTO variants (item_id, profile, completed_at, adopted) VALUES (?1, ?2, ?3, 1)",
        params![
            item_id.to_string(),
            serde_json::to_string(&l.profile).unwrap_or_default(),
            now
        ],
    )
    .map_err(|e| err(&e))?;
    let vid = tx.last_insert_rowid();
    for (path, role, st) in &l.files {
        let (root_id, root_path) = ensure_root(tx, path, dir, vol)?;
        let Some(rel) = rel_of(Path::new(&root_path), path) else {
            continue;
        };
        let fid = upsert_file(tx, root_id, &rel, role, st, now)?;
        tx.execute(
            "INSERT OR IGNORE INTO file_links (file_id, variant_id) VALUES (?1, ?2)",
            params![fid, vid],
        )
        .map_err(|e| err(&e))?;
        if *role == FileRole::Main
            && let Some(info) = &l.info
        {
            save_media_info(tx, fid, (st.size, st.mtime), info, now)?;
        }
    }
    Ok(item_id)
}

impl Library {
    /// 接管已有文件（`library.adopt`）。已经登记过的文件组跳过；重复执行不会重复登记。
    ///
    /// 给了 `probe` 时读每个新的主文件：补上画质与编码，没有附加文件的也能按文件里记的来源键识别。
    /// 取消时，已经读完的照常登记。
    ///
    /// # Errors
    ///
    /// 读写库失败。
    pub async fn adopt(
        &self,
        dir: &Path,
        bv: BvidToAid,
        probe: Option<Arc<dyn MediaProbe>>,
        cancel: &CancellationToken,
        progress: Progress<'_>,
    ) -> Result<(AdoptReport, Changes), CoreError> {
        let dir = dir.to_path_buf();
        let (d, tok) = (dir.clone(), cancel.clone());
        let volume = self.ports.volume.clone();
        let (planned, vol) =
            tokio::task::spawn_blocking(move || (scan(&d, bv, &tok), volume.volume_of(&d)))
                .await
                .map_err(|e| join_err(&e))?;
        let total = planned.len() as u64;
        let mut report = AdoptReport::default();
        let (fresh, known) = self
            .db
            .read(move |c| {
                let roots = load_roots(c)?;
                let mut fresh = Vec::new();
                let mut known = 0;
                for p in planned {
                    if let Some(a) = p.anchor()
                        && is_known(c, &roots, a)?
                    {
                        known += 1;
                    } else {
                        fresh.push(p);
                    }
                }
                Ok((fresh, known))
            })
            .await?;
        report.already_known = known;
        let mut done = u64::from(known);
        progress(done, total);

        let mut loaded = Vec::new();
        let mut running = tokio::task::JoinSet::new();
        let mut queue = fresh.into_iter();
        loop {
            while running.len() < PROBES && !cancel.is_cancelled() {
                let Some(p) = queue.next() else { break };
                running.spawn(load(p, probe.clone()));
            }
            let Some(r) = running.join_next().await else {
                break;
            };
            loaded.push(r.map_err(|e| join_err(&e))??);
            done += 1;
            progress(done, total);
        }
        report.cancelled = cancel.is_cancelled();

        let now = self.now();
        let (report, items) = self
            .db
            .write_tx(move |tx| {
                let mut items = BTreeMap::new();
                for l in &loaded {
                    let Some(key) = &l.key else {
                        report.unrecognized += 1;
                        continue;
                    };
                    if l.files.is_empty() {
                        continue;
                    }
                    let item_id = register(tx, l, key, &dir, vol.as_ref(), now)?;
                    report.registered += 1;
                    if l.part_unresolved {
                        report.part_unresolved += 1;
                    }
                    if l.info.as_ref().is_some_and(|i| i.damaged) {
                        report
                            .damaged
                            .push(l.files[0].0.to_string_lossy().into_owned());
                    }
                    items.insert(item_id.to_string(), item_id);
                }
                report.damaged.sort();
                Ok((report, items.into_values().collect::<Vec<_>>()))
            })
            .await?;
        Ok((
            report,
            Changes {
                items,
                ..Changes::default()
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bv(s: &str) -> Option<u64> {
        (s == "BV1GJ411x7h7").then_some(80_433_022)
    }

    #[test]
    fn grouping_and_roles() {
        let d = PathBuf::from("/x");
        let files: Vec<PathBuf> = [
            "a.mp4",
            "a.弹幕.ass",
            "a.zh-CN.srt",
            "a.nfo",
            "a.info.json",
            "a.jpg",
            "a.b.mp4",
            "a.b.nfo",
            "only.nfo",
            "only.弹幕.xml",
            "meta.info.json",
            "tvshow.nfo",
            "x.txt",
        ]
        .iter()
        .map(|n| d.join(n))
        .collect();
        let groups = group_files(&files);
        let find = |stem: &str| groups.iter().find(|g| g.stem == stem).unwrap();
        assert_eq!(find("a.b").sidecars, vec![d.join("a.b.nfo")]);
        assert_eq!(find("a").sidecars.len(), 5);
        assert!(find("only").main.is_none());
        assert_eq!(find("only").sidecars.len(), 2);
        assert_eq!(find("meta").sidecars, vec![d.join("meta.info.json")]);
        assert!(groups.iter().all(|g| g.stem != "tvshow"));

        let none = BTreeSet::new();
        assert_eq!(
            sidecar_role("a", &d.join("a.弹幕.ass"), &none),
            Some(FileRole::Danmaku {
                format: "ass".into()
            })
        );
        assert_eq!(
            sidecar_role("a", &d.join("a.zh-CN.srt"), &none),
            Some(FileRole::Subtitle {
                lang: "zh-CN".into(),
                format: "srt".into()
            })
        );
        assert_eq!(
            sidecar_role("a", &d.join("a.ass"), &none),
            Some(FileRole::Subtitle {
                lang: "und".into(),
                format: "ass".into()
            })
        );
        assert_eq!(
            sidecar_role("a", &d.join("a.jpg"), &none),
            Some(FileRole::Cover)
        );
        assert_eq!(
            sidecar_role("a", &d.join("a.json"), &none),
            Some(FileRole::Danmaku {
                format: "json".into()
            })
        );
        let info: BTreeSet<PathBuf> = [d.join("a.info.json")].into();
        assert_eq!(
            sidecar_role("a", &d.join("a.info.json"), &info),
            Some(FileRole::InfoJson)
        );
        assert_eq!(sidecar_role("a", &d.join("a.txt"), &none), None);
        assert_eq!(sidecar_role("b", &d.join("a.txt"), &none), None);
    }

    #[test]
    fn parsing_helpers() {
        let nfo = r#"<movie><uniqueid type="bvid" default="true">BV1GJ411x7h7</uniqueid><uniqueid type="ep_id">5</uniqueid></movie>"#;
        assert_eq!(uniqueid(nfo, "bvid").as_deref(), Some("BV1GJ411x7h7"));
        assert_eq!(uniqueid(nfo, "ep_id").as_deref(), Some("5"));
        assert_eq!(uniqueid(nfo, "bili23"), None);
        assert_eq!(chatid("<i><chatid> 42 </chatid></i>"), Some(42));
        assert_eq!(chatid("<i></i>"), None);
        let j = |v: Value| from_v2_json(&v, bv);
        assert_eq!(
            j(serde_json::json!({"attribute": 1u64 << 16, "sid": 9})),
            Some((SourceKey::Audio { sid: 9 }, false))
        );
        assert_eq!(
            j(serde_json::json!({"attribute": 2, "ep_id": 7})),
            Some((SourceKey::PgcEpisode { ep_id: 7 }, false))
        );
        assert_eq!(
            j(serde_json::json!({"attribute": 4, "ep_id": 8})),
            Some((SourceKey::CheeseEpisode { ep_id: 8 }, false))
        );
        assert_eq!(j(serde_json::json!({"attribute": 1u64 << 18})), None);
        assert_eq!(
            j(serde_json::json!({"attribute": 1, "bvid": "BV1GJ411x7h7", "cid": 3})),
            Some((
                SourceKey::UgcPart {
                    aid: 80_433_022,
                    cid: 3
                },
                false
            ))
        );
        assert_eq!(
            j(serde_json::json!({"attribute": 1, "aid": 5})),
            Some((SourceKey::UgcArchive { aid: 5 }, true))
        );
        assert_eq!(j(serde_json::json!({"attribute": 1})), None);
        assert_eq!(j(serde_json::json!({"attribute": 1u64 << 16})), None);
    }
}

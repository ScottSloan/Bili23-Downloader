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
//! 4. 只有 NFO 的 bvid → 稿件级 `bili:ugc:{aid}`，计入"分P未确定"。NFO 只有 `ep_id` 时按番剧处理。
//!
//! 变体的 profile 只从扩展名推断种类与容器，画质、编码等标记为未知（以后由 ffprobe 补全）。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use bili23_domain::{ContentKind, CoreError, FileRole, SourceKey, VariantKind, VariantProfile};
use bili23_store::sqlite::rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::check::Progress;
use crate::{
    Changes, Library, Stat, ensure_item, ensure_root, err, join_err, rel_of, stat_file, upsert_file,
};

const MAIN_EXTS: &[&str] = &["mp4", "mkv", "m4a", "mp3", "flac", "flv", "mov", "webm"];
const AUDIO_EXTS: &[&str] = &["m4a", "mp3", "flac"];
const DANMAKU_QUALIFIERS: &[&str] = &["弹幕", "彈幕", "danmaku"];

/// BV 号 → av 号（由调用方提供：算法在 `bili23-api`，library 不依赖它）。
pub type BvidToAid = fn(&str) -> Option<u64>;

/// `library.adopt` 的结果。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdoptReport {
    /// 新登记的组（变体）数
    pub registered: u32,
    /// 已经在库中的（跳过）
    pub already_known: u32,
    /// 只确定到稿件、分P未确定的
    pub part_unresolved: u32,
    /// 识别不了的
    pub unrecognized: u32,
}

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

struct Planned {
    key: SourceKey,
    title: String,
    profile: VariantProfile,
    files: Vec<(PathBuf, FileRole, Stat)>,
    part_unresolved: bool,
}

/// 扫描（阻塞）：递归列出目录，分组、识别、取文件信息。
fn scan(dir: &Path, bv: BvidToAid, cancel: &CancellationToken) -> (Vec<Planned>, u32) {
    let mut planned = Vec::new();
    let mut unrecognized = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if cancel.is_cancelled() {
            break;
        }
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
        for g in group_files(&files) {
            let Some(id) = identify(&g, bv) else {
                unrecognized += 1;
                continue;
            };
            let mut list = Vec::new();
            let kind = match &g.main {
                Some(m) => {
                    if let Ok(st) = stat_file(m) {
                        list.push((m.clone(), FileRole::Main, st));
                    }
                    if AUDIO_EXTS.contains(&ext_of(m).as_str()) {
                        VariantKind::AudioOnly
                    } else {
                        VariantKind::Av
                    }
                }
                None => VariantKind::AttachmentsOnly,
            };
            for s in &g.sidecars {
                if let (Some(role), Ok(st)) =
                    (sidecar_role(&g.stem, s, &id.info_json), stat_file(s))
                {
                    list.push((s.clone(), role, st));
                }
            }
            if list.is_empty() {
                continue;
            }
            planned.push(Planned {
                key: id.key,
                title: g.stem.clone(),
                profile: VariantProfile {
                    container: g.main.as_deref().map(ext_of),
                    ..VariantProfile::of_kind(kind)
                },
                files: list,
                part_unresolved: id.part_unresolved,
            });
        }
    }
    (planned, unrecognized)
}

impl Library {
    /// 接管已有文件（`library.adopt`）。已经登记过的文件组跳过；重复执行不会重复登记。
    ///
    /// # Errors
    ///
    /// 读写库失败。
    pub async fn adopt(
        &self,
        dir: &Path,
        bv: BvidToAid,
        cancel: &CancellationToken,
        progress: Progress<'_>,
    ) -> Result<(AdoptReport, Changes), CoreError> {
        let d = dir.to_path_buf();
        let tok = cancel.clone();
        let volume = self.ports.volume.clone();
        let (planned, unrecognized, vol) = tokio::task::spawn_blocking(move || {
            let (p, u) = scan(&d, bv, &tok);
            (p, u, volume.volume_of(&d))
        })
        .await
        .map_err(|e| join_err(&e))?;
        let total = planned.len() as u64;
        progress(0, total);
        let dir = dir.to_path_buf();
        let now = self.now();
        let (report, items) = self
            .db
            .write_tx(move |tx| {
                let mut report = AdoptReport {
                    unrecognized,
                    ..AdoptReport::default()
                };
                let mut items = BTreeMap::new();
                for p in &planned {
                    // 以组内第一个文件（主文件优先）判断是否已经登记过
                    let (anchor, _, _) = &p.files[0];
                    let (root_id, root_path) = ensure_root(tx, anchor, &dir, vol.as_ref())?;
                    let Some(rel) = rel_of(Path::new(&root_path), anchor) else { continue };
                    let known = tx
                        .query_row(
                            "SELECT 1 FROM files f JOIN file_links l ON l.file_id = f.file_id
                             WHERE f.root_id = ?1 AND f.rel_path = ?2",
                            params![root_id, rel],
                            |_| Ok(()),
                        )
                        .optional()
                        .map_err(|e| err(&e))?
                        .is_some();
                    if known {
                        report.already_known += 1;
                        continue;
                    }
                    let kind: ContentKind = p.key.content_kind();
                    let item_id = ensure_item(tx, &p.key.to_string(), kind, &p.title, now)?;
                    tx.execute(
                        "INSERT INTO variants (item_id, profile, completed_at, adopted) VALUES (?1, ?2, ?3, 1)",
                        params![
                            item_id.to_string(),
                            serde_json::to_string(&p.profile).unwrap_or_default(),
                            now
                        ],
                    )
                    .map_err(|e| err(&e))?;
                    let vid = tx.last_insert_rowid();
                    for (path, role, st) in &p.files {
                        let (root_id, root_path) = ensure_root(tx, path, &dir, vol.as_ref())?;
                        let Some(rel) = rel_of(Path::new(&root_path), path) else { continue };
                        let fid = upsert_file(tx, root_id, &rel, role, st, now)?;
                        tx.execute(
                            "INSERT OR IGNORE INTO file_links (file_id, variant_id) VALUES (?1, ?2)",
                            params![fid, vid],
                        )
                        .map_err(|e| err(&e))?;
                    }
                    report.registered += 1;
                    if p.part_unresolved {
                        report.part_unresolved += 1;
                    }
                    items.insert(item_id.to_string(), item_id);
                }
                Ok((report, items.into_values().collect::<Vec<_>>()))
            })
            .await?;
        progress(total, total);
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

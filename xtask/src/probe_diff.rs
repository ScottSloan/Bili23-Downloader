//! `cargo xtask probe-diff`：真实产物的流信息比对（P3 清单 Q17；Plan 8.1"产物的流信息与 2.22 一致"）。
//!
//! 同一份链接清单分别用 2.22 与 3.x 下载后，对两边的成品运行 ffprobe，按与 FFmpeg 产物比对相同的字段规范化
//! （`bili23_media::probe::normalize`：编码、轨道、封面附件、章节、DV 配置），逐对比较并输出报告。
//! **本机手动运行**，产物与报告都放在 `.cache/` 下，不进仓库。
//!
//! ```text
//! cargo xtask probe-diff <2.x 目录> <3.x 目录> --pairs <pairs.toml> [--report <报告.md>] [--ffprobe <路径>]
//! ```
//!
//! `pairs.toml`：
//!
//! ```toml
//! [[pair]]
//! name = "AVC + AAC → MP4"
//! v2 = "相对 2.x 目录的路径.mp4"
//! v3 = "相对 3.x 目录的路径.mp4"
//! ```
//!
//! 时长相差不超过 0.2 秒、章节时间相差不超过 0.01 秒视为一致（两边的下载时间不同，服务端的封装可能有微小差异）。

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Deserialize)]
struct Pairs {
    pair: Vec<Pair>,
}

#[derive(Debug, Deserialize)]
struct Pair {
    name: String,
    v2: PathBuf,
    v3: PathBuf,
}

/// 一处差异：JSON 路径与两边的值。
#[derive(Debug, Clone, PartialEq)]
pub struct Diff {
    /// 路径（例如 `streams[1].codec_name`）
    pub path: String,
    /// 2.22 一侧的值
    pub v2: Value,
    /// 3.x 一侧的值
    pub v3: Value,
}

fn arg<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn tolerance(path: &str) -> Option<f64> {
    if path == "duration_s" {
        Some(0.2)
    } else if path.starts_with("chapters[")
        && (path.ends_with(".start_s") || path.ends_with(".end_s"))
    {
        Some(0.01)
    } else {
        None
    }
}

/// 比较两个规范化后的 JSON，返回全部差异（数值按 [`tolerance`] 放宽）。
pub fn compare(v2: &Value, v3: &Value) -> Vec<Diff> {
    let mut out = Vec::new();
    walk("", v2, v3, &mut out);
    out
}

fn join(base: &str, key: &str) -> String {
    if base.is_empty() {
        key.to_owned()
    } else {
        format!("{base}.{key}")
    }
}

fn walk(path: &str, a: &Value, b: &Value, out: &mut Vec<Diff>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let mut keys: Vec<&String> = x.keys().chain(y.keys()).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                walk(
                    &join(path, k),
                    x.get(k).unwrap_or(&Value::Null),
                    y.get(k).unwrap_or(&Value::Null),
                    out,
                );
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            for i in 0..x.len().max(y.len()) {
                walk(
                    &format!("{path}[{i}]"),
                    x.get(i).unwrap_or(&Value::Null),
                    y.get(i).unwrap_or(&Value::Null),
                    out,
                );
            }
        }
        (Value::Number(x), Value::Number(y)) => {
            let (fx, fy) = (x.as_f64().unwrap_or(0.0), y.as_f64().unwrap_or(0.0));
            let tol = tolerance(path).unwrap_or(0.0);
            if (fx - fy).abs() > tol + f64::EPSILON {
                out.push(Diff {
                    path: path.to_owned(),
                    v2: a.clone(),
                    v3: b.clone(),
                });
            }
        }
        _ if a == b => {}
        _ => out.push(Diff {
            path: path.to_owned(),
            v2: a.clone(),
            v3: b.clone(),
        }),
    }
}

fn probe(ffprobe: &Path, file: &Path) -> Result<Value> {
    let out = Command::new(ffprobe)
        .args(bili23_media::probe::ARGS)
        .arg(file)
        .output()
        .with_context(|| format!("无法运行 {}", ffprobe.display()))?;
    if !out.status.success() {
        bail!(
            "ffprobe 读取 {} 失败：{}",
            file.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let raw: Value = serde_json::from_slice(&out.stdout).context("ffprobe 输出不是 JSON")?;
    Ok(bili23_media::probe::normalize(&raw))
}

fn default_ffprobe(root: &Path) -> PathBuf {
    let name = format!("ffprobe{}", std::env::consts::EXE_SUFFIX);
    crate::ffmpeg::load_lock(root)
        .ok()
        .and_then(|lock| {
            let key = crate::ffmpeg::host_target().ok()?;
            let p = crate::ffmpeg::cache_dir(root, &lock, key).join(&name);
            p.exists().then_some(p)
        })
        .unwrap_or_else(|| PathBuf::from(name))
}

/// 入口。
pub fn run(root: &Path, args: &[String]) -> Result<bool> {
    let (Some(dir2), Some(dir3)) = (args.first(), args.get(1)) else {
        bail!(
            "用法：cargo xtask probe-diff <2.x 目录> <3.x 目录> --pairs <pairs.toml> [--report <报告.md>] [--ffprobe <路径>]"
        );
    };
    let pairs_path = arg(args, "--pairs").context("缺少 --pairs")?;
    let pairs: Pairs = toml::from_str(
        &std::fs::read_to_string(pairs_path).with_context(|| format!("读取 {pairs_path}"))?,
    )
    .context("pairs.toml 格式不对")?;
    let ffprobe = arg(args, "--ffprobe").map_or_else(|| default_ffprobe(root), PathBuf::from);
    let mut report = String::from(
        "# 真实产物流信息比对（2.22 / 3.x）\n\n| # | 产物 | 结果 | 差异数 |\n|---|---|---|---:|\n",
    );
    let mut details = String::new();
    let mut same = 0;
    for (i, p) in pairs.pair.iter().enumerate() {
        let a = probe(&ffprobe, &Path::new(dir2).join(&p.v2))?;
        let b = probe(&ffprobe, &Path::new(dir3).join(&p.v3))?;
        let diffs = compare(&a, &b);
        let verdict = if diffs.is_empty() {
            same += 1;
            "一致"
        } else {
            "**有差异**"
        };
        let _ = writeln!(
            report,
            "| {} | {} | {verdict} | {} |",
            i + 1,
            p.name,
            diffs.len()
        );
        if !diffs.is_empty() {
            let _ = writeln!(
                details,
                "\n## {}. {}\n\n| 路径 | 2.22 | 3.x |\n|---|---|---|",
                i + 1,
                p.name
            );
            for d in &diffs {
                let _ = writeln!(details, "| `{}` | `{}` | `{}` |", d.path, d.v2, d.v3);
            }
        }
    }
    let _ = writeln!(report, "\n一致 {same} / {}。", pairs.pair.len());
    report.push_str(&details);
    match arg(args, "--report") {
        Some(path) => {
            std::fs::write(path, &report).with_context(|| format!("写入 {path}"))?;
            println!("一致 {same} / {}，报告：{path}", pairs.pair.len());
        }
        None => print!("{report}"),
    }
    Ok(same == pairs.pair.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn compare_with_tolerances() {
        let a = json!({
            "format_name": "mov,mp4",
            "duration_s": 10.0,
            "streams": [{"codec_name": "h264", "disposition": ["default"]}],
            "chapters": [{"start_s": 0.0, "end_s": 5.0, "title": "a"}],
        });
        let mut b = a.clone();
        b["duration_s"] = json!(10.1);
        b["chapters"][0]["end_s"] = json!(5.005);
        assert!(compare(&a, &b).is_empty());
        b["duration_s"] = json!(10.5);
        b["streams"][0]["codec_name"] = json!("hevc");
        b["streams"]
            .as_array_mut()
            .unwrap()
            .push(json!({"codec_name": "png"}));
        let d = compare(&a, &b);
        let paths: Vec<&str> = d.iter().map(|d| d.path.as_str()).collect();
        assert_eq!(paths, ["duration_s", "streams[0].codec_name", "streams[1]"]);
        assert_eq!(d[2].v2, Value::Null);
    }

    #[test]
    fn args_and_pairs() {
        let args: Vec<String> = ["a", "b", "--pairs", "p.toml"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(arg(&args, "--pairs"), Some("p.toml"));
        assert_eq!(arg(&args, "--report"), None);
        let p: Pairs =
            toml::from_str("[[pair]]\nname = \"x\"\nv2 = \"a.mp4\"\nv3 = \"b.mp4\"\n").unwrap();
        assert_eq!(p.pair[0].v3, PathBuf::from("b.mp4"));
        assert!(run(Path::new("."), &[]).is_err());
    }
}

//! FFmpeg 组件需求清单的核对（`docs/ffmpeg-components.md`，P3 清单 Q8）。
//!
//! 清单在编译时嵌入，`bili23 doctor`（经 app）与 `cargo xtask ffmpeg check` 共用这一份实现，
//! 用来发现"用户指定的 FFmpeg 缺组件"这类问题（#476 的教训）。阻塞调用，app 中放进 `spawn_blocking`。

use std::path::Path;

use bili23_domain::{CoreError, ErrorCode};

/// 编译时嵌入的清单文档。
pub const DOC: &str = include_str!("../../../docs/ffmpeg-components.md");

/// 清单中的一行。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    /// 类别：demuxer muxer decoder encoder parser bsf filter protocol
    pub kind: String,
    /// 组件名
    pub names: Vec<String>,
}

/// 解析清单：只读 `<!-- components:begin -->` 与 `<!-- components:end -->` 之间的内容，
/// 格式与 ffmpeg-build 的 `components.txt` 相同。
///
/// # Errors
///
/// 缺少标记、类别未知或某行没有组件名时返回说明。
pub fn parse(md: &str) -> Result<Vec<Requirement>, String> {
    let start = md
        .find("<!-- components:begin -->")
        .ok_or("缺少 <!-- components:begin --> 标记")?;
    let end = md
        .find("<!-- components:end -->")
        .ok_or("缺少 <!-- components:end --> 标记")?;
    let mut out = Vec::new();
    for line in md[start..end].lines() {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with('#')
            || line.starts_with("```")
            || line.starts_with("<!--")
        {
            continue;
        }
        let mut parts = line.split_whitespace();
        let kind = parts.next().unwrap_or_default().to_owned();
        let names: Vec<String> = parts.map(str::to_owned).collect();
        if !matches!(
            kind.as_str(),
            "demuxer" | "muxer" | "decoder" | "encoder" | "parser" | "bsf" | "filter" | "protocol"
        ) || names.is_empty()
        {
            return Err(format!("清单格式不对：{line}"));
        }
        out.push(Requirement { kind, names });
    }
    if out.is_empty() {
        return Err("清单为空".into());
    }
    Ok(out)
}

/// 嵌入的清单。
///
/// # Panics
///
/// 嵌入的文档格式错误时 panic（有单元测试守护）。
pub fn required() -> Vec<Requirement> {
    parse(DOC).expect("docs/ffmpeg-components.md 格式正确")
}

/// `-demuxers` / `-muxers` / `-decoders` / `-encoders` 的输出：分隔线之后每行的第 2 列，可能逗号分隔。
pub fn parse_format_list(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut started = false;
    for line in text.lines() {
        let t = line.trim();
        if !started {
            started = !t.is_empty() && t.chars().all(|c| c == '-');
            continue;
        }
        if let Some(col) = t.split_whitespace().nth(1) {
            out.extend(col.split(',').map(str::to_owned));
        }
    }
    out
}

/// `-filters`（第 2 列）、`-bsfs` / `-protocols`（第 1 列）。
pub fn parse_simple_list(text: &str, column: usize) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.split_whitespace().nth(column))
        .map(str::to_owned)
        .collect()
}

/// `-version` 的 `configuration:` 一行中某个参数（例如 `--enable-parser=`）列出的名字（值可能带引号、逗号分隔）。
fn configured_list(version_output: &str, flag: &str) -> Vec<String> {
    let Some(conf) = version_output
        .lines()
        .find_map(|l| l.strip_prefix("configuration:"))
    else {
        return Vec::new();
    };
    conf.split_whitespace()
        .filter_map(|a| a.strip_prefix(flag))
        .flat_map(|v| v.trim_matches(|c| c == '\'' || c == '"').split(','))
        .map(str::to_owned)
        .collect()
}

/// parser 没有运行期列表，从 `-version` 的 `configuration:` 中的 `--enable-parser=` 取（值可能带引号）。
pub fn parsers_from_configuration(version_output: &str) -> Vec<String> {
    configured_list(version_output, "--enable-parser=")
}

/// 清单中缺少的 parser。parser 只能从 configure 参数推断：带 `--disable-everything` 或 `--disable-parsers` 时
/// （随包 FFmpeg 那样的精简构建）只有 `--enable-parser=` 列出的可用；否则按 FFmpeg 的默认——全部启用，只扣除
/// `--disable-parser=` 列出的。常规的完整构建（例如 gyan 的 essentials / full）不写 `--enable-parser=`，
/// 只按前一种规则会把全部 parser 误报为缺失。
pub fn missing_parsers(version_output: &str, wanted: &[String]) -> Vec<String> {
    let minimal = version_output
        .lines()
        .find_map(|l| l.strip_prefix("configuration:"))
        .unwrap_or_default()
        .split_whitespace()
        .any(|a| a == "--disable-everything" || a == "--disable-parsers");
    if minimal {
        let enabled = parsers_from_configuration(version_output);
        wanted
            .iter()
            .filter(|n| !enabled.contains(n))
            .cloned()
            .collect()
    } else {
        let disabled = configured_list(version_output, "--disable-parser=");
        wanted
            .iter()
            .filter(|n| disabled.contains(n))
            .cloned()
            .collect()
    }
}

/// 某一类缺少的组件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    /// 类别
    pub kind: String,
    /// 缺少的组件名
    pub names: Vec<String>,
}

/// 用 `query(参数)` 取得 ffmpeg 的输出，按清单核对，返回缺少的组件。
pub fn find_missing(reqs: &[Requirement], mut query: impl FnMut(&str) -> String) -> Vec<Missing> {
    let mut out = Vec::new();
    for req in reqs {
        if req.kind == "parser" {
            let names = missing_parsers(&query("-version"), &req.names);
            if !names.is_empty() {
                out.push(Missing {
                    kind: req.kind.clone(),
                    names,
                });
            }
            continue;
        }
        let available = match req.kind.as_str() {
            "filter" => parse_simple_list(&query("-filters"), 1),
            "bsf" => parse_simple_list(&query("-bsfs"), 0),
            "protocol" => parse_simple_list(&query("-protocols"), 0),
            kind => parse_format_list(&query(&format!("-{kind}s"))),
        };
        let names: Vec<String> = req
            .names
            .iter()
            .filter(|n| !available.iter().any(|a| a == *n))
            .cloned()
            .collect();
        if !names.is_empty() {
            out.push(Missing {
                kind: req.kind.clone(),
                names,
            });
        }
    }
    out
}

/// 运行 `ffmpeg -hide_banner <参数>`，返回 stdout（去掉 `\r`）。
pub fn query_blocking(ffmpeg: &Path, arg: &str) -> String {
    crate::spawn::command(ffmpeg)
        .as_std_mut()
        .args(["-hide_banner", arg])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).replace('\r', ""))
        .unwrap_or_default()
}

/// 用嵌入的清单核对一个 ffmpeg（阻塞）。
///
/// # Errors
///
/// 缺组件时返回 `MEDIA_COMPONENT_MISSING`，`context.missing` 形如 `{"muxer": ["flac"]}`。
pub fn check_blocking(ffmpeg: &Path) -> Result<(), CoreError> {
    let missing = find_missing(&required(), |a| query_blocking(ffmpeg, a));
    if missing.is_empty() {
        return Ok(());
    }
    let map: serde_json::Map<String, serde_json::Value> = missing
        .into_iter()
        .map(|m| (m.kind, serde_json::json!(m.names)))
        .collect();
    Err(CoreError::new(
        ErrorCode::MediaComponentMissing,
        "ffmpeg lacks required components",
    )
    .with("missing", serde_json::Value::Object(map)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_doc_parses() {
        let reqs = required();
        assert!(
            reqs.iter()
                .any(|r| r.kind == "muxer" && r.names.iter().any(|n| n == "matroska"))
        );
        assert!(parse("no markers").is_err());
        assert!(parse("<!-- components:begin -->\nbogus x\n<!-- components:end -->").is_err());
        assert!(parse("<!-- components:begin -->\n<!-- components:end -->").is_err());
    }

    #[test]
    fn list_parsers() {
        let muxers = " E  = Muxing supported\n ---\n  E mp4             MP4 (MPEG-4 Part 14)\n DE mov,mp4,m4a   QuickTime\n";
        assert_eq!(parse_format_list(muxers), ["mp4", "mov", "mp4", "m4a"]);
        assert_eq!(
            parse_simple_list("Bitstream filters:\nh264_mp4toannexb\n", 0)[1],
            "h264_mp4toannexb"
        );
        let v = "ffmpeg version 9\nconfiguration: --disable-everything --enable-parser=h264,hevc --enable-parser='aac,ac3'\n";
        assert_eq!(
            parsers_from_configuration(v),
            ["h264", "hevc", "aac", "ac3"]
        );
        assert!(parsers_from_configuration("x").is_empty());
    }

    /// 常规的完整构建不写 `--enable-parser=`，parser 默认全开，不能误报（B6：gyan essentials 被报"缺少必需组件"）。
    #[test]
    fn parsers_default_enabled_in_full_builds() {
        let want: Vec<String> = ["h264", "hevc", "aac"].map(str::to_owned).to_vec();
        let full =
            "ffmpeg version 7.1.1-essentials_build\nconfiguration: --enable-gpl --enable-libx264\n";
        assert!(missing_parsers(full, &want).is_empty());
        let disabled = "configuration: --enable-gpl --disable-parser=hevc\n";
        assert_eq!(missing_parsers(disabled, &want), ["hevc"]);
        let minimal = "configuration: --disable-everything --enable-parser=h264,aac\n";
        assert_eq!(missing_parsers(minimal, &want), ["hevc"]);
        let no_parsers = "configuration: --disable-parsers --enable-parser='h264'\n";
        assert_eq!(missing_parsers(no_parsers, &want), ["hevc", "aac"]);
    }

    #[test]
    fn missing_components() {
        let reqs = parse(
            "<!-- components:begin -->\nmuxer mp4 flac\nparser h264\nbsf h264_mp4toannexb\nfilter null\nprotocol file\n<!-- components:end -->",
        )
        .unwrap();
        let m = find_missing(&reqs, |arg| match arg {
            "-muxers" => " ---\n  E mp4   MP4\n".into(),
            "-version" => "configuration: --enable-parser=h264\n".into(),
            "-bsfs" => "Bitstream filters:\nh264_mp4toannexb\n".into(),
            "-filters" => " ... null  V->V  pass\n".into(),
            "-protocols" => "Input:\n  file\n".into(),
            _ => String::new(),
        });
        assert_eq!(
            m,
            [Missing {
                kind: "muxer".into(),
                names: vec!["flac".into()]
            }]
        );
        let e = check_blocking(Path::new("/definitely/not/ffmpeg")).unwrap_err();
        assert_eq!(e.code, ErrorCode::MediaComponentMissing);
        assert!(e.context["missing"].get("muxer").is_some());
    }
}

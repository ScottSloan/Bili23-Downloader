//! `cargo xtask check-endpoints`：端点只能定义在 `bili23-api` 的接口目录中（ADR-000 执行方式 1、R5 §5）。
//!
//! 扫描范围内的 Rust 源码中，出现 B 站主机名的字符串字面量一律报错，除非位于允许的文件：
//! 接口目录本身（`crates/api/src/endpoints.rs`），以及只做链接识别、不发请求的 `crates/api/src/url.rs`。
//! 每个文件中第一个 `#[cfg(test)]` 之后的内容（单元测试）与 `apps/*/tests/` 下的集成测试不检查。
//!
//! 由服务端下发的地址（CDN、字幕、短链的跳转目标）不会以字面量出现在源码中，不在检查范围内（P2 清单第 2 项）。
//! "每条登记都有录制"由 `bili23-api` 的单元测试 `every_endpoint_has_fixture` 检查。

use std::path::Path;

use anyhow::Result;
use regex::Regex;
use walkdir::WalkDir;

/// 扫描的目录（相对仓库根目录）。不存在的目录跳过（例如 `crates/app` 在 P2 第 8 项才建立）。
const SCAN_DIRS: [&str; 3] = ["crates/api/src", "crates/app/src", "apps"];

/// 允许出现主机字面量的文件。
const ALLOWED_FILES: [&str; 2] = ["crates/api/src/endpoints.rs", "crates/api/src/url.rs"];

fn host_literal() -> Regex {
    Regex::new(r#""[^"\n]*\b(bilibili\.com|b23\.tv|bili2233\.cn|hdslb\.com|bilivideo\.(com|cn)|biliapi\.(com|net)|akamaized\.net)\b[^"\n]*""#)
        .expect("固定的正则")
}

/// 在一个文件的文本中查找违规（行号从 1 开始）。
fn scan_text(text: &str, re: &Regex) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("#[cfg(test)]") {
            break;
        }
        // 只跳过整行注释（URL 本身含 `//`，不能按 `//` 截断）
        if line.trim_start().starts_with("//") {
            continue;
        }
        if let Some(m) = re.find(line) {
            out.push((i + 1, m.as_str().to_owned()));
        }
    }
    out
}

/// `apps/<名字>/tests/` 下的文件。
fn rel_is_integration_test(root: &Path, path: &Path) -> bool {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let parts: Vec<_> = rel
        .components()
        .filter_map(|c| c.as_os_str().to_str())
        .collect();
    parts.len() > 3 && parts[0] == "apps" && parts[2] == "tests"
}

pub fn run(root: &Path) -> Result<bool> {
    let re = host_literal();
    let mut bad = 0usize;
    let mut files = 0usize;
    for dir in SCAN_DIRS {
        let base = root.join(dir);
        if !base.exists() {
            continue;
        }
        for entry in WalkDir::new(&base).into_iter().filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs")
                || path
                    .components()
                    .any(|c| matches!(c.as_os_str().to_str(), Some("target" | "node_modules")))
                // 集成测试（`apps/*/tests/`）不发真实请求，链接只是回放的输入，与各 crate 的单元测试一样不检查
                || rel_is_integration_test(root, path)
            {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");
            if ALLOWED_FILES.contains(&rel.as_str()) {
                continue;
            }
            files += 1;
            let text = std::fs::read_to_string(path)?;
            for (line, lit) in scan_text(&text, &re) {
                eprintln!(
                    "{rel}:{line} 端点字面量必须定义在 crates/api/src/endpoints.rs 中：{lit}"
                );
                bad += 1;
            }
        }
    }
    println!("check-endpoints：扫描 {files} 个文件，违规 {bad} 处（ADR-000、R5 §5）");
    Ok(bad == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_literals_outside_tests() {
        let re = host_literal();
        let text = "let a = \"https://api.bilibili.com/x/web-interface/nav\";\n\
                    // 注释里的 \"https://www.bilibili.com/\" 不算\n\
                    let b = \"https://example.com\";\n\
                    let c = format!(\"https://{}.hdslb.com/\", x);\n\
                    #[cfg(test)]\n\
                    let d = \"https://b23.tv/x\";\n";
        let got = scan_text(text, &re);
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[0].0, 1);
        assert_eq!(got[1].0, 4);
    }

    #[test]
    fn workspace_is_clean() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        assert!(run(root).unwrap());
    }
}

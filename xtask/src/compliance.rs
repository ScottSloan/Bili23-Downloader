//! `cargo xtask check-compliance`：合规禁用关键字门禁（R5 §7，对应 ADR-000 红线）。
//!
//! 规则写在 `xtask/compliance-rules.toml`，豁免集中登记在 `xtask/compliance-allowlist.toml`。
//! 本文件中不出现任何规则关键字：测试样例一律用字符串拼接生成，避免本文件自身命中。

use std::collections::{BTreeSet, HashSet};
use std::fmt;
use std::path::Path;

use anyhow::{Context, Result};
use regex::{Regex, RegexBuilder};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

/// 命中级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// 命中即失败
    Deny,
    /// 只报告
    Warn,
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Level::Deny => "deny",
            Level::Warn => "warn",
        })
    }
}

#[derive(Debug, Deserialize)]
struct Config {
    scope: Scope,
    a2: A2Config,
    rules: Vec<RuleConfig>,
}

#[derive(Debug, Deserialize)]
struct Scope {
    include: Vec<String>,
    fixtures: Vec<String>,
    fixture_rules: Vec<String>,
    exclude_dirs: Vec<String>,
    exclude_files: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct A2Config {
    hex_lengths: Vec<usize>,
    digests: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct RuleConfig {
    id: String,
    level: Level,
    desc: String,
    patterns: Vec<String>,
    #[serde(default)]
    requires_in_file: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Allowlist {
    #[serde(default)]
    allow: Vec<AllowEntry>,
}

#[derive(Debug, Deserialize)]
struct AllowEntry {
    path: String,
    rule: String,
    reason: String,
    pr: String,
}

struct Rule {
    id: String,
    level: Level,
    desc: String,
    patterns: Vec<Regex>,
    requires: Vec<Regex>,
}

/// 扫描引擎。
pub struct Engine {
    rules: Vec<Rule>,
    /// A2 候选串：字母数字串（App / TV 端的密钥值不全是十六进制）
    token: Regex,
    hex_lengths: Vec<usize>,
    digests: HashSet<String>,
    marker: Regex,
    scope: Scope,
}

/// 一次命中。
#[derive(Debug, Clone)]
pub struct Hit {
    /// 相对仓库根目录的路径
    pub path: String,
    /// 行号（从 1 开始）
    pub line: usize,
    /// 规则编号
    pub rule: String,
    /// 级别
    pub level: Level,
    /// 规则说明
    pub desc: String,
    /// 命中的文本
    pub matched: String,
    /// 命中行或上一行带有针对该规则的行内豁免
    pub inline_allowed: bool,
}

impl fmt::Display for Hit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{} [{}/{}] {}：`{}`",
            self.path, self.line, self.rule, self.level, self.desc, self.matched
        )
    }
}

fn ci(pattern: &str) -> Result<Regex> {
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .with_context(|| format!("正则无效：{pattern}"))
}

fn sha256_hex(text: &str) -> String {
    use fmt::Write as _;
    Sha256::digest(text.as_bytes())
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// A2 命中文本脱敏：只保留前 4 位与长度。
fn mask(s: &str) -> String {
    let head: String = s.chars().take(4).collect();
    format!("{head}…（{} 位）", s.chars().count())
}

impl Engine {
    fn from_config(cfg: Config) -> Result<Self> {
        let mut rules = Vec::new();
        for r in cfg.rules {
            rules.push(Rule {
                patterns: r.patterns.iter().map(|p| ci(p)).collect::<Result<_>>()?,
                requires: r
                    .requires_in_file
                    .iter()
                    .map(|p| ci(p))
                    .collect::<Result<_>>()?,
                id: r.id,
                level: r.level,
                desc: r.desc,
            });
        }
        Ok(Self {
            rules,
            token: Regex::new(r"\b[0-9A-Za-z]+\b")?,
            hex_lengths: cfg.a2.hex_lengths,
            digests: cfg
                .a2
                .digests
                .into_iter()
                .map(|d| d.to_ascii_lowercase())
                .collect(),
            marker: Regex::new(r"compliance-allow\(([A-Za-z0-9]+)\)\s*[:：]\s*\S")?,
            scope: cfg.scope,
        })
    }

    /// 读取 `xtask/compliance-rules.toml`。
    pub fn load(root: &Path) -> Result<Self> {
        let path = root.join("xtask/compliance-rules.toml");
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("读取 {} 失败", path.display()))?;
        let cfg: Config =
            toml::from_str(&text).with_context(|| format!("解析 {} 失败", path.display()))?;
        Self::from_config(cfg)
    }

    fn markers(&self, line: &str) -> BTreeSet<String> {
        self.marker
            .captures_iter(line)
            .map(|c| c[1].to_ascii_uppercase())
            .collect()
    }

    /// 扫描一段文本。`only` 为 `Some` 时只启用其中列出的规则（fixtures 规则集）。
    pub fn scan_text(&self, path: &str, text: &str, only: Option<&[String]>) -> Vec<Hit> {
        let enabled = |id: &str| only.is_none_or(|o| o.iter().any(|x| x == id));
        let active: Vec<&Rule> = self
            .rules
            .iter()
            .filter(|r| enabled(&r.id))
            .filter(|r| r.requires.is_empty() || r.requires.iter().any(|q| q.is_match(text)))
            .collect();
        let check_a2 = enabled("A2") && !self.digests.is_empty();
        let lines: Vec<&str> = text.lines().collect();
        let mut hits = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let mut allowed = self.markers(line);
            if i > 0 {
                allowed.extend(self.markers(lines[i - 1]));
            }
            let mut push = |rule: &str, level: Level, desc: &str, matched: &str| {
                hits.push(Hit {
                    path: path.to_owned(),
                    line: i + 1,
                    rule: rule.to_owned(),
                    level,
                    desc: desc.to_owned(),
                    matched: matched.to_owned(),
                    inline_allowed: allowed.contains(&rule.to_ascii_uppercase()),
                });
            };
            for r in &active {
                for p in &r.patterns {
                    if let Some(m) = p.find(line) {
                        push(&r.id, r.level, &r.desc, m.as_str());
                        break;
                    }
                }
            }
            if check_a2 {
                for m in self.token.find_iter(line) {
                    let s = m.as_str();
                    if self.hex_lengths.contains(&s.len())
                        && self.digests.contains(&sha256_hex(&s.to_ascii_lowercase()))
                    {
                        // 不把原值写进输出（CI 日志），只给前 4 位与长度
                        push(
                            "A2",
                            Level::Deny,
                            "已知非 Web 客户端密钥值（摘要比对）",
                            &mask(s),
                        );
                    }
                }
            }
        }
        hits
    }

    fn excluded(&self, rel: &str) -> bool {
        self.scope.exclude_files.iter().any(|f| f == rel)
            || rel
                .split('/')
                .any(|seg| self.scope.exclude_dirs.iter().any(|d| d == seg))
    }

    /// 扫描仓库。返回全部命中。
    pub fn scan_repo(&self, root: &Path) -> Result<Vec<Hit>> {
        let mut hits = Vec::new();
        let groups = [
            (&self.scope.include, None),
            (
                &self.scope.fixtures,
                Some(self.scope.fixture_rules.as_slice()),
            ),
        ];
        for (prefixes, only) in groups {
            for prefix in prefixes {
                let dir = root.join(prefix);
                if !dir.exists() {
                    continue;
                }
                for entry in WalkDir::new(&dir).sort_by_file_name() {
                    let entry = entry?;
                    if !entry.file_type().is_file() {
                        continue;
                    }
                    let rel = entry
                        .path()
                        .strip_prefix(root)
                        .unwrap_or(entry.path())
                        .to_string_lossy()
                        .replace('\\', "/");
                    if self.excluded(&rel) {
                        continue;
                    }
                    let bytes =
                        std::fs::read(entry.path()).with_context(|| format!("读取 {rel} 失败"))?;
                    if bytes.contains(&0) {
                        continue; // 二进制文件
                    }
                    let Ok(text) = String::from_utf8(bytes) else {
                        continue;
                    };
                    hits.extend(self.scan_text(&rel, &text, only));
                }
            }
        }
        Ok(hits)
    }
}

/// 按豁免规则对命中分类后的结果。
#[derive(Debug, Default)]
pub struct Verdict {
    /// 导致失败的问题
    pub errors: Vec<String>,
    /// 只报告的问题
    pub warnings: Vec<String>,
    /// 已豁免的命中数
    pub allowed: usize,
}

fn evaluate(hits: &[Hit], allowlist: &[AllowEntry]) -> Verdict {
    let mut v = Verdict::default();
    let mut used = vec![false; allowlist.len()];
    for h in hits {
        if h.inline_allowed {
            let pos = allowlist
                .iter()
                .position(|a| a.path == h.path && a.rule.eq_ignore_ascii_case(&h.rule));
            if let Some(i) = pos {
                used[i] = true;
                v.allowed += 1;
            } else {
                v.errors.push(format!(
                    "{h}\n    行内豁免没有在 xtask/compliance-allowlist.toml 中集中登记"
                ));
            }
            continue;
        }
        match h.level {
            Level::Deny => v.errors.push(h.to_string()),
            Level::Warn => v.warnings.push(h.to_string()),
        }
    }
    for (a, u) in allowlist.iter().zip(used) {
        if !u {
            v.errors.push(format!(
                "陈旧的集中登记：{} [{}]（{}，{}）已不再有带行内豁免的命中，请删除该条目",
                a.path, a.rule, a.reason, a.pr
            ));
        }
    }
    v
}

fn load_allowlist(root: &Path) -> Result<Vec<AllowEntry>> {
    let path = root.join("xtask/compliance-allowlist.toml");
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("读取 {} 失败", path.display()))?;
    let list: Allowlist =
        toml::from_str(&text).with_context(|| format!("解析 {} 失败", path.display()))?;
    Ok(list.allow)
}

/// 命令入口。
pub fn run(root: &Path) -> Result<bool> {
    let engine = Engine::load(root)?;
    let hits = engine.scan_repo(root)?;
    // 只留在本地的文件（例如 tools/golden-export/）在 CI 与新克隆中不存在：它们的登记既无从命中，也不算陈旧
    let (allowlist, absent): (Vec<_>, Vec<_>) = load_allowlist(root)?
        .into_iter()
        .partition(|a| root.join(&a.path).exists());
    for a in &absent {
        println!("说明 本地没有 {}，跳过它的集中登记 [{}]", a.path, a.rule);
    }
    let verdict = evaluate(&hits, &allowlist);
    for w in &verdict.warnings {
        println!("警告 {w}");
    }
    for e in &verdict.errors {
        eprintln!("错误 {e}");
    }
    println!(
        "check-compliance：错误 {}，警告 {}，已豁免 {}（规则见 R5 §7 与 ADR-000）",
        verdict.errors.len(),
        verdict.warnings.len(),
        verdict.allowed
    );
    Ok(verdict.errors.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Engine {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        Engine::load(root).unwrap()
    }

    fn levels(e: &Engine, text: &str) -> Vec<(String, Level)> {
        e.scan_text("x.rs", text, None)
            .into_iter()
            .map(|h| (h.rule, h.level))
            .collect()
    }

    /// 每条 deny 规则都至少有一个样例被拦下。样例用拼接生成，本文件自身不命中。
    #[test]
    fn deny_samples() {
        let e = engine();
        let cases: &[(&str, String)] = &[
            ("A1", ["app", "key"].concat()),
            ("A1", ["app", "_sec"].concat()),
            ("A3", ["?access", "_key=1"].concat()),
            ("A5", ["&si", "gn=abc"].concat()),
            ("A5", ["\"si", "gn\": 1"].concat()),
            ("B1", ["mobi", "_app"].concat()),
            ("B2", ["platform=", "android"].concat()),
            ("B2", ["\"platform\": \"", "tv\""].concat()),
            ("B3", ["android", "_tv_yst"].concat()),
            ("B3", ["tv", "_login"].concat()),
            ("C1", ["app.bili", "bili.com"].concat()),
            ("C1", ["api.bili", "api.net"].concat()),
            ("C2", ["passport-", "tv-login"].concat()),
            ("C3", ["/pgc/player/", "api/playurl"].concat()),
            ("D1", ["bilibili.", "app.playurl.v1"].concat()),
            ("D2", ["x-bi", "li-device-bin"].concat()),
            ("E1", ["Bili", "Droid/7.0"].concat()),
            ("F", ["de", "logo=x=1"].concat()),
            ("G1", ["biliroa", "ming"].concat()),
        ];
        for (id, text) in cases {
            let got = levels(&e, text);
            assert!(
                got.iter().any(|(r, l)| r == id && *l == Level::Deny),
                "{id} 未拦下 {text:?}，实际 {got:?}"
            );
        }
    }

    #[test]
    fn warn_samples() {
        let e = engine();
        let cases: &[(&str, String)] = &[
            ("A4", ["access", "_token"].concat()),
            ("A4", ["oau", "th2 passport"].concat()),
            ("B4", ["?build=", "7000"].concat()),
            ("C4", ["bili", "intl"].concat()),
            ("D3", ["x-bi", "li-trace-id"].concat()),
            ("E2", ["ok", "http/4.9"].concat()),
            ("F2", ["water", "mark"].concat()),
            ("G2", ["wide", "vine"].concat()),
        ];
        for (id, text) in cases {
            let got = levels(&e, text);
            assert!(
                got.iter().any(|(r, l)| r == id && *l == Level::Warn),
                "{id} 未报告 {text:?}，实际 {got:?}"
            );
            assert!(
                got.iter().all(|(_, l)| *l == Level::Warn),
                "{text:?} 不应被 deny：{got:?}"
            );
        }
    }

    /// R5 §7.3 列出的已知误报场景不能被 deny。
    #[test]
    fn known_false_positives_not_denied() {
        let e = engine();
        let cases = [
            "https://b23.tv/abc".to_owned(),
            "DmSegMobileReply".to_owned(),
            "wbi_sign w_rid hexsign".to_owned(),
            "Please sign in first".to_owned(),
            [r"C:\Users\x\AppData\Roa", r"ming\bili23"].concat(),
            ["#[cfg(target", "_os = \"android\")]"].concat(),
            "/x/internal/gaia-gateway/ExClimbWuzhi".to_owned(),
            "bili23.scott-sloan.cn".to_owned(),
            "refresh_token".to_owned(),
            ["oau", "th2 without the other word"].concat(),
        ];
        for text in &cases {
            let got = levels(&e, text);
            assert!(
                got.iter().all(|(_, l)| *l == Level::Warn),
                "{text:?} 被误判为 deny：{got:?}"
            );
        }
    }

    #[test]
    fn a2_digest_match() {
        let mut e = engine();
        // 虚构的测试值，不是任何真实密钥
        let fake = "0123456789abcdef";
        e.digests.insert(sha256_hex(fake));
        let got = levels(&e, &format!("let k = \"{}\";", fake.to_ascii_uppercase()));
        assert_eq!(got, [("A2".to_owned(), Level::Deny)]);
        // 长度不在 hex_lengths 中的不比对
        assert!(levels(&e, "0123456789abcdef0").is_empty());
    }

    /// 非十六进制的字母数字值也比对（大小写不敏感），且输出中不出现原值。
    #[test]
    fn a2_alnum_match_and_mask() {
        let mut e = engine();
        // 虚构的测试值，不是任何真实密钥
        let fake = ["QwErTyUiOpAsDfGh", "JkLzXcVbNmQwErTy"].concat();
        assert_eq!(fake.len(), 32);
        e.digests.insert(sha256_hex(&fake.to_ascii_lowercase()));
        let text = format!("let s = \"{}\";", fake.to_ascii_uppercase());
        let hits = e.scan_text("x.rs", &text, None);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].rule, "A2");
        assert_eq!(hits[0].level, Level::Deny);
        assert_eq!(hits[0].matched, "QWER…（32 位）");
        let shown = hits[0].to_string().to_ascii_lowercase();
        assert!(!shown.contains(&fake.to_ascii_lowercase()));
        // 与标识符粘连（下划线是单词字符）的不提取
        assert!(levels(&e, &format!("x_{fake}")).is_empty());
    }

    #[test]
    fn fixture_rule_subset() {
        let e = engine();
        let only = ["A1".to_owned(), "A2".to_owned(), "F".to_owned()];
        let text = [["mobi", "_app"].concat(), ["app", "key"].concat()].join("\n");
        let hits = e.scan_text("fixtures/a.json", &text, Some(&only));
        let ids: Vec<_> = hits.iter().map(|h| h.rule.as_str()).collect();
        assert_eq!(ids, ["A1"]);
    }

    fn entry(path: &str, rule: &str) -> AllowEntry {
        AllowEntry {
            path: path.into(),
            rule: rule.into(),
            reason: "测试".into(),
            pr: "#0".into(),
        }
    }

    #[test]
    fn allowlist_rules() {
        let e = engine();
        let key = ["app", "key"].concat();
        let marked = format!("// compliance-allow(A1): 测试\nlet {key} = 1;");
        let hits = e.scan_text("a.rs", &marked, None);
        assert!(hits[0].inline_allowed);

        // 行内 + 集中登记 → 通过
        let v = evaluate(&hits, &[entry("a.rs", "A1")]);
        assert!(v.errors.is_empty(), "{:?}", v.errors);
        assert_eq!(v.allowed, 1);

        // 只有行内、没有集中登记 → 失败
        assert_eq!(evaluate(&hits, &[]).errors.len(), 1);

        // 只有集中登记、没有行内 → 命中本身失败，且登记陈旧
        let plain = e.scan_text("a.rs", &format!("let {key} = 1;"), None);
        assert_eq!(evaluate(&plain, &[entry("a.rs", "A1")]).errors.len(), 2);

        // 陈旧登记
        assert_eq!(evaluate(&[], &[entry("b.rs", "A1")]).errors.len(), 1);
    }
}

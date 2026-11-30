//! 测试辅助：读取 `fixtures/golden/` 的黄金样例，提供比对断言与"已知差异"登记。
//!
//! 只允许作为 dev-dependency 使用（`xtask/deps-rules.toml` 的规则 T1）。
//!
//! 典型用法：
//!
//! ```no_run
//! use bili23_testkit::{run_category, exact};
//!
//! run_category("wbi", |case| {
//!     let actual = String::from("…");
//!     exact(case.output["query"].as_str().unwrap_or_default(), &actual)
//! });
//! ```
//!
//! [`run_category`] 会遍历类别目录下的**全部**样例，新导出的样例自动纳入测试；
//! 失败是否允许，由 `crates/testkit/golden-diffs.toml` 决定（见该文件开头的说明）。
//!
//! 黄金样例（`fixtures/golden/`，`ffmpeg/` 除外）与接口录制（`fixtures/api/`）只留在本地、不入库
//! （2026-11-30 半期审计）。依赖它们的测试在开头写 [`require_fixtures!`]：CI 与新克隆中没有这些数据时跳过，
//! 设置 `BILI23_REQUIRE_FIXTURES=1` 时改为失败。

#[cfg(feature = "fake-cdn")]
pub mod fake_cdn;
pub mod norm;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

/// 样例的比对方式，对应样例 JSON 中的 `compare` 字段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compare {
    /// 逐字节一致
    Exact,
    /// 只比对格式（例如依赖随机数序列的生成器）
    Format,
}

/// 一个黄金样例。
#[derive(Debug, Clone)]
pub struct Case {
    /// 类别，例如 `wbi`
    pub category: String,
    /// 样例名，例如 `basic`
    pub case: String,
    /// 比对方式
    pub compare: Compare,
    /// 输入
    pub input: Value,
    /// 2.x 的输出
    pub output: Value,
    /// 说明
    pub notes: String,
    /// 样例文件路径
    pub path: PathBuf,
}

impl Case {
    /// 取 `output` 中的字符串字段；不存在或不是字符串时 panic，并指明样例。
    ///
    /// # Panics
    ///
    /// 字段不存在或不是字符串时 panic（在测试中即为失败）。
    pub fn output_str(&self, key: &str) -> &str {
        self.output
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_else(|| {
                panic!(
                    "样例 {}/{} 的 output.{key} 不是字符串",
                    self.category, self.case
                )
            })
    }

    /// 取 `input` 中的字段；不存在时 panic，并指明样例。
    ///
    /// # Panics
    ///
    /// 字段不存在时 panic（在测试中即为失败）。
    pub fn input_field(&self, key: &str) -> &Value {
        self.input
            .get(key)
            .unwrap_or_else(|| panic!("样例 {}/{} 缺少 input.{key}", self.category, self.case))
    }
}

/// 仓库根目录下的 `fixtures/`。
///
/// # Panics
///
/// 找不到仓库根目录下的 `fixtures/` 时 panic。
pub fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .canonicalize()
        .expect("找不到 fixtures/ 目录")
}

/// `paths`（相对 `fixtures/`）中不存在的那些。
fn missing_fixtures<'a>(root: &Path, paths: &[&'a str]) -> Vec<&'a str> {
    paths
        .iter()
        .copied()
        .filter(|p| !root.join(p).exists())
        .collect()
}

/// 只留在本地的测试数据（相对 `fixtures/` 的路径）是否都在。
///
/// 缺少时打印一行说明并返回 `false`，调用方应跳过测试；通常用 [`require_fixtures!`]。
///
/// # Panics
///
/// 设置了 `BILI23_REQUIRE_FIXTURES=1` 而数据不全时 panic，避免本地完整运行时悄悄跳过。
#[must_use]
pub fn fixtures_present(paths: &[&str]) -> bool {
    let missing = missing_fixtures(&fixtures_root(), paths);
    if missing.is_empty() {
        return true;
    }
    assert!(
        !std::env::var("BILI23_REQUIRE_FIXTURES").is_ok_and(|v| v == "1"),
        "BILI23_REQUIRE_FIXTURES=1，但缺少本地测试数据：{missing:?}"
    );
    eprintln!("跳过：缺少只留在本地的测试数据 {missing:?}（见 fixtures/README.md）");
    false
}

/// 缺少只留在本地的测试数据时，让当前测试函数直接返回（跳过）。
///
/// ```ignore
/// #[test]
/// fn wbi_golden() {
///     bili23_testkit::require_fixtures!("golden/wbi");
///     // …
/// }
/// ```
#[macro_export]
macro_rules! require_fixtures {
    ($($path:expr),+ $(,)?) => {
        if !$crate::fixtures_present(&[$($path),+]) {
            return;
        }
    };
}

/// 读取一个类别下的全部样例，按样例名排序。
///
/// # Panics
///
/// 目录不存在、文件不是合法的样例 JSON 时 panic（测试环境下这就是失败）。
pub fn load(category: &str) -> Vec<Case> {
    let dir = fixtures_root().join("golden").join(category);
    let mut cases: Vec<Case> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("读取 {} 失败：{e}", dir.display()))
        .map(|entry| entry.expect("读取目录项失败").path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .map(|p| parse_case(&p))
        .collect();
    cases.sort_by(|a, b| a.case.cmp(&b.case));
    assert!(!cases.is_empty(), "类别 {category} 下没有样例");
    cases
}

fn parse_case(path: &Path) -> Case {
    #[derive(Deserialize)]
    struct Raw {
        category: String,
        case: String,
        compare: String,
        input: Value,
        output: Value,
        #[serde(default)]
        notes: String,
    }
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("读取 {} 失败：{e}", path.display()));
    let raw: Raw =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("解析 {} 失败：{e}", path.display()));
    let compare = match raw.compare.as_str() {
        "exact" => Compare::Exact,
        "format" => Compare::Format,
        other => panic!("{}：未知的 compare 取值 {other}", path.display()),
    };
    Case {
        category: raw.category,
        case: raw.case,
        compare,
        input: raw.input,
        output: raw.output,
        notes: raw.notes,
        path: path.to_path_buf(),
    }
}

/// 已知差异的性质。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    /// 3.x 有意改变
    Intended,
    /// 3.x 的缺陷，暂时登记
    Bug,
}

/// `golden-diffs.toml` 中的一条登记。
#[derive(Debug, Clone, Deserialize)]
pub struct KnownDiff {
    /// 类别
    pub category: String,
    /// 样例名
    pub case: String,
    /// 性质
    pub kind: DiffKind,
    /// 理由
    pub reason: String,
    /// porting-ledger 中的锚点
    #[serde(default)]
    pub ledger: String,
}

/// 读取 `crates/testkit/golden-diffs.toml`。
///
/// # Panics
///
/// 登记文件无法读取、无法解析，或有登记缺少 `reason` / `ledger` 时 panic。
pub fn known_diffs() -> Vec<KnownDiff> {
    #[derive(Deserialize)]
    struct File {
        #[serde(default)]
        diff: Vec<KnownDiff>,
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("golden-diffs.toml");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("读取 {} 失败：{e}", path.display()));
    let file: File =
        toml::from_str(&text).unwrap_or_else(|e| panic!("解析 {} 失败：{e}", path.display()));
    for d in &file.diff {
        assert!(
            !d.reason.trim().is_empty(),
            "{}/{} 的登记缺少 reason",
            d.category,
            d.case
        );
        if d.kind == DiffKind::Intended {
            assert!(
                !d.ledger.trim().is_empty(),
                "{}/{} 是有意差异，必须写 ledger 锚点",
                d.category,
                d.case
            );
        }
    }
    file.diff
}

/// 一个类别的运行结果。
#[derive(Debug, Default)]
pub struct Report {
    /// 通过的样例
    pub passed: Vec<String>,
    /// 失败但已登记的样例
    pub known: Vec<String>,
    /// 失败且未登记的样例及原因
    pub unexpected: Vec<(String, String)>,
    /// 已登记但实际通过的样例（登记过期）
    pub stale: Vec<String>,
    /// 登记了但不存在的样例
    pub missing: Vec<String>,
}

impl Report {
    /// 是否全部符合预期。
    pub fn ok(&self) -> bool {
        self.unexpected.is_empty() && self.stale.is_empty() && self.missing.is_empty()
    }

    fn render(&self, category: &str) -> String {
        let mut s = format!(
            "类别 {category}：通过 {}，已登记差异 {}，意外失败 {}，过期登记 {}，不存在的登记 {}\n",
            self.passed.len(),
            self.known.len(),
            self.unexpected.len(),
            self.stale.len(),
            self.missing.len()
        );
        for (case, why) in &self.unexpected {
            let _ = writeln!(s, "--- 意外失败：{case}\n{why}");
        }
        for case in &self.stale {
            let _ = writeln!(
                s,
                "--- 已登记差异但实际通过（请删除 golden-diffs.toml 中的登记）：{case}"
            );
        }
        for case in &self.missing {
            let _ = writeln!(s, "--- 登记的样例不存在：{case}");
        }
        s
    }
}

/// 对一组样例逐个执行 `check`，并与登记的已知差异核对。纯函数，便于自测。
pub fn evaluate<F>(category: &str, cases: &[Case], diffs: &[KnownDiff], mut check: F) -> Report
where
    F: FnMut(&Case) -> Result<(), String>,
{
    let registered: BTreeMap<&str, &KnownDiff> = diffs
        .iter()
        .filter(|d| d.category == category)
        .map(|d| (d.case.as_str(), d))
        .collect();
    let mut report = Report::default();
    for case in cases {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(case)))
            .unwrap_or_else(|p| Err(format!("panic：{}", panic_message(&p))));
        match (result, registered.contains_key(case.case.as_str())) {
            (Ok(()), false) => report.passed.push(case.case.clone()),
            (Ok(()), true) => report.stale.push(case.case.clone()),
            (Err(_), true) => report.known.push(case.case.clone()),
            (Err(why), false) => report.unexpected.push((case.case.clone(), why)),
        }
    }
    for name in registered.keys() {
        if !cases.iter().any(|c| c.case == *name) {
            report.missing.push((*name).to_owned());
        }
    }
    report
}

fn panic_message(p: &Box<dyn std::any::Any + Send>) -> String {
    p.downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "（无法显示的 panic 负载）".to_owned())
}

/// 运行一个类别的全部样例；有任何不符合预期的情况时 panic 并打印报告。
///
/// 返回报告，调用方可以据此再做断言（例如"本类别不应有任何已登记差异"）。
pub fn run_category<F>(category: &str, check: F) -> Report
where
    F: FnMut(&Case) -> Result<(), String>,
{
    run_cases(category, &load(category), check)
}

/// 与 [`run_category`] 相同，但只运行给定的样例（例如按条件筛选后的子集）。
///
/// # Panics
///
/// 有任何不符合预期的样例（意外失败、过期登记、不存在的登记）时 panic，并打印报告。
pub fn run_cases<F>(category: &str, cases: &[Case], check: F) -> Report
where
    F: FnMut(&Case) -> Result<(), String>,
{
    let report = evaluate(category, cases, &known_diffs(), check);
    let text = report.render(category);
    assert!(report.ok(), "{text}");
    eprint!("{text}");
    report
}

/// 逐字节比对；不一致时给出第一个差异的位置与上下文。
///
/// # Errors
///
/// 不一致时返回描述首个差异位置与上下文的文本。
pub fn exact(expected: &str, actual: &str) -> Result<(), String> {
    if expected == actual {
        return Ok(());
    }
    let pos = expected
        .char_indices()
        .zip(actual.chars())
        .find(|((_, a), b)| a != b)
        .map_or_else(|| expected.len().min(actual.len()), |((i, _), _)| i);
    let line = expected[..pos.min(expected.len())].matches('\n').count() + 1;
    Err(format!(
        "第 {line} 行（字节 {pos}）起不一致；期望长度 {}，实际长度 {}\n  期望：{:?}\n  实际：{:?}",
        expected.len(),
        actual.len(),
        context(expected, pos),
        context(actual, pos)
    ))
}

fn context(s: &str, pos: usize) -> &str {
    let mut start = pos.saturating_sub(40).min(s.len());
    while !s.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = (pos + 60).min(s.len());
    while !s.is_char_boundary(end) {
        end += 1;
    }
    &s[start..end]
}

/// JSON 文本的"语义相等 + 格式规则一致"比对（P1 执行清单 Q3）。
///
/// 1. 两边解析后的值相等（对象键的顺序不计）；
/// 2. 去掉行尾逗号后，两边的行集合相同（行序不计）。这一步检查缩进、非 ASCII 是否转义、
///    数字的写法，弥补第 1 步看不到格式的问题。
///
/// 之所以不逐字节比对：2.x 的 JSON 产物保留服务端的键顺序，而样例输入在写盘时按键排序过，
/// 原始顺序已经丢失。
///
/// # Errors
///
/// 任一边不是合法 JSON、值不相等或格式不一致时返回说明。
pub fn json_semantic(expected: &str, actual: &str) -> Result<(), String> {
    let e: Value =
        serde_json::from_str(expected).map_err(|err| format!("期望值不是合法 JSON：{err}"))?;
    let a: Value =
        serde_json::from_str(actual).map_err(|err| format!("实际值不是合法 JSON：{err}"))?;
    if e != a {
        return Err(format!(
            "JSON 值不相等\n  期望：{}\n  实际：{}",
            truncate(&e.to_string()),
            truncate(&a.to_string())
        ));
    }
    let lines = |s: &str| {
        let mut v: Vec<String> = s
            .lines()
            .map(|l| l.strip_suffix(',').unwrap_or(l).to_owned())
            .collect();
        v.sort();
        v
    };
    let (le, la) = (lines(expected), lines(actual));
    if le != la {
        let only_e: Vec<&String> = le.iter().filter(|l| !la.contains(l)).take(5).collect();
        let only_a: Vec<&String> = la.iter().filter(|l| !le.contains(l)).take(5).collect();
        return Err(format!(
            "JSON 值相等，但格式不一致（缩进、转义或数字写法）\n  只在期望中：{only_e:?}\n  只在实际中：{only_a:?}"
        ));
    }
    Ok(())
}

fn truncate(s: &str) -> String {
    if s.chars().count() <= 300 {
        s.to_owned()
    } else {
        let head: String = s.chars().take(300).collect();
        format!("{head}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(name: &str) -> Case {
        Case {
            category: "t".into(),
            case: name.into(),
            compare: Compare::Exact,
            input: Value::Null,
            output: Value::Null,
            notes: String::new(),
            path: PathBuf::new(),
        }
    }

    fn diff(name: &str) -> KnownDiff {
        KnownDiff {
            category: "t".into(),
            case: name.into(),
            kind: DiffKind::Bug,
            reason: "r".into(),
            ledger: String::new(),
        }
    }

    #[test]
    fn evaluate_classifies_outcomes() {
        let cases = [case("pass"), case("known"), case("bad"), case("stale")];
        let diffs = [diff("known"), diff("stale"), diff("ghost")];
        let r = evaluate("t", &cases, &diffs, |c| match c.case.as_str() {
            "known" | "bad" => Err("x".into()),
            _ => Ok(()),
        });
        assert_eq!(r.passed, ["pass"]);
        assert_eq!(r.known, ["known"]);
        assert_eq!(r.unexpected.len(), 1);
        assert_eq!(r.stale, ["stale"]);
        assert_eq!(r.missing, ["ghost"]);
        assert!(!r.ok());
        let text = r.render("t");
        assert!(text.contains("意外失败：bad"));
    }

    #[test]
    fn evaluate_catches_panics() {
        let r = evaluate("t", &[case("p")], &[], |_| panic!("boom"));
        assert!(r.unexpected[0].1.contains("boom"));
        let r = evaluate("t", &[case("p")], &[], |_| std::panic::panic_any(1_u8));
        assert!(r.unexpected[0].1.contains("无法显示"));
    }

    #[test]
    fn evaluate_ignores_other_categories() {
        let mut d = diff("p");
        d.category = "other".into();
        let r = evaluate("t", &[case("p")], &[d], |_| Ok(()));
        assert!(r.ok());
    }

    #[test]
    fn exact_reports_position() {
        assert!(exact("abc", "abc").is_ok());
        let e = exact("line1\nabcdef", "line1\nabXdef").unwrap_err();
        assert!(e.contains("第 2 行"), "{e}");
        let e = exact("中文字符串", "中文字").unwrap_err();
        assert!(e.contains("期望长度 15"), "{e}");
    }

    #[test]
    fn json_semantic_rules() {
        let e = "{\n  \"b\": 1,\n  \"a\": \"中\"\n}";
        assert!(json_semantic(e, "{\n  \"a\": \"中\",\n  \"b\": 1\n}").is_ok());
        // 值不同
        assert!(json_semantic(e, "{\n  \"a\": \"中\",\n  \"b\": 2\n}").is_err());
        // 非 ASCII 被转义：值相等但格式不同
        let err = json_semantic(e, "{\n  \"a\": \"\\u4e2d\",\n  \"b\": 1\n}").unwrap_err();
        assert!(err.contains("格式不一致"), "{err}");
        // 缩进不同
        assert!(json_semantic(e, "{\n    \"a\": \"中\",\n    \"b\": 1\n}").is_err());
        assert!(json_semantic("not json", e).is_err());
        assert!(json_semantic(e, "not json").is_err());
    }

    #[test]
    fn missing_fixtures_lists_absent_paths() {
        let root = fixtures_root();
        assert!(missing_fixtures(&root, &["ffmpeg-inputs", "golden/ffmpeg"]).is_empty());
        assert_eq!(
            missing_fixtures(&root, &["ffmpeg-inputs", "no/such/dir"]),
            ["no/such/dir"]
        );
    }

    #[test]
    fn loads_real_fixtures_and_diffs() {
        crate::require_fixtures!("golden/wbi", "golden/risk");
        let cases = load("wbi");
        assert!(cases.iter().any(|c| c.case == "basic"));
        let basic = cases.iter().find(|c| c.case == "basic").unwrap();
        assert_eq!(basic.compare, Compare::Exact);
        assert!(basic.output_str("query").contains("w_rid="));
        assert!(basic.input_field("img_key").is_string());
        assert!(load("risk").iter().any(|c| c.compare == Compare::Format));
        let _ = known_diffs();
    }

    #[test]
    fn truncate_long_text() {
        assert_eq!(truncate("短"), "短");
        assert!(truncate(&"长".repeat(400)).ends_with('…'));
    }
}

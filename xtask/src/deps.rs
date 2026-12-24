//! `cargo xtask check-deps`：按 `xtask/deps-rules.toml` 检查 ADR-004 的依赖规则 D1～D6、ADR-010 的 D7，
//! 以及测试辅助 crate 的规则 T1（P1 执行清单第 1 项）。
//!
//! cargo-deny 的 `bans` 只能全局禁用某个 crate，做不到"按 crate 区分"，所以这些规则由本模块实现。

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use cargo_metadata::{DependencyKind, MetadataCommand};
use regex::Regex;
use serde::Deserialize;
use walkdir::WalkDir;

/// 规则配置，对应 `xtask/deps-rules.toml`。
#[derive(Debug, Deserialize)]
pub struct Rules {
    pure: PureRules,
    frontend: FrontendRules,
    apps: AppsRules,
    #[serde(default)]
    transport: TransportRules,
    adapters: AdapterRules,
    platform_cfg: PlatformCfgRules,
    #[serde(default)]
    dev_only: DevOnlyRules,
}

#[derive(Debug, Default, Deserialize)]
struct DevOnlyRules {
    crates: Vec<String>,
    /// 允许以普通依赖引用测试辅助的成员（开发工具本身，例如 xtask）
    #[serde(default)]
    allowed_dependents: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct PureRules {
    pure_data: Vec<String>,
    forbidden_transitive: Vec<String>,
    crates: Vec<PureCrate>,
}

#[derive(Debug, Deserialize)]
struct PureCrate {
    rule: String,
    name: String,
    internal: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct FrontendRules {
    forbidden: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct AppsRules {
    allowed_internal: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct TransportRules {
    crates: Vec<String>,
    allowed_internal: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct AdapterRules {
    crates: Vec<String>,
    allowed_edges: Vec<AllowedEdge>,
}

#[derive(Debug, Deserialize)]
struct AllowedEdge {
    from: String,
    to: String,
    #[allow(dead_code)]
    reason: String,
}

#[derive(Debug, Deserialize)]
struct PlatformCfgRules {
    allowed_crates: Vec<String>,
    exemptions: Vec<Exemption>,
}

#[derive(Debug, Deserialize)]
struct Exemption {
    path: String,
    #[allow(dead_code)]
    reason: String,
}

/// 依赖边的种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// 普通依赖
    Normal,
    /// 构建依赖
    Build,
    /// 开发依赖
    Dev,
}

/// 依赖图中的一条边。
#[derive(Debug, Clone)]
pub struct Edge {
    /// 被依赖包的 id
    pub to: String,
    /// 依赖种类（同一对包之间可能同时有多种）
    pub kinds: Vec<Kind>,
}

/// workspace 成员。
#[derive(Debug, Clone)]
pub struct Member {
    /// 包 id
    pub id: String,
    /// 包名
    pub name: String,
    /// 相对 workspace 根的目录，用 `/` 分隔
    pub rel_dir: String,
}

/// 检查所需的依赖图模型，与 `cargo metadata` 解耦，便于单元测试。
#[derive(Debug, Default)]
pub struct Model {
    /// workspace 成员
    pub members: Vec<Member>,
    /// 包 id → 包名（含全部外部包）
    pub names: HashMap<String, String>,
    /// 包 id → 出边
    pub edges: HashMap<String, Vec<Edge>>,
}

/// 一条违规。
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Violation {
    /// 规则编号，例如 `D1`
    pub rule: String,
    /// 说明
    pub message: String,
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.rule, self.message)
    }
}

fn matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => pattern == name,
    }
}

fn matches_any(patterns: &[String], name: &str) -> bool {
    patterns.iter().any(|p| matches(p, name))
}

impl Model {
    fn member_by_name(&self, name: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.name == name)
    }

    fn is_member(&self, id: &str) -> bool {
        self.members.iter().any(|m| m.id == id)
    }

    fn name<'a>(&'a self, id: &'a str) -> &'a str {
        self.names.get(id).map_or(id, String::as_str)
    }

    /// 直接依赖（按种类过滤）。
    fn direct<'a>(&'a self, id: &str, kinds: &'a [Kind]) -> impl Iterator<Item = &'a Edge> + 'a {
        self.edges
            .get(id)
            .into_iter()
            .flatten()
            .filter(move |e| e.kinds.iter().any(|k| kinds.contains(k)))
    }

    /// 依赖闭包（不含自身）。`first_kinds` 用于第一层，之后只沿 normal/build 边。
    /// 返回 包 id → 从起点到该包的路径（包名）。
    fn closure(&self, start: &str, first_kinds: &[Kind]) -> BTreeMap<String, Vec<String>> {
        let mut seen: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut stack: Vec<(String, Vec<String>)> = self
            .direct(start, first_kinds)
            .map(|e| (e.to.clone(), vec![self.name(&e.to).to_owned()]))
            .collect();
        while let Some((id, path)) = stack.pop() {
            if seen.contains_key(&id) {
                continue;
            }
            for e in self.direct(&id, &[Kind::Normal, Kind::Build]) {
                if !seen.contains_key(&e.to) {
                    let mut p = path.clone();
                    p.push(self.name(&e.to).to_owned());
                    stack.push((e.to.clone(), p));
                }
            }
            seen.insert(id, path);
        }
        seen
    }
}

const NON_DEV: &[Kind] = &[Kind::Normal, Kind::Build];

/// 检查 D1～D5（D6 需要扫描源码，见 [`check_platform_cfg`]）。
pub fn check_graph(model: &Model, rules: &Rules) -> Vec<Violation> {
    let mut out = Vec::new();
    check_pure(model, rules, &mut out);
    check_frontend(model, rules, &mut out);
    check_apps(model, rules, &mut out);
    check_transport(model, rules, &mut out);
    check_adapters(model, rules, &mut out);
    check_dev_only(model, rules, &mut out);
    out.sort();
    out
}

fn check_pure(model: &Model, rules: &Rules, out: &mut Vec<Violation>) {
    for pc in &rules.pure.crates {
        let Some(member) = model.member_by_name(&pc.name) else {
            continue; // 该 crate 尚未建立
        };
        for e in model.direct(&member.id, NON_DEV) {
            let dep = model.name(&e.to);
            let ok = if model.is_member(&e.to) {
                pc.internal.iter().any(|n| n == dep)
            } else {
                matches_any(&rules.pure.pure_data, dep)
            };
            if !ok {
                out.push(Violation {
                    rule: pc.rule.clone(),
                    message: format!(
                        "`{}` 直接依赖了 `{dep}`，它不在纯数据类白名单或允许的内部 crate 中",
                        pc.name
                    ),
                });
            }
        }
        for (id, path) in model.closure(&member.id, NON_DEV) {
            let dep = model.name(&id);
            if matches_any(&rules.pure.forbidden_transitive, dep) {
                out.push(Violation {
                    rule: pc.rule.clone(),
                    message: format!(
                        "`{}` 的依赖闭包中出现了禁止的 `{dep}`（路径：{} → {}）",
                        pc.name,
                        pc.name,
                        path.join(" → ")
                    ),
                });
            }
        }
    }
}

fn is_app(member: &Member) -> bool {
    member.rel_dir.starts_with("apps/")
}

fn check_frontend(model: &Model, rules: &Rules, out: &mut Vec<Violation>) {
    for m in model.members.iter().filter(|m| !is_app(m)) {
        for (id, path) in model.closure(&m.id, NON_DEV) {
            let dep = model.name(&id);
            if matches_any(&rules.frontend.forbidden, dep) {
                out.push(Violation {
                    rule: "D3".into(),
                    message: format!(
                        "非前端 crate `{}` 依赖了前端或终端 UI 类 crate `{dep}`（路径：{} → {}）",
                        m.name,
                        m.name,
                        path.join(" → ")
                    ),
                });
            }
        }
    }
}

fn check_apps(model: &Model, rules: &Rules, out: &mut Vec<Violation>) {
    for m in model.members.iter().filter(|m| is_app(m)) {
        for e in model.direct(&m.id, NON_DEV) {
            if !model.is_member(&e.to) {
                continue;
            }
            let dep = model.name(&e.to);
            if !rules.apps.allowed_internal.iter().any(|n| n == dep) {
                out.push(Violation {
                    rule: "D4".into(),
                    message: format!(
                        "前端 `{}` 直接依赖了实现层 crate `{dep}`；前端只能依赖 {}",
                        m.name,
                        rules.apps.allowed_internal.join("、")
                    ),
                });
            }
        }
    }
}

fn check_transport(model: &Model, rules: &Rules, out: &mut Vec<Violation>) {
    for m in model
        .members
        .iter()
        .filter(|m| rules.transport.crates.contains(&m.name))
    {
        for e in model.direct(&m.id, NON_DEV) {
            let dep = model.name(&e.to);
            if model.is_member(&e.to) && !rules.transport.allowed_internal.iter().any(|n| n == dep)
            {
                out.push(Violation {
                    rule: "D7".into(),
                    message: format!(
                        "传输层 `{}` 直接依赖了 `{dep}`；它只能依赖 {}",
                        m.name,
                        rules.transport.allowed_internal.join("、")
                    ),
                });
            }
        }
    }
}

fn check_adapters(model: &Model, rules: &Rules, out: &mut Vec<Violation>) {
    let adapters: Vec<&Member> = model
        .members
        .iter()
        .filter(|m| rules.adapters.crates.contains(&m.name))
        .collect();
    let all = &[Kind::Normal, Kind::Build, Kind::Dev];
    // 适配器之间的直接依赖
    let mut graph: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for a in &adapters {
        for e in model.direct(&a.id, all) {
            let dep = model.name(&e.to);
            // 对自身的 dev 依赖（为集成测试打开 feature，例如 bili23-api 的 replay）不是适配器之间的依赖
            if e.to == a.id {
                continue;
            }
            if adapters.iter().any(|b| b.id == e.to) {
                graph.entry(a.name.as_str()).or_default().insert(dep);
                let allowed = rules
                    .adapters
                    .allowed_edges
                    .iter()
                    .any(|ae| ae.from == a.name && ae.to == dep);
                if !allowed {
                    out.push(Violation {
                        rule: "D5".into(),
                        message: format!(
                            "适配器 `{}` 直接依赖了适配器 `{dep}`，该依赖未在 adapters.allowed_edges 中登记；\
                             跨 crate 协作应经 bili23-app 编排或经 domain 中的 trait 完成",
                            a.name
                        ),
                    });
                }
            }
        }
    }
    // 环检测（含 dev 依赖）
    for start in graph.keys() {
        let mut stack = vec![(*start, vec![*start])];
        let mut visited = BTreeSet::new();
        while let Some((node, path)) = stack.pop() {
            for next in graph.get(node).into_iter().flatten() {
                if next == start {
                    // 只从环上字典序最小的节点报告一次
                    if path.iter().all(|p| p >= start) {
                        let mut p = path.clone();
                        p.push(next);
                        out.push(Violation {
                            rule: "D5".into(),
                            message: format!("适配器之间形成依赖环：{}", p.join(" → ")),
                        });
                    }
                } else if visited.insert(*next) {
                    let mut p = path.clone();
                    p.push(next);
                    stack.push((next, p));
                }
            }
        }
    }
}

/// T1：测试辅助 crate 只允许作为 dev-dependency 出现。
fn check_dev_only(model: &Model, rules: &Rules, out: &mut Vec<Violation>) {
    for m in &model.members {
        if rules.dev_only.allowed_dependents.contains(&m.name) {
            continue;
        }
        for e in model.direct(&m.id, NON_DEV) {
            let dep = model.name(&e.to);
            if model.is_member(&e.to) && rules.dev_only.crates.iter().any(|n| n == dep) {
                out.push(Violation {
                    rule: "T1".into(),
                    message: format!(
                        "`{}` 以 normal / build 依赖引用了测试辅助 crate `{dep}`，它只能出现在 dev-dependencies 中",
                        m.name
                    ),
                });
            }
        }
    }
}

/// D6：扫描源码中的平台条件编译。`root` 为 workspace 根目录。
pub fn check_platform_cfg(root: &Path, model: &Model, rules: &Rules) -> Result<Vec<Violation>> {
    let attr = Regex::new(r"(#!?\[\s*cfg(_attr)?\s*\(|\bcfg!\s*\()")?;
    let cond = Regex::new(
        // 分两行写，避免本文件自己命中
        concat!(r"\b(target_os|target_family|", r"windows|unix)\b"),
    )?;
    let section = Regex::new(r"^\s*\[\s*target\.")?;
    let mut out = Vec::new();
    for m in &model.members {
        if rules.platform_cfg.allowed_crates.contains(&m.name) {
            continue;
        }
        let dir = root.join(&m.rel_dir);
        for entry in WalkDir::new(&dir).into_iter().filter_entry(|e| {
            let n = e.file_name().to_string_lossy();
            n != "target" && n != "node_modules"
        }) {
            let entry = entry?;
            let path = entry.path();
            let is_rs = path.extension().is_some_and(|e| e == "rs");
            let is_manifest = path.file_name().is_some_and(|n| n == "Cargo.toml");
            if !entry.file_type().is_file() || !(is_rs || is_manifest) {
                continue;
            }
            let rel = rel_path(root, path);
            if rules.platform_cfg.exemptions.iter().any(|e| e.path == rel) {
                continue;
            }
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("读取 {} 失败", path.display()))?;
            for (i, line) in text.lines().enumerate() {
                let hit = if is_rs {
                    attr.is_match(line) && cond.is_match(line)
                } else {
                    section.is_match(line) && cond.is_match(line)
                };
                if hit {
                    out.push(Violation {
                        rule: "D6".into(),
                        message: format!(
                            "{rel}:{}：平台条件编译只允许出现在 bili23-platform（及 apps/gui），\
                             确需例外请在 platform_cfg.exemptions 中登记：{}",
                            i + 1,
                            line.trim()
                        ),
                    });
                }
            }
        }
    }
    Ok(out)
}

fn rel_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// 从 `cargo metadata` 构建模型。
pub fn load_model(root: &Path) -> Result<Model> {
    let meta = MetadataCommand::new()
        .current_dir(root)
        .exec()
        .context("运行 cargo metadata 失败")?;
    let resolve = meta
        .resolve
        .as_ref()
        .context("cargo metadata 没有返回 resolve")?;
    let ws_root: PathBuf = meta.workspace_root.clone().into();
    let mut model = Model::default();
    for p in &meta.packages {
        model.names.insert(p.id.repr.clone(), p.name.to_string());
    }
    for id in &meta.workspace_members {
        let p = &meta[id];
        let dir: PathBuf = p
            .manifest_path
            .parent()
            .context("manifest 没有父目录")?
            .into();
        model.members.push(Member {
            id: id.repr.clone(),
            name: p.name.to_string(),
            rel_dir: rel_path(&ws_root, &dir),
        });
    }
    for node in &resolve.nodes {
        let edges = node
            .deps
            .iter()
            .map(|d| Edge {
                to: d.pkg.repr.clone(),
                kinds: d
                    .dep_kinds
                    .iter()
                    .map(|k| match k.kind {
                        DependencyKind::Development => Kind::Dev,
                        DependencyKind::Build => Kind::Build,
                        _ => Kind::Normal,
                    })
                    .collect(),
            })
            .collect();
        model.edges.insert(node.id.repr.clone(), edges);
    }
    Ok(model)
}

/// 读取规则文件。
pub fn load_rules(root: &Path) -> Result<Rules> {
    let path = root.join("xtask/deps-rules.toml");
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("读取 {} 失败", path.display()))?;
    toml::from_str(&text).with_context(|| format!("解析 {} 失败", path.display()))
}

/// 命令入口。
pub fn run(root: &Path) -> Result<bool> {
    let rules = load_rules(root)?;
    let model = load_model(root)?;
    let mut violations = check_graph(&model, &rules);
    violations.extend(check_platform_cfg(root, &model, &rules)?);
    if violations.is_empty() {
        println!(
            "check-deps：{} 个 workspace 成员全部符合 D1～D7、T1",
            model.members.len()
        );
        return Ok(true);
    }
    for v in &violations {
        eprintln!("{v}");
    }
    eprintln!("check-deps：发现 {} 处违规（ADR-004 §3）", violations.len());
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> Rules {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        load_rules(root).unwrap()
    }

    struct Builder(Model);

    impl Builder {
        fn new() -> Self {
            Self(Model::default())
        }
        fn member(mut self, name: &str, dir: &str) -> Self {
            self.0.names.insert(name.into(), name.into());
            self.0.members.push(Member {
                id: name.into(),
                name: name.into(),
                rel_dir: dir.into(),
            });
            self
        }
        fn dep(mut self, from: &str, to: &str, kind: Kind) -> Self {
            self.0.names.entry(to.into()).or_insert_with(|| to.into());
            self.0.edges.entry(from.into()).or_default().push(Edge {
                to: to.into(),
                kinds: vec![kind],
            });
            self
        }
        fn rules_hit(self) -> Vec<String> {
            check_graph(&self.0, &rules())
                .into_iter()
                .map(|v| v.rule)
                .collect()
        }
    }

    #[test]
    fn clean_graph_passes() {
        let hits = Builder::new()
            .member("bili23-domain", "crates/domain")
            .member("bili23-naming", "crates/naming")
            .member("bili23-cli", "apps/cli")
            .dep("bili23-domain", "serde", Kind::Normal)
            .dep("bili23-naming", "bili23-domain", Kind::Normal)
            .dep("bili23-naming", "tokio", Kind::Dev) // dev 依赖不受 D1/D2 限制
            .dep("bili23-cli", "bili23-domain", Kind::Normal)
            .rules_hit();
        assert!(hits.is_empty(), "{hits:?}");
    }

    #[test]
    fn d1_direct_and_transitive() {
        let hits = Builder::new()
            .member("bili23-domain", "crates/domain")
            .dep("bili23-domain", "serde", Kind::Normal)
            .dep("serde", "tokio", Kind::Normal)
            .rules_hit();
        assert_eq!(hits, ["D1"]);

        let hits = Builder::new()
            .member("bili23-domain", "crates/domain")
            .dep("bili23-domain", "tokio", Kind::Normal)
            .rules_hit();
        assert_eq!(hits, ["D1", "D1"]); // 直接依赖不在白名单 + 闭包中出现禁止项
    }

    #[test]
    fn d2_naming_internal() {
        let hits = Builder::new()
            .member("bili23-naming", "crates/naming")
            .member("bili23-store", "crates/store")
            .dep("bili23-naming", "bili23-store", Kind::Normal)
            .rules_hit();
        assert_eq!(hits, ["D2"]);
    }

    #[test]
    fn d3_frontend_crate_outside_apps() {
        let hits = Builder::new()
            .member("bili23-media", "crates/media")
            .dep("bili23-media", "anyhow", Kind::Normal)
            .dep("anyhow", "tauri-utils", Kind::Build)
            .rules_hit();
        assert_eq!(hits, ["D3"]);

        let hits = Builder::new()
            .member("bili23-gui", "apps/gui/src-tauri")
            .dep("bili23-gui", "tauri", Kind::Normal)
            .rules_hit();
        assert!(hits.is_empty());
    }

    #[test]
    fn d4_apps_only_depend_on_app_layer() {
        let hits = Builder::new()
            .member("bili23-cli", "apps/cli")
            .member("bili23-store", "crates/store")
            .dep("bili23-cli", "bili23-store", Kind::Normal)
            .rules_hit();
        assert_eq!(hits, ["D4"]);
    }

    #[test]
    fn d7_transport_only_depends_on_app_layer() {
        let hits = Builder::new()
            .member("bili23-rpc", "crates/rpc")
            .member("bili23-app", "crates/app")
            .member("bili23-store", "crates/store")
            .dep("bili23-rpc", "bili23-app", Kind::Normal)
            .dep("bili23-rpc", "rmcp", Kind::Normal)
            .dep("bili23-rpc", "bili23-store", Kind::Normal)
            .rules_hit();
        assert_eq!(hits, ["D7"]);
    }

    #[test]
    fn d5_adapter_edges_and_cycles() {
        let hits = Builder::new()
            .member("bili23-store", "crates/store")
            .member("bili23-media", "crates/media")
            .dep("bili23-store", "bili23-media", Kind::Normal)
            .dep("bili23-media", "bili23-store", Kind::Dev)
            .rules_hit();
        // 两条未登记的直接依赖 + 一个环
        assert_eq!(hits, ["D5", "D5", "D5"]);
        // 对自身的 dev 依赖（打开测试用 feature）不算
        let hits = Builder::new()
            .member("bili23-api", "crates/api")
            .dep("bili23-api", "bili23-api", Kind::Dev)
            .rules_hit();
        assert!(hits.is_empty(), "{hits:?}");
    }

    #[test]
    fn d6_platform_cfg_outside_platform() {
        let root = std::env::temp_dir().join(format!("xtask-d6-{}", std::process::id()));
        let src = root.join("crates/naming/src");
        let plat = root.join("crates/platform/src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&plat).unwrap();
        let attr = ["#[cfg(target", "_os = \"win", "dows\")]\nfn f() {}\n"].concat();
        std::fs::write(src.join("lib.rs"), &attr).unwrap();
        std::fs::write(plat.join("lib.rs"), &attr).unwrap();
        std::fs::write(src.join("ok.rs"), "#[cfg(test)]\nmod t {}\n").unwrap();
        let model = Builder::new()
            .member("bili23-naming", "crates/naming")
            .member("bili23-platform", "crates/platform")
            .0;
        let v = check_platform_cfg(&root, &model, &rules()).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(v.len(), 1, "{v:?}");
        assert!(v[0].message.starts_with("crates/naming/src/lib.rs:1"));
    }

    #[test]
    fn t1_testkit_only_as_dev_dependency() {
        let hits = Builder::new()
            .member("bili23-naming", "crates/naming")
            .member("bili23-testkit", "crates/testkit")
            .dep("bili23-naming", "bili23-testkit", Kind::Dev)
            .rules_hit();
        assert!(hits.is_empty(), "{hits:?}");

        let hits = Builder::new()
            .member("bili23-media", "crates/media")
            .member("bili23-testkit", "crates/testkit")
            .dep("bili23-media", "bili23-testkit", Kind::Normal)
            .rules_hit();
        assert_eq!(hits, ["T1"]);
    }

    #[test]
    fn wildcard_matching() {
        assert!(matches("tauri-*", "tauri-utils"));
        assert!(!matches("tauri-*", "tauri"));
        assert!(matches("tauri", "tauri"));
    }
}

//! 命名规则库与 `naming.*` 用例（草案 02 §4.3、§8.2、§10；P5-04、P5-22）。
//!
//! - 自定义规则以 AST 存放在配置目录的 `naming-rules.json`；内置规则（`builtin.*`）由代码提供，只读；
//! - "哪个命名上下文用哪条规则"只有一处依据：配置 `naming.bindings`，没有绑定的上下文用 `builtin.<上下文>`；
//! - 规则文件是用户的数据：读不了时如实报错，不当作空库处理，否则下一次保存会把它覆盖掉。

use std::collections::BTreeMap;
use std::path::PathBuf;

use bili23_domain::{ConfigChange, CoreError, ErrorCode, NamingContext, NodeId, SessionId};
use bili23_naming::ast::RULE_SCHEMA_VERSION;
use bili23_naming::catalog::{Availability, EvalStage, VarGroup};
use bili23_naming::defaults::{default_rule, media_server_rule, single_video_rule};
use bili23_naming::render::{DropTrace, VarTrace};
use bili23_naming::validate::{has_errors, validate};
use bili23_naming::{
    CATALOG_VERSION, Catalog, Diagnostic, DispatchReason, ImportResult, LimitOptions, NamingRule,
    RenderContext, RuleOptions, Template, Value, VarSource, VarType, text,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::App;

/// 规则文件的版本。
const RULES_VERSION: u32 = 1;

/// `naming-rules.json`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RulesFile {
    schema_version: u32,
    rules: Vec<NamingRule>,
}

/// 一条规则及其文本形式。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RuleView {
    /// 规则
    pub rule: NamingRule,
    /// 模板的规范文本
    pub text: String,
    /// 内置规则（只读）
    pub builtin: bool,
}

/// `naming.rules.list`：规则库与绑定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RuleBook {
    /// 自定义规则在前（按建立顺序），内置规则在后
    pub rules: Vec<RuleView>,
    /// 每个命名上下文下载时用的规则 ID（没有另外设置的是 `builtin.<上下文>`）
    pub bindings: BTreeMap<NamingContext, String>,
}

/// `naming.rules.save` 的参数。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
pub struct RuleDraft {
    /// 修改已有的规则时给出；新建时不给
    #[serde(default)]
    pub id: Option<String>,
    /// 显示名
    pub name: String,
    /// 模板
    pub template: Template,
    /// 规则选项
    #[serde(default)]
    pub options: RuleOptions,
}

/// 变量目录中的一项（`naming.variables`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct VariableView {
    /// 变量名
    pub name: String,
    /// 类型
    #[serde(rename = "type")]
    pub ty: VarType,
    /// 分组
    pub group: VarGroup,
    /// 求值时机
    pub eval_stage: EvalStage,
    /// 示例值
    pub sample: Value,
    /// 在各命名上下文中的可用性
    pub availability: BTreeMap<NamingContext, Availability>,
}

/// `naming.preview` 的结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct NamingPreview {
    /// 模板的规范文本
    pub text: String,
    /// 能不能保存（没有错误级的诊断）
    pub valid: bool,
    /// 对模板本身的诊断（含"这个上下文没有这个变量"的警告）
    pub diagnostics: Vec<Diagnostic>,
    /// 各样本的渲染结果；模板有错误时为空
    pub samples: Vec<SamplePreview>,
}

/// 一个样本的渲染结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SamplePreview {
    /// 样本所属的命名上下文
    pub context: NamingContext,
    /// 这个样本去掉了"有时才有"的变量（用来看可选段、可选目录层省略后的样子）
    pub minimal: bool,
    /// 路径段（最后一段是文件基名，不含扩展名）
    pub segments: Vec<String>,
    /// 变量的渲染过程
    pub vars: Vec<VarTrace>,
    /// 被省略的可选段、可选目录层
    pub dropped: Vec<DropTrace>,
    /// 诊断
    pub diagnostics: Vec<Diagnostic>,
}

/// `naming.preview`（真实条目）：一个节点会用哪条规则、存成什么路径。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct NodeNaming {
    /// 节点
    pub node_id: NodeId,
    /// 命名上下文
    pub context: NamingContext,
    /// 为什么是这个上下文
    pub reason: DispatchReason,
    /// 用的规则
    pub rule_id: String,
    /// 规则的显示名（内置规则与 ID 相同）
    pub rule_name: String,
    /// 相对输出目录的路径段；选定码流后才有值的变量显示为占位符 `{变量名}`
    pub segments: Vec<String>,
}

/// 建任务与预览时按上下文取规则。
pub(crate) struct RulePicker {
    chosen: Option<String>,
    bindings: BTreeMap<String, String>,
    custom: Vec<NamingRule>,
}

impl RulePicker {
    pub(crate) fn pick(&self, ctx: NamingContext) -> Result<NamingRule, CoreError> {
        let Some(id) = self
            .chosen
            .as_ref()
            .or_else(|| self.bindings.get(ctx.as_str()))
        else {
            return Ok(default_rule(ctx));
        };
        builtin_rule(id)
            .or_else(|| self.custom.iter().find(|r| &r.id == id).cloned())
            .ok_or_else(|| no_such_rule(id))
    }
}

fn no_such_rule(id: &str) -> CoreError {
    CoreError::new(ErrorCode::ArgInvalidNamingRule, "no such naming rule")
        .with("rule_id", id.to_owned())
        .with("reason", "not_found")
}

fn is_builtin(id: &str) -> bool {
    id.starts_with("builtin.")
}

/// 不属于某个上下文、由用户选用的内置规则。
fn optional_rules() -> [NamingRule; 2] {
    [media_server_rule(), single_video_rule()]
}

fn builtin_rule(id: &str) -> Option<NamingRule> {
    if let Some(r) = optional_rules().into_iter().find(|r| r.id == id) {
        return Some(r);
    }
    NamingContext::from_code(id.strip_prefix("builtin.")?).map(default_rule)
}

fn view(rule: NamingRule) -> RuleView {
    RuleView {
        text: text::format(&rule.template),
        builtin: is_builtin(&rule.id),
        rule,
    }
}

/// 上下文的示例变量表；`minimal` 时去掉"有时才有"的变量。
fn sample_vars(catalog: &Catalog, ctx: NamingContext, minimal: bool) -> BTreeMap<String, Value> {
    catalog
        .vars
        .iter()
        .filter(|v| match v.availability(ctx) {
            Availability::Always => true,
            Availability::Sometimes => !minimal,
            Availability::Never => false,
        })
        .map(|v| (v.name.clone(), v.sample.clone()))
        .collect()
}

/// 文件名一层必须存在且有内容，否则所有条目都会叫 `_`。
fn has_file_name(t: &Template) -> bool {
    t.segments
        .last()
        .is_some_and(|s| !s.optional && !s.fragments.is_empty())
}

impl App {
    fn rules_path(&self) -> PathBuf {
        self.inner.paths.config.join("naming-rules.json")
    }

    fn load_rules(&self) -> Result<Vec<NamingRule>, CoreError> {
        let path = self.rules_path();
        let Some(f) = bili23_store::state::load_json::<RulesFile>(&path)? else {
            return Ok(Vec::new());
        };
        if f.schema_version > RULES_VERSION {
            return Err(
                CoreError::new(ErrorCode::CfgVersionTooNew, "naming rules file is newer")
                    .with("path", path.to_string_lossy().into_owned()),
            );
        }
        Ok(f.rules)
    }

    /// 读出规则、修改、写回；整个过程持锁，并发的保存不会互相覆盖。
    fn edit_rules<T>(
        &self,
        f: impl FnOnce(&mut Vec<NamingRule>) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        let _guard = self
            .inner
            .naming_rules
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut rules = self.load_rules()?;
        let out = f(&mut rules)?;
        bili23_store::state::save_json(
            &self.rules_path(),
            &RulesFile {
                schema_version: RULES_VERSION,
                rules,
            },
        )?;
        Ok(out)
    }

    /// 取规则的入口：`chosen` 是这一次临时改用的规则，对所有条目生效。只用到内置规则时不读规则文件。
    pub(crate) fn rule_picker(&self, chosen: Option<&str>) -> Result<RulePicker, CoreError> {
        let bindings = self.config().naming.bindings;
        let needs_custom = match chosen {
            Some(id) => !is_builtin(id),
            None => bindings.values().any(|id| !is_builtin(id)),
        };
        Ok(RulePicker {
            chosen: chosen.map(str::to_owned),
            bindings,
            custom: if needs_custom {
                self.load_rules()?
            } else {
                Vec::new()
            },
        })
    }

    /// `naming.variables`：变量目录，附带每个变量在各上下文中的可用性。
    pub async fn naming_variables(&self) -> Vec<VariableView> {
        Catalog::builtin()
            .vars
            .into_iter()
            .filter(|v| !v.deprecated)
            .map(|v| VariableView {
                availability: NamingContext::ALL
                    .iter()
                    .map(|c| (*c, v.availability(*c)))
                    .collect(),
                name: v.name,
                ty: v.ty,
                group: v.group,
                eval_stage: v.eval_stage,
                sample: v.sample,
            })
            .collect()
    }

    /// `naming.rules.list` 与 `naming.bindings.get`。
    ///
    /// # Errors
    ///
    /// 规则文件读不了（`IO_*`、`CFG_INVALID`）或来自更新的版本（`CFG_VERSION_TOO_NEW`）。
    pub async fn naming_rules(&self) -> Result<RuleBook, CoreError> {
        let configured = self.config().naming.bindings;
        let builtin = NamingContext::ALL
            .iter()
            .map(|c| default_rule(*c))
            .chain(optional_rules());
        Ok(RuleBook {
            rules: self
                .load_rules()?
                .into_iter()
                .chain(builtin)
                .map(view)
                .collect(),
            bindings: NamingContext::ALL
                .iter()
                .map(|c| {
                    let id = configured.get(c.as_str()).cloned();
                    (*c, id.unwrap_or_else(|| default_rule(*c).id))
                })
                .collect(),
        })
    }

    /// `naming.rules.save`：新建或修改一条自定义规则，保存前做严格校验。
    ///
    /// # Errors
    ///
    /// 模板没有通过校验、没有文件名一层、要改的规则不存在或是内置规则（`ARG_INVALID_NAMING_RULE`）；
    /// 规则文件读写失败。
    pub async fn naming_rule_save(&self, draft: RuleDraft) -> Result<RuleView, CoreError> {
        let diags = validate(&draft.template, &Catalog::builtin(), None);
        if has_errors(&diags) {
            return Err(CoreError::new(
                ErrorCode::ArgInvalidNamingRule,
                "naming rule is not valid",
            )
            .with(
                "diagnostics",
                serde_json::to_value(&diags).unwrap_or_default(),
            ));
        }
        if !has_file_name(&draft.template) {
            return Err(
                CoreError::new(ErrorCode::ArgInvalidNamingRule, "empty file name")
                    .with("reason", "empty_file_name"),
            );
        }
        let rule = NamingRule {
            id: draft
                .id
                .clone()
                .unwrap_or_else(|| format!("rule_{}", uuid::Uuid::now_v7().simple())),
            name: draft.name.trim().to_owned(),
            schema_version: RULE_SCHEMA_VERSION,
            catalog_version: CATALOG_VERSION,
            template: draft.template,
            options: draft.options,
        };
        let saved = rule.clone();
        self.edit_rules(|rules| {
            if draft.id.is_none() {
                rules.push(rule);
                return Ok(());
            }
            let old = rules
                .iter_mut()
                .find(|r| r.id == rule.id)
                .ok_or_else(|| no_such_rule(&rule.id))?;
            *old = rule;
            Ok(())
        })?;
        Ok(view(saved))
    }

    /// `naming.rules.delete`：删除一条自定义规则；用着它的上下文改回内置规则。已经建好的任务带着规则快照，不受影响。
    ///
    /// # Errors
    ///
    /// 规则不存在或是内置规则（`ARG_INVALID_NAMING_RULE`）；读写失败。
    pub async fn naming_rule_delete(&self, id: &str) -> Result<RuleBook, CoreError> {
        if !self.load_rules()?.iter().any(|r| r.id == id) {
            return Err(no_such_rule(id));
        }
        // 先解除绑定再删：中途失败时最多是规则没删掉，不会留下指向空处的绑定
        self.edit_bindings(|b| b.retain(|_, v| v != id))?;
        self.edit_rules(|rules| {
            rules.retain(|r| r.id != id);
            Ok(())
        })?;
        self.naming_rules().await
    }

    /// `naming.bindings.set`：设置一个上下文下载时用的规则；`rule_id` 为 `None` 时改回内置规则。
    ///
    /// # Errors
    ///
    /// 规则不存在（`ARG_INVALID_NAMING_RULE`）；配置写盘失败。
    pub async fn naming_bind(
        &self,
        context: NamingContext,
        rule_id: Option<&str>,
    ) -> Result<RuleBook, CoreError> {
        let default = default_rule(context).id;
        let id = rule_id.filter(|id| *id != default);
        if let Some(id) = id
            && builtin_rule(id).is_none()
            && !self.load_rules()?.iter().any(|r| r.id == id)
        {
            return Err(no_such_rule(id));
        }
        self.edit_bindings(|b| {
            match id {
                Some(id) => b.insert(context.as_str().to_owned(), id.to_owned()),
                None => b.remove(context.as_str()),
            };
        })?;
        self.naming_rules().await
    }

    fn edit_bindings(
        &self,
        f: impl FnOnce(&mut BTreeMap<String, String>),
    ) -> Result<Option<ConfigChange>, CoreError> {
        let mut cfg = self.saved_config();
        let old = cfg.naming.bindings.clone();
        f(&mut cfg.naming.bindings);
        if cfg.naming.bindings == old {
            return Ok(None);
        }
        self.commit_config("naming.bindings", cfg).map(Some)
    }

    /// `naming.parse_text`：文本语法转 AST（草案 02 §9）。
    ///
    /// # Errors
    ///
    /// 文本不合语法（`ARG_INVALID_NAMING_RULE`，`context.syntax` 是错误种类，`context.offset` 是按字符计的位置）。
    pub async fn naming_parse_text(&self, source: &str) -> Result<Template, CoreError> {
        text::parse(source).map_err(|e| {
            CoreError::new(ErrorCode::ArgInvalidNamingRule, e.to_string())
                .with("syntax", serde_json::to_value(e.kind).unwrap_or_default())
                .with("offset", e.offset as u64)
        })
    }

    /// `naming.import_v2`：把用户粘贴的一条 2.x 规则转换成 3.x 规则（草案 02 §9.1）。不读取 2.x 的任何文件。
    pub async fn naming_import_v2(&self, source: &str) -> ImportResult {
        bili23_naming::import_v2(source, &Catalog::builtin())
    }

    /// `naming.preview`（示例值）与 `naming.validate`：校验模板，并用变量目录中的示例值逐个上下文渲染。
    /// 每个上下文先给出变量齐全的样本；模板用到了"有时才有"的变量、省略后结果不同时，再给一个 `minimal` 样本。
    pub async fn naming_preview(
        &self,
        template: &Template,
        options: RuleOptions,
        contexts: &[NamingContext],
    ) -> NamingPreview {
        let catalog = Catalog::builtin();
        let mut diagnostics = validate(template, &catalog, None);
        for c in contexts {
            for d in validate(template, &catalog, Some(*c)) {
                if !diagnostics.contains(&d) {
                    diagnostics.push(d);
                }
            }
        }
        let cfg = self.config();
        let mut ctx =
            RenderContext::new(&catalog, crate::pipeline::time_zone(&cfg.naming.timezone));
        ctx.options = options;
        ctx.limits = Some(self.preview_limits());
        let mut samples: Vec<SamplePreview> = Vec::new();
        for c in contexts {
            for minimal in [false, true] {
                let vars = sample_vars(&catalog, *c, minimal);
                let src: &dyn VarSource = &vars;
                let Ok(r) = bili23_naming::render(template, src, &ctx) else {
                    continue;
                };
                if minimal
                    && samples
                        .last()
                        .is_some_and(|full| full.context == *c && full.segments == r.segments)
                {
                    continue;
                }
                samples.push(SamplePreview {
                    context: *c,
                    minimal,
                    segments: r.segments,
                    vars: r.vars,
                    dropped: r.dropped,
                    diagnostics: r.diagnostics,
                });
            }
        }
        NamingPreview {
            text: text::format(template),
            valid: !has_errors(&diagnostics) && has_file_name(template),
            diagnostics,
            samples,
        }
    }

    fn preview_limits(&self) -> LimitOptions {
        let cfg = self.config();
        LimitOptions {
            compat_260: cfg.naming.compat_260,
            root: self
                .default_output_dir()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            reserved_suffix: crate::pipeline::reserved_suffix(&cfg.naming.qualifiers),
        }
    }

    /// `naming.preview`（真实条目）：按绑定（或临时改用的 `rule_id`）算出各节点的保存路径。节点要先展开。
    ///
    /// # Errors
    ///
    /// 会话、节点无效（`ARG_INVALID`）；规则不存在或无效（`ARG_INVALID_NAMING_RULE`）；规则文件读不了。
    pub async fn naming_preview_nodes(
        &self,
        session: SessionId,
        node_ids: &[NodeId],
        rule_id: Option<&str>,
    ) -> Result<Vec<NodeNaming>, CoreError> {
        let picker = self.rule_picker(rule_id)?;
        let catalog = Catalog::builtin();
        let cfg = self.config();
        let mut ctx =
            RenderContext::new(&catalog, crate::pipeline::time_zone(&cfg.naming.timezone));
        ctx.limits = Some(self.preview_limits());
        ctx.stream_selected = false;
        let now_s = jiff::Timestamp::now().as_second();
        node_ids
            .iter()
            .zip(1u64..)
            .map(|(node, index)| {
                let mut input = self.naming_input(session, *node)?;
                crate::naming_ops::add_create_vars(&mut input.vars, now_s, index);
                let rule = picker.pick(input.context)?;
                ctx.options = rule.options;
                let r = bili23_naming::render(&rule.template, &input.vars, &ctx).map_err(|e| {
                    CoreError::new(ErrorCode::ArgInvalidNamingRule, e.to_string())
                        .with("rule_id", rule.id.clone())
                })?;
                Ok(NodeNaming {
                    node_id: *node,
                    context: input.context,
                    reason: input.reason,
                    rule_id: rule.id,
                    rule_name: rule.name,
                    segments: r.segments,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_order() {
        let custom = NamingRule {
            id: "rule_a".into(),
            ..default_rule(NamingContext::Part)
        };
        let picker = |chosen: Option<&str>| RulePicker {
            chosen: chosen.map(str::to_owned),
            bindings: BTreeMap::from([
                ("part".to_owned(), "rule_a".to_owned()),
                ("space".to_owned(), "gone".to_owned()),
            ]),
            custom: vec![custom.clone()],
        };
        let id = |chosen, ctx| picker(chosen).pick(ctx).map(|r| r.id);
        // 临时改用 > 绑定 > 内置
        assert_eq!(id(None, NamingContext::Part).unwrap(), "rule_a");
        assert_eq!(id(None, NamingContext::Normal).unwrap(), "builtin.normal");
        assert_eq!(
            id(Some("builtin.single_video"), NamingContext::Part).unwrap(),
            "builtin.single_video"
        );
        // 绑定的规则不见了：报错，不悄悄换成别的名字
        assert_eq!(
            id(None, NamingContext::Space).unwrap_err().code,
            ErrorCode::ArgInvalidNamingRule
        );
    }
}

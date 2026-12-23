//! 命名模板的 AST（草案 02 §2）。AST 是主模型：可视化编辑器直接编辑它，文本语法只是它的一种视图（`text` 模块）。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 规则 AST 的 schema 版本（草案 02 §1 第 10 条：AST 与变量目录都带版本号，按条迁移）。
pub const RULE_SCHEMA_VERSION: u32 = 1;

/// 嵌套深度上限（沿用 2.x，草案 02 §2.1）。
pub const MAX_DEPTH: usize = 8;

/// 一条命名规则。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NamingRule {
    /// 规则 ID（规则库内唯一）
    pub id: String,
    /// 显示名
    pub name: String,
    /// AST 的 schema 版本
    pub schema_version: u32,
    /// 编写时依据的变量目录版本
    pub catalog_version: u32,
    /// 模板
    pub template: Template,
    /// 规则选项
    #[serde(default)]
    pub options: RuleOptions,
}

/// 规则选项（草案 02 §4.2"编号策略"）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RuleOptions {
    /// 变量 `number` 指向哪一个序号变量
    #[serde(default)]
    pub number: NumberAlias,
}

/// `number` 别名的指向。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NumberAlias {
    /// 来源内的全局序号
    #[default]
    Order,
    /// 所在分组内的序号
    IndexInGroup,
    /// 正片集号
    EpisodeNumber,
    /// 本次建任务批次中的序号
    BatchIndex,
}

impl NumberAlias {
    /// 实际取值的变量名。
    pub const fn target(self) -> &'static str {
        match self {
            Self::Order => "order",
            Self::IndexInGroup => "index_in_group",
            Self::EpisodeNumber => "episode_number",
            Self::BatchIndex => "batch_index",
        }
    }
}

/// 模板：若干目录层，最后一层是文件基名（不含扩展名）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Template {
    /// 目录层
    pub segments: Vec<PathSegment>,
}

/// 一个目录层。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PathSegment {
    /// 可选目录层：层内（不含嵌套段）引用的变量为空时，整层不创建
    #[serde(default)]
    pub optional: bool,
    /// 片段
    pub fragments: Vec<Fragment>,
}

/// 片段。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Fragment {
    /// 字面量（不得包含路径分隔符 `/`，路径只能由 [`PathSegment`] 表达）
    Literal {
        /// 文本
        text: String,
    },
    /// 变量
    Var(VarRef),
    /// 可选段：段内任一变量为空时整段丢弃
    Optional {
        /// 段内片段
        fragments: Vec<Fragment>,
    },
    /// 依次尝试各分支，取第一个能完整渲染的
    FirstOf {
        /// 分支（至少两个）
        alternatives: Vec<Vec<Fragment>>,
    },
}

impl Fragment {
    /// 字面量片段。
    pub fn literal(text: impl Into<String>) -> Self {
        Self::Literal { text: text.into() }
    }

    /// 不带格式化器的变量片段。
    pub fn var(name: impl Into<String>) -> Self {
        Self::Var(VarRef {
            name: name.into(),
            formatters: Vec::new(),
        })
    }
}

/// 变量引用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VarRef {
    /// 变量名
    pub name: String,
    /// 格式化器链，按书写顺序执行
    #[serde(default)]
    pub formatters: Vec<Formatter>,
}

/// 时区设置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", content = "seconds", rename_all = "snake_case")]
pub enum TzSpec {
    /// 渲染上下文给出的本地时区（W3：默认系统本地时区）
    Local,
    /// 固定偏移（秒）；`UTC` 即偏移 0
    Fixed(i32),
}

/// 格式化器（草案 02 §3）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Formatter {
    /// 时间 → 文本，受限 token：`YYYY` `YY` `MM` `M` `DD` `D` `HH` `mm` `ss`
    Date {
        /// 模式串
        pattern: String,
    },
    /// 时间换算到指定时区（须写在 `date` 之前）
    Tz {
        /// 时区
        tz: TzSpec,
    },
    /// 整数 → 文本，左侧补齐到指定宽度
    Pad {
        /// 宽度
        width: u32,
        /// 填充字符
        fill: char,
    },
    /// 整数加上偏移
    Offset {
        /// 偏移量
        delta: i64,
    },
    /// 文本按字符截断
    Truncate {
        /// 最多保留的字符数（不含省略符）
        max: u32,
        /// 截断时追加的省略符
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ellipsis: Option<String>,
    },
    /// 文本替换
    Replace {
        /// 原文
        from: String,
        /// 替换为
        to: String,
    },
    /// 拉丁字母转大写
    Upper,
    /// 拉丁字母转小写
    Lower,
    /// 变量为空时输出这段文本（该变量因此不再触发外层可选段的丢弃）
    Default {
        /// 默认文本
        text: String,
    },
}

impl Formatter {
    /// 文本语法中的名字。
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Date { .. } => "date",
            Self::Tz { .. } => "tz",
            Self::Pad { .. } => "pad",
            Self::Offset { .. } => "offset",
            Self::Truncate { .. } => "truncate",
            Self::Replace { .. } => "replace",
            Self::Upper => "upper",
            Self::Lower => "lower",
            Self::Default { .. } => "default",
        }
    }
}

/// 片段在 AST 中的位置：`[目录层下标, 片段下标, 嵌套下标…]`。FirstOf 的分支先记分支下标，再记分支内的片段下标。
pub type AstPath = Vec<usize>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_shape() {
        let t = Template {
            segments: vec![PathSegment {
                optional: true,
                fragments: vec![
                    Fragment::literal("P"),
                    Fragment::Var(VarRef {
                        name: "p".into(),
                        formatters: vec![Formatter::Pad {
                            width: 2,
                            fill: '0',
                        }],
                    }),
                    Fragment::Optional {
                        fragments: vec![Fragment::var("x")],
                    },
                    Fragment::FirstOf {
                        alternatives: vec![vec![Fragment::var("a")], vec![Fragment::var("b")]],
                    },
                ],
            }],
        };
        let v = serde_json::to_value(&t).unwrap();
        assert_eq!(v["segments"][0]["fragments"][1]["type"], "var");
        assert_eq!(
            v["segments"][0]["fragments"][1]["formatters"][0]["type"],
            "pad"
        );
        assert_eq!(serde_json::from_value::<Template>(v).unwrap(), t);
        let tz = serde_json::to_value(TzSpec::Fixed(28_800)).unwrap();
        assert_eq!(tz["seconds"], 28_800);
    }

    #[test]
    fn number_alias_targets() {
        assert_eq!(NumberAlias::default().target(), "order");
        assert_eq!(NumberAlias::IndexInGroup.target(), "index_in_group");
        assert_eq!(NumberAlias::EpisodeNumber.target(), "episode_number");
        assert_eq!(NumberAlias::BatchIndex.target(), "batch_index");
        let names: Vec<&str> = [
            Formatter::Date {
                pattern: String::new(),
            },
            Formatter::Tz { tz: TzSpec::Local },
            Formatter::Pad {
                width: 1,
                fill: '0',
            },
            Formatter::Offset { delta: 1 },
            Formatter::Truncate {
                max: 1,
                ellipsis: None,
            },
            Formatter::Replace {
                from: String::new(),
                to: String::new(),
            },
            Formatter::Upper,
            Formatter::Lower,
            Formatter::Default {
                text: String::new(),
            },
        ]
        .iter()
        .map(Formatter::name)
        .collect();
        assert_eq!(
            names,
            [
                "date", "tz", "pad", "offset", "truncate", "replace", "upper", "lower", "default"
            ]
        );
    }
}

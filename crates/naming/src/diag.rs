//! 诊断信息（草案 02 §8.2）。只携带稳定代码与结构化位置，文案由前端按代码查找（ADR-006 规则 2）。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ast::AstPath;
use crate::formatter::FormatErrorKind;

/// 严重程度。
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// 提示
    Info,
    /// 警告
    Warning,
    /// 错误（规则不能保存 / 不能渲染）
    Error,
}

/// 诊断代码。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum DiagCode {
    /// 未知变量（即使它位于会被丢弃的段里也报错）
    UnknownVariable {
        /// 变量名
        name: String,
    },
    /// 格式化器链有误
    Formatter {
        /// 种类
        kind: FormatErrorKind,
        /// 第几个格式化器（`None` 表示链的末尾）
        index: Option<usize>,
    },
    /// 字面量中含有路径分隔符（路径只能由目录层表达）
    LiteralSeparator,
    /// FirstOf 的分支少于两个或有空分支
    FirstOfArity,
    /// 嵌套超过上限
    TooDeep,
    /// 可选段中只有字面量，永远不会被丢弃
    OptionalWithoutVariable,
    /// 变量在当前命名上下文中不可用
    UnavailableVariable {
        /// 变量名
        name: String,
    },
    /// 非可选位置上的变量为空，渲染为空文本
    EmptyVariable {
        /// 变量名
        name: String,
    },
    /// 渲染结果为空，已回退为 `_`
    EmptyResult,
    /// 字段或字面量中的非法字符已被替换
    Sanitized {
        /// 被替换的字符数
        count: usize,
    },
    /// Windows 保留名已改写
    ReservedName,
    /// 段已截断
    Truncated {
        /// 截断前的字符数
        from_chars: usize,
        /// 保留的字符数（不含省略符）
        kept_chars: usize,
    },
    /// 下载根目录本身过长，无法满足"兼容 260 路径"
    RootTooLong {
        /// 完整路径长度（UTF-16 单元）
        total_utf16: usize,
    },
    /// 选定码流后才有值的变量，此时显示为占位符
    PendingStreamVariable {
        /// 变量名
        name: String,
    },
    /// 批量预览中与其他样本重名
    Duplicate {
        /// 与之重名的样本下标
        with: usize,
    },
}

/// 一条诊断。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Diagnostic {
    /// 严重程度
    pub severity: Severity,
    /// 代码与参数
    #[serde(flatten)]
    pub code: DiagCode,
    /// AST 中的位置
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<AstPath>,
    /// 渲染结果中的段下标
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segment: Option<usize>,
}

impl Diagnostic {
    /// 新建一条诊断。
    pub const fn new(severity: Severity, code: DiagCode) -> Self {
        Self {
            severity,
            code,
            path: None,
            segment: None,
        }
    }

    /// 附上 AST 位置。
    #[must_use]
    pub fn at(mut self, path: AstPath) -> Self {
        self.path = Some(path);
        self
    }

    /// 附上段下标。
    #[must_use]
    pub const fn in_segment(mut self, segment: usize) -> Self {
        self.segment = Some(segment);
        self
    }

    /// 是否是错误。
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_flattened() {
        let d = Diagnostic::new(
            Severity::Error,
            DiagCode::UnknownVariable { name: "x".into() },
        )
        .at(vec![0, 1]);
        let v = serde_json::to_value(&d).unwrap();
        assert_eq!(v["code"], "unknown_variable");
        assert_eq!(v["name"], "x");
        assert_eq!(v["severity"], "error");
        assert!(v.get("segment").is_none());
        assert_eq!(serde_json::from_value::<Diagnostic>(v).unwrap(), d);
        assert!(d.is_error());
        assert!(
            !Diagnostic::new(Severity::Info, DiagCode::EmptyResult)
                .in_segment(1)
                .is_error()
        );
    }
}

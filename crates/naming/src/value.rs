//! 变量的值与取值来源（草案 02 §2.2）。
//!
//! 变量值统一是 `Option<Value>`："取不到"就是 `None`，由数据源负责给出，不再用 0 或空串冒充空值。

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 变量的类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VarType {
    /// 文本
    Text,
    /// 整数
    Int,
    /// 时间点（UTC），渲染时必须带 `date` 格式化器
    Time,
}

/// 变量的值。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Value {
    /// 文本
    Text(String),
    /// 整数
    Int(i64),
    /// 时间点
    Time(#[schemars(with = "String")] jiff::Timestamp),
}

impl Value {
    /// 值的类型。
    pub const fn var_type(&self) -> VarType {
        match self {
            Self::Text(_) => VarType::Text,
            Self::Int(_) => VarType::Int,
            Self::Time(_) => VarType::Time,
        }
    }

    /// 文本值；按草案 02 §2.2，去掉首尾空白后为空或只剩 `.` 的文本视为 `None`。
    pub fn text(s: impl Into<String>) -> Option<Self> {
        let s = s.into();
        let t = s.trim();
        if t.is_empty() || t.chars().all(|c| c == '.') {
            None
        } else {
            Some(Self::Text(s))
        }
    }
}

/// 变量的取值来源。命名引擎不做 IO，预览和渲染所需的数据都由调用方经这个 trait 传入（D2）。
pub trait VarSource {
    /// 取变量的值；取不到时返回 `None`。
    fn get(&self, name: &str) -> Option<Value>;
}

impl VarSource for BTreeMap<String, Value> {
    fn get(&self, name: &str) -> Option<Value> {
        BTreeMap::get(self, name).cloned()
    }
}

impl<F> VarSource for F
where
    F: Fn(&str) -> Option<Value>,
{
    fn get(&self, name: &str) -> Option<Value> {
        self(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_text_is_none() {
        assert_eq!(Value::text(""), None);
        assert_eq!(Value::text("   "), None);
        assert_eq!(Value::text(" . "), None);
        assert_eq!(Value::text("..."), None);
        assert_eq!(Value::text("0"), Some(Value::Text("0".into())));
        assert_eq!(Value::text(" a "), Some(Value::Text(" a ".into())));
    }

    #[test]
    fn sources() {
        let mut m = BTreeMap::new();
        m.insert("a".to_owned(), Value::Int(1));
        assert_eq!(VarSource::get(&m, "a"), Some(Value::Int(1)));
        assert_eq!(VarSource::get(&m, "b"), None);
        let f = |n: &str| (n == "x").then(|| Value::Text("y".into()));
        assert_eq!(f.get("x").unwrap().var_type(), VarType::Text);
        assert_eq!(f.get("z"), None);
        assert_eq!(Value::Int(1).var_type(), VarType::Int);
        let t = Value::Time(jiff::Timestamp::UNIX_EPOCH);
        assert_eq!(t.var_type(), VarType::Time);
        assert_eq!(serde_json::to_value(&t).unwrap()["type"], "time");
    }
}

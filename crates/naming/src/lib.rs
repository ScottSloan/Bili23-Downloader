//! 命名模板：AST、格式化器、变量目录、清洗、预览与校验（草案 02）。
//!
//! 依赖规则 D2：只依赖 `bili23-domain` 和纯数据类 crate，不做 IO。预览所需的数据、本地时区都由调用方传入。

pub mod ast;
pub mod catalog;
pub mod defaults;
pub mod diag;
pub mod dispatch;
pub mod formatter;
pub mod group;
pub mod import_v2;
pub mod limits;
pub mod render;
pub mod sanitize;
pub mod text;
pub mod validate;
pub mod value;

pub use ast::{
    Formatter, Fragment, NamingRule, NumberAlias, PathSegment, RuleOptions, Template, TzSpec,
    VarRef,
};
pub use catalog::{CATALOG_VERSION, Catalog, VarDef};
pub use diag::{DiagCode, Diagnostic, Severity};
pub use dispatch::{DispatchReason, ItemTraits, dispatch};
pub use group::{Artifact, Qualifiers};
pub use import_v2::{ImportIssue, ImportResult, import_v2};
pub use limits::LimitOptions;
pub use render::{RenderContext, RenderError, Rendered, preview, render};
pub use value::{Value, VarSource, VarType};

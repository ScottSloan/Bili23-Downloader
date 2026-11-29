//! 存储（ADR-003 §3、§4；ADR-002 §5）。P1：配置 schema v1 与迁移框架；SQLite（任务库、媒体库、缓存）在 P3。

pub mod config;
pub mod io;
pub mod state;

pub use config::{Config, SCHEMA_VERSION};
pub use io::{ConfigStore, Loaded, Migration};

/// 配置的 JSON Schema（供 `config.schema` 查询、GUI 设置页生成与校验使用，ADR-006 §2）。
///
/// # Panics
///
/// 不会 panic：schema 总能序列化。
pub fn config_schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(Config)).expect("schema 总能序列化")
}

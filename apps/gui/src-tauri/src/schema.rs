//! 前端类型的来源（ADR-008：禁止手写 DTO 类型）：把命令用到的全部 DTO 导出成一份 JSON Schema，
//! `apps/gui/web/src/core/schemas.json`，前端再用 `pnpm gen:types` 生成 `types.gen.ts`。
//!
//! 测试 [`schemas_are_up_to_date`] 比对入库的文件：DTO 改了而没有重新生成时失败。重新生成：
//!
//! ```text
//! BILI23_UPDATE_SCHEMAS=1 cargo test -p bili23-gui schema
//! pnpm --dir apps/gui/web gen:types
//! ```

use std::path::PathBuf;

use schemars::generate::SchemaSettings;
use serde_json::{Map, Value, json};

/// 入库的 schema 文件。
fn schema_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../web/src/core/schemas.json")
}

/// 生成全部定义。根对象的属性逐一引用各类型，`json-schema-to-typescript` 据此为每个类型输出一个具名类型。
#[allow(clippy::too_many_lines)] // 一份类型清单
fn generate() -> Value {
    use bili23_app::{naming as n, naming_rules as nr};
    use bili23_domain as d;

    use crate::commands::{login, mcp, parse, system};
    use crate::desktop;

    let mut generator = SchemaSettings::draft07().into_generator();
    let mut roots = Map::new();
    macro_rules! add {
        ($($t:ty),+ $(,)?) => {
            $(
                let schema = generator.subschema_for::<$t>();
                let name = stringify!($t).rsplit("::").next().unwrap_or_default().to_owned();
                roots.insert(name, serde_json::to_value(schema).unwrap_or(Value::Null));
            )+
        };
    }
    add!(
        // 错误与事件
        d::CoreError,
        d::ErrorCode,
        d::EventKind,
        d::Scope,
        // 系统与配置
        d::VersionInfo,
        d::PathsView,
        d::UpdateInfo,
        d::DoctorReport,
        d::DiagnosticsBundle,
        d::ConfigChange,
        d::ConfigImport,
        d::Notice,
        d::LegacyInstall,
        // 登录
        d::AuthStatus,
        d::QrStart,
        d::Captcha,
        d::GeetestResult,
        d::SmsSent,
        d::SizeClass,
        d::FolderEntry,
        d::FolderKind,
        d::FollowPage,
        d::FollowKind,
        // 解析与选择
        d::ExpandPolicy,
        d::Projection,
        d::SessionSummary,
        d::SessionSnapshot,
        d::SourceSummary,
        d::NodeView,
        d::SelectionResult,
        // 取流与任务
        d::StreamOptions,
        d::SubtitleOption,
        d::StreamPreference,
        d::CreateOptions,
        d::CreateReport,
        d::TaskListQuery,
        d::TaskPage,
        d::TaskSummary,
        d::TaskState,
        d::TaskTransition,
        d::TaskProgress,
        d::TaskRejection,
        d::ConflictDecision,
        d::DedupCase,
        d::DedupAction,
        d::DedupChoice,
        // 媒体库
        d::LookupEntry,
        d::ItemDetail,
        d::LibraryListQuery,
        d::LibraryPage,
        d::LibraryWorksQuery,
        d::LibraryWorksPage,
        d::LibraryWorkDetail,
        d::RootView,
        d::CheckScope,
        d::RelocateReport,
        d::FindMovedReport,
        d::RemoveFiles,
        d::RemovePreview,
        d::RemoveReport,
        d::RevealTarget,
        d::RevealOutcome,
        d::AdoptReport,
        d::WorkSelection,
        d::RefreshReport,
        d::MediaInfoEntry,
        // 命名
        d::NamingContext,
        n::Template,
        n::Fragment,
        n::Formatter,
        n::RuleOptions,
        n::Diagnostic,
        n::ImportResult,
        n::ImportIssue,
        nr::VariableView,
        nr::RuleView,
        nr::RuleBook,
        nr::RuleDraft,
        nr::NamingPreview,
        nr::NodeNaming,
        // 宿主自己的结构
        system::AppStatus,
        desktop::DesktopPrefs,
        desktop::DesktopStatus,
        login::CaptchaStart,
        mcp::McpStatus,
        parse::AddSourcesResult,
        parse::NodeDetail,
        parse::NodeRange,
    );
    let definitions = generator.take_definitions(true);
    json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "title": "CoreTypes",
        "description": "由 apps/gui/src-tauri/src/schema.rs 生成，请勿手改",
        "type": "object",
        "properties": roots,
        "additionalProperties": false,
        "definitions": definitions,
    })
}

/// 键按字典序重排，输出稳定（`serde_json` 可能经 feature 统一开了 `preserve_order`）。
fn sorted(v: Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut entries: Vec<(String, Value)> = m.into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Object(entries.into_iter().map(|(k, v)| (k, sorted(v))).collect())
        }
        Value::Array(a) => Value::Array(a.into_iter().map(sorted).collect()),
        other => other,
    }
}

#[test]
fn schemas_are_up_to_date() {
    let text = serde_json::to_string_pretty(&sorted(generate())).unwrap() + "\n";
    let file = schema_file();
    if std::env::var_os("BILI23_UPDATE_SCHEMAS").is_some() {
        std::fs::write(&file, &text).unwrap();
        return;
    }
    let committed = std::fs::read_to_string(&file)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        committed == text,
        "{} 与 DTO 不一致：用 BILI23_UPDATE_SCHEMAS=1 重跑本测试，再运行 pnpm gen:types",
        file.display()
    );
}

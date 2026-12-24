//! 配置与系统用例的契约类型（ADR-006 §2 `config.*`、`system.*`；P4 清单第 3 项，P4-08）。

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::content::code_enum;
use crate::error::CoreError;

/// 四个根目录（`App::paths`，ADR-002）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PathsView {
    /// 配置目录
    pub config: String,
    /// 数据目录（任务库、媒体库、引擎持有者锁）
    pub data: String,
    /// 缓存目录
    pub cache: String,
    /// 日志目录
    pub logs: String,
    /// 来源：`system`（系统目录）、`portable`（Windows 便携模式）、`override`（`--data-dir` 或 `BILI23_DATA_DIR`）
    pub mode: String,
}

/// 修改配置的结果（`config.set` / `config.reset`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ConfigChange {
    /// 点分键；整份配置重置时为空串
    pub key: String,
    /// 修改后的值（整份重置时为整份配置）
    pub value: Value,
    /// 要重启程序才生效（例如代理、User-Agent：HTTP 客户端在启动时建立）
    pub restart_required: bool,
}

/// 导入配置的结果（`config.import`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ConfigImport {
    /// 要重启程序才全部生效
    pub restart_required: bool,
    /// 导入的配置来自更早的版本，已按迁移链升级；值是原来的版本号
    pub migrated_from: Option<u32>,
    /// 本程序不认识、没有导入的键（点分键）
    pub unknown_keys: Vec<String>,
    /// 绑定的命名规则在本机不存在、改回内置规则的命名上下文
    pub dropped_bindings: Vec<String>,
    /// 导入之前的配置的备份文件
    pub backup: Option<String>,
}

/// 诊断包（`system.doctor_bundle`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DiagnosticsBundle {
    /// 生成的 zip 文件
    pub path: String,
    /// 包里的文件
    pub files: Vec<String>,
    /// zip 的大小（字节）
    pub size: u64,
}

/// 版本信息（`system.version`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct VersionInfo {
    /// 程序版本（语义化版本号）
    pub version: String,
    /// 操作系统（`windows` / `macos` / `linux`）
    pub os: String,
    /// CPU 架构（`x86_64` / `aarch64`）
    pub arch: String,
}

/// 检查更新的结果（`system.check_update`，ADR-005 §4）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[allow(clippy::struct_excessive_bools)] // 对外 DTO：各字段是服务端响应中独立的布尔值
pub struct UpdateInfo {
    /// 有比当前更新的版本
    pub should_update: bool,
    /// 服务端要求必须更新
    pub required: bool,
    /// 当前版本
    pub current_version: String,
    /// 最新版本号
    pub version: String,
    /// 标题
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// 更新说明（Markdown 原文，按请求的语言）
    pub notes: String,
    /// 下载页地址（由用户自己下载安装，不做自动更新）
    pub url: String,
    /// 最新版本是预发布版本
    pub prerelease: bool,
    /// 自动检查时命中了用户选择跳过的版本（`update.skipped_version`）：前端不提示
    pub skipped: bool,
}

code_enum! {
    /// 诊断项的结论。
    CheckStatus {
        /// 正常
        Ok => "ok",
        /// 能用，但有需要注意的地方
        Warn => "warn",
        /// 有问题
        Fail => "fail",
        /// 没有检查（例如 `--offline` 时的联网项）
        Skipped => "skipped",
    }
}

/// 一个诊断项（`system.doctor`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DoctorCheck {
    /// 诊断项的稳定代码：`ffmpeg`、`ffmpeg_components`、`ffprobe`、`dir_config`、`dir_data`、`dir_cache`、`dir_logs`、
    /// `secret_store`、`engine_lock`、`proxy`、`network`、`update`
    pub id: String,
    /// 结论
    pub status: CheckStatus,
    /// 结构化的细节（路径、版本、来源……），前端据此拼文案
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub detail: Map<String, Value>,
    /// 出错时的错误
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<CoreError>,
}

/// 诊断报告（`system.doctor`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DoctorReport {
    /// 版本
    pub version: VersionInfo,
    /// 各诊断项，顺序固定
    pub checks: Vec<DoctorCheck>,
}

impl DoctorReport {
    /// 是否没有 `fail` 的项。
    pub fn healthy(&self) -> bool {
        self.checks.iter().all(|c| c.status != CheckStatus::Fail)
    }
}

/// 检测到的 1.x / 2.x 安装（`system.legacy_install`，ADR-002 第 4 节）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LegacyInstall {
    /// 版本号；读不到时为空
    pub version: Option<String>,
    /// 安装位置
    pub path: Option<String>,
    /// 可以由 `system.legacy_trash` 移到废纸篓（macOS）
    pub can_trash: bool,
    /// 卸载命令，由用户自己在终端中运行（Linux）
    pub uninstall_command: Option<String>,
}

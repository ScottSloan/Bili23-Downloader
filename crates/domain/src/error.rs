//! 错误码与 `CoreError`（ADR-006 §6）。
//!
//! 规则：
//! 1. 错误码一经发布就**永不改义、永不复用**。废弃的码保留在枚举中（届时加 `#[deprecated]`）。
//!    `tests/snapshots/` 中的快照守护这一点：任何改动都必须在 PR 中显式更新快照。
//! 2. core 不生成面向用户的文案，前端按 `code + context` 查翻译。
//! 3. `context` 不得包含 Cookie、令牌、带签名的 URL 等敏感信息（Plan 10.3）。

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::content::code_enum;

code_enum! {
    /// 错误类别：用于 CLI 退出码映射与界面分组。
    ErrorCategory {
        /// 用法 / 参数
        Arg => "ARG",
        /// 网络
        Net => "NET",
        /// 鉴权
        Auth => "AUTH",
        /// 风控
        Risk => "RISK",
        /// 资源
        Res => "RES",
        /// 解析
        Parse => "PARSE",
        /// 下载
        Dl => "DL",
        /// 媒体处理
        Media => "MEDIA",
        /// 媒体库
        Lib => "LIB",
        /// 配置
        Cfg => "CFG",
        /// 存储 / 文件系统
        Io => "IO",
        /// 合规（ADR-000）
        Policy => "POLICY",
        /// 内部错误
        Internal => "INTERNAL",
    }
}

code_enum! {
    /// 稳定的错误码。字符串形式是对外契约（CLI `--json`、Tauri、RPC）。
    ErrorCode {
        /// 无法识别的链接
        ArgInvalidUrl => "ARG_INVALID_URL",
        /// 选择表达式无效
        ArgBadSelection => "ARG_BAD_SELECTION",
        /// 命名规则无效（保存时的严格校验失败，诊断在 context 中）
        ArgInvalidNamingRule => "ARG_INVALID_NAMING_RULE",
        /// 其他参数错误
        ArgInvalid => "ARG_INVALID",

        /// 超时
        NetTimeout => "NET_TIMEOUT",
        /// 连接失败
        NetConnect => "NET_CONNECT",
        /// 代理隧道建立失败
        NetProxyTunnel => "NET_PROXY_TUNNEL",
        /// TLS 失败
        NetTls => "NET_TLS",
        /// 意外的 HTTP 状态码
        NetHttpStatus => "NET_HTTP_STATUS",
        /// 连不上代理本身（拒绝连接、超时）。P2 新增
        NetProxyConnect => "NET_PROXY_CONNECT",
        /// 代理要求认证或认证失败（407）。P2 新增
        NetProxyAuth => "NET_PROXY_AUTH",
        /// 域名解析失败。P2 新增
        NetDns => "NET_DNS",
        /// 跳转目标不在允许的域名内（R5 §6.2 第 5 项）。P2 新增
        NetRedirectBlocked => "NET_REDIRECT_BLOCKED",
        /// 取不到 wbi 签名密钥（R2 §3.4）。P2 新增
        NetSigningKeysUnavailable => "NET_SIGNING_KEYS_UNAVAILABLE",
        /// 接口返回了未归类的业务错误码（`context.api_code`、`context.api_message`）。P2 新增
        NetApiCode => "NET_API_CODE",

        /// 需要登录
        AuthRequired => "AUTH_REQUIRED",
        /// 登录已过期
        AuthExpired => "AUTH_EXPIRED",
        /// 当前账号无权访问
        AuthPermission => "AUTH_PERMISSION",

        /// 请求被拦截（HTTP 412 / 业务码 -412），不重试（ADR-003 §2）
        Risk412 => "RISK_412",
        /// 风控校验失败（-352）
        Risk352 => "RISK_352",
        /// 请求过于频繁（-509）
        Risk509 => "RISK_509",
        /// 需要人机验证
        RiskCaptchaRequired => "RISK_CAPTCHA_REQUIRED",

        /// 资源不存在
        ResNotFound => "RES_NOT_FOUND",
        /// 地区限制
        ResRegionLocked => "RES_REGION_LOCKED",
        /// 付费内容
        ResPaidOnly => "RES_PAID_ONLY",
        /// 大会员专享
        ResVipOnly => "RES_VIP_ONLY",
        /// 受 DRM 保护，按 ADR-000 R3 拒绝
        ResDrmProtected => "RES_DRM_PROTECTED",

        /// 不支持的内容
        ParseUnsupported => "PARSE_UNSUPPORTED",
        /// 接口返回的结构与预期不符
        ParseSchemaChanged => "PARSE_SCHEMA_CHANGED",
        /// 短链已失效
        ParseShortLinkInvalid => "PARSE_SHORT_LINK_INVALID",

        /// 全部 CDN 都失败
        DlAllCdnFailed => "DL_ALL_CDN_FAILED",
        /// 完整性校验失败
        DlIntegrity => "DL_INTEGRITY",
        /// 磁盘已满
        DlDiskFull => "DL_DISK_FULL",
        /// 批量中部分任务失败
        DlPartialFailure => "DL_PARTIAL_FAILURE",

        /// 找不到 FFmpeg
        MediaFfmpegMissing => "MEDIA_FFMPEG_MISSING",
        /// FFmpeg 执行失败
        MediaFfmpegFailed => "MEDIA_FFMPEG_FAILED",
        /// FFmpeg 被看门狗终止
        MediaWatchdog => "MEDIA_WATCHDOG",
        /// FFmpeg 缺少组件需求清单中的组件（`docs/ffmpeg-components.md`）
        MediaComponentMissing => "MEDIA_COMPONENT_MISSING",
        /// 弹幕数据无法解码
        MediaDanmakuDecode => "MEDIA_DANMAKU_DECODE",
        /// 字幕数据格式不符
        MediaSubtitleFormat => "MEDIA_SUBTITLE_FORMAT",

        /// 媒体库根目录不可达
        LibRootUnreachable => "LIB_ROOT_UNREACHABLE",
        /// 去重命中且未指定处理方式
        LibDuplicate => "LIB_DUPLICATE",
        /// 重定位的抽样验证没有达到阈值（`context.matched`、`context.sampled`）。P3 新增
        LibRelocateMismatch => "LIB_RELOCATE_MISMATCH",
        /// 媒体库中没有这个条目、文件或根目录。P3 新增
        LibNotFound => "LIB_NOT_FOUND",
        /// 文件与登记时不一致，没有删除（`context.path`）：可能被改过，也可能是同名的别的文件。P6 新增
        LibFileChanged => "LIB_FILE_CHANGED",

        /// 配置无效
        CfgInvalid => "CFG_INVALID",
        /// 配置版本高于本程序支持的版本
        CfgVersionTooNew => "CFG_VERSION_TOO_NEW",
        /// 配置迁移失败
        CfgMigrationFailed => "CFG_MIGRATION_FAILED",

        /// 没有权限
        IoPermission => "IO_PERMISSION",
        /// 文件或目录不存在
        IoNotFound => "IO_NOT_FOUND",
        /// 系统凭据库不可用（例如 Linux 上没有 Secret Service）
        IoSecretUnavailable => "IO_SECRET_UNAVAILABLE",
        /// 其他 IO 错误
        IoOther => "IO_OTHER",
        /// 这个位置不支持回收站（多数网络盘、无权限的挂载点）；不会自动改为永久删除。P3 新增
        IoTrashUnsupported => "IO_TRASH_UNSUPPORTED",
        /// 数据库错误（SQLite 打开、读写、迁移失败；`context.db` 为库名）。P3 新增
        IoDatabase => "IO_DATABASE",
        /// 数据库的 schema 版本高于本程序支持的版本，不做任何改动（ADR-002 §5）。P3 新增
        IoDbVersionTooNew => "IO_DB_VERSION_TOO_NEW",
        /// 数据目录的引擎持有者锁被另一个进程持有（`context.pid`、`context.program`、`context.since_ms`；Plan 9.2）。P4 新增
        IoEngineBusy => "IO_ENGINE_BUSY",

        /// 被合规检查点拦截（ADR-000）
        PolicyBlocked => "POLICY_BLOCKED",

        /// 内部错误
        Internal => "INTERNAL",
    }
}

impl ErrorCode {
    /// 所属类别（由码的前缀决定）。
    pub fn category(self) -> ErrorCategory {
        let code = self.as_str();
        let prefix = code.split('_').next().unwrap_or(code);
        ErrorCategory::from_code(prefix).unwrap_or(ErrorCategory::Internal)
    }

    /// 默认是否可重试。只有短暂性的网络错误默认可重试；风控错误的重试策略见 ADR-003 §2，由调用方决定。
    pub const fn default_retryable(self) -> bool {
        matches!(self, Self::NetTimeout | Self::NetConnect | Self::NetDns)
    }

    /// CLI 退出码（Plan 9.3、ADR-006 §6 与文末"W21 的结论" a）：媒体库类别中只有 `LIB_DUPLICATE` 为 9，其余为 1。
    /// 批量下载的 6（部分失败）与 9（查重跳过）由 CLI 按任务的汇总状态得出，130（中断）由 CLI 捕获，都不经错误码。
    pub fn exit_code(self) -> u8 {
        match self {
            Self::DlPartialFailure => 6,
            Self::LibDuplicate => 9,
            _ => match self.category() {
                ErrorCategory::Arg => 2,
                ErrorCategory::Net => 3,
                ErrorCategory::Auth => 4,
                ErrorCategory::Risk => 5,
                ErrorCategory::Media => 7,
                ErrorCategory::Res => 8,
                ErrorCategory::Parse
                | ErrorCategory::Lib
                | ErrorCategory::Dl
                | ErrorCategory::Cfg
                | ErrorCategory::Io
                | ErrorCategory::Policy
                | ErrorCategory::Internal => 1,
            },
        }
    }
}

/// core 对外的错误（ADR-006 §6）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CoreError {
    /// 稳定的错误码
    pub code: ErrorCode,
    /// 类别（由 `code` 决定，序列化时一并输出，方便前端分组）
    pub category: ErrorCategory,
    /// 是否可重试
    pub retryable: bool,
    /// 结构化参数（不含敏感信息）
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub context: Map<String, Value>,
    /// 英文，只用于日志和诊断，不直接展示给用户
    pub dev_message: String,
}

impl CoreError {
    /// 新建错误；`retryable` 取码的默认值。
    pub fn new(code: ErrorCode, dev_message: impl Into<String>) -> Self {
        Self {
            code,
            category: code.category(),
            retryable: code.default_retryable(),
            context: Map::new(),
            dev_message: dev_message.into(),
        }
    }

    /// 追加一个 context 字段。
    #[must_use]
    pub fn with(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.context.insert(key.into(), value.into());
        self
    }

    /// 覆盖是否可重试。
    #[must_use]
    pub fn retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.dev_message)
    }
}

impl std::error::Error for CoreError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_follows_prefix() {
        assert_eq!(ErrorCode::Risk412.category(), ErrorCategory::Risk);
        assert_eq!(ErrorCode::Internal.category(), ErrorCategory::Internal);
        assert_eq!(ErrorCode::IoSecretUnavailable.category(), ErrorCategory::Io);
        for code in ErrorCode::ALL {
            let prefix = code.as_str().split('_').next().unwrap();
            assert_eq!(code.category().as_str(), prefix, "{code}");
        }
    }

    #[test]
    fn exit_codes() {
        assert_eq!(ErrorCode::ArgInvalidUrl.exit_code(), 2);
        assert_eq!(ErrorCode::NetTls.exit_code(), 3);
        assert_eq!(ErrorCode::AuthExpired.exit_code(), 4);
        assert_eq!(ErrorCode::Risk412.exit_code(), 5);
        assert_eq!(ErrorCode::DlPartialFailure.exit_code(), 6);
        assert_eq!(ErrorCode::DlIntegrity.exit_code(), 1);
        assert_eq!(ErrorCode::MediaWatchdog.exit_code(), 7);
        assert_eq!(ErrorCode::ResPaidOnly.exit_code(), 8);
        assert_eq!(ErrorCode::LibDuplicate.exit_code(), 9);
        // W21-a：其余媒体库错误为 1
        assert_eq!(ErrorCode::LibNotFound.exit_code(), 1);
        assert_eq!(ErrorCode::LibRootUnreachable.exit_code(), 1);
        assert_eq!(ErrorCode::PolicyBlocked.exit_code(), 1);
    }

    #[test]
    fn core_error_builder_and_serde() {
        let e = CoreError::new(ErrorCode::NetTimeout, "read timed out").with("http_status", 0);
        assert!(e.retryable);
        assert_eq!(e.category, ErrorCategory::Net);
        assert_eq!(e.to_string(), "NET_TIMEOUT: read timed out");
        let e = e.retryable(false);
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["code"], "NET_TIMEOUT");
        assert_eq!(v["category"], "NET");
        assert_eq!(v["retryable"], false);
        assert_eq!(v["context"]["http_status"], 0);
        assert_eq!(serde_json::from_value::<CoreError>(v).unwrap(), e);
        let plain = serde_json::to_value(CoreError::new(ErrorCode::Internal, "x")).unwrap();
        assert!(plain.get("context").is_none());
        assert!(!ErrorCode::Risk412.default_retryable());
        let boxed: Box<dyn std::error::Error> = Box::new(CoreError::new(ErrorCode::Internal, "x"));
        assert!(boxed.to_string().starts_with("INTERNAL"));
    }
}

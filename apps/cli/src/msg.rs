//! 错误码 → 中文的一句话（ADR-006 §6 规则 2：core 只给错误码与结构化参数，文案由前端生成）。
//!
//! CLI alpha 只输出中文（P4 清单 Q9），英文与 i18n 方案随 P5（W11）。查不到的码显示"错误 CODE"。

use bili23_domain::{CoreError, ErrorCode};
use serde_json::Value;

fn ctx_str<'a>(e: &'a CoreError, key: &str) -> Option<&'a str> {
    e.context.get(key).and_then(Value::as_str)
}

/// 一句话的说明。
pub fn message(e: &CoreError) -> String {
    use ErrorCode as C;
    let s = match e.code {
        C::ArgInvalidUrl => "无法识别的链接",
        C::ArgBadSelection => "选择表达式无效",
        C::ArgInvalidNamingRule => "命名规则无效",
        C::ArgInvalid => "参数无效",
        C::NetTimeout => "网络超时",
        C::NetConnect => "连接失败",
        C::NetProxyTunnel => "代理隧道建立失败",
        C::NetTls => "TLS 握手或证书验证失败",
        C::NetHttpStatus => "服务器返回了意外的 HTTP 状态码",
        C::NetProxyConnect => "连不上代理",
        C::NetProxyAuth => "代理要求认证或认证失败",
        C::NetDns => "域名解析失败",
        C::NetRedirectBlocked => "跳转目标不在允许的域名内",
        C::NetSigningKeysUnavailable => "取不到接口签名密钥",
        C::NetApiCode => "接口返回了错误",
        C::AuthRequired => "需要登录（bili23 login qr）",
        C::AuthExpired => "登录已过期，请重新登录",
        C::AuthPermission => "当前账号无权访问",
        C::Risk412 => "请求被风控拦截（412），请稍后再试",
        C::Risk352 => "风控校验失败（-352）",
        C::Risk509 => "请求过于频繁（-509），请稍后再试",
        C::RiskCaptchaRequired => "需要人机验证",
        C::ResNotFound => "资源不存在或已下架",
        C::ResRegionLocked => "该内容有地区限制",
        C::ResPaidOnly => "付费内容",
        C::ResVipOnly => "大会员专享内容",
        C::ResDrmProtected => "内容受 DRM 保护，不支持下载",
        C::ParseUnsupported => "不支持的内容",
        C::ParseSchemaChanged => "接口返回的结构与预期不符",
        C::ParseShortLinkInvalid => "短链已失效",
        C::DlAllCdnFailed => "全部下载节点都失败",
        C::DlIntegrity => "下载的文件完整性校验失败",
        C::DlDiskFull => "磁盘空间不足",
        C::DlPartialFailure => "部分任务失败",
        C::MediaFfmpegMissing => "找不到 FFmpeg（bili23 doctor 查看详情）",
        C::MediaFfmpegFailed => "FFmpeg 执行失败",
        C::MediaWatchdog => "FFmpeg 长时间没有进展，已终止",
        C::MediaComponentMissing => "FFmpeg 缺少需要的组件",
        C::MediaDanmakuDecode => "弹幕数据无法解码",
        C::MediaSubtitleFormat => "字幕格式不符",
        C::LibRootUnreachable => "媒体库根目录无法访问",
        C::LibDuplicate => "库中已有，已跳过",
        C::LibRelocateMismatch => "新位置的抽样验证没有通过",
        C::LibNotFound => "媒体库中没有这项记录",
        C::CfgInvalid => "配置无效",
        C::CfgVersionTooNew => "配置文件来自更新的版本",
        C::CfgMigrationFailed => "配置迁移失败",
        C::IoPermission => "没有权限",
        C::IoNotFound => "文件或目录不存在",
        C::IoSecretUnavailable => "系统凭据库不可用",
        C::IoOther => "读写文件失败",
        C::IoTrashUnsupported => "这个位置不支持回收站（不会改为永久删除）",
        C::IoDatabase => "数据库错误",
        C::IoDbVersionTooNew => "数据库来自更新的版本",
        C::IoEngineBusy => "数据目录正被另一个进程使用",
        C::PolicyBlocked => "合规限制，不支持该操作",
        C::Internal => "内部错误",
    };
    let mut out = s.to_owned();
    // 少量常用的结构化参数直接拼进去
    match e.code {
        C::IoEngineBusy => {
            if let (Some(p), Some(pid)) = (ctx_str(e, "program"), e.context.get("pid")) {
                out.push_str(&format!("（{p}，PID {pid}）"));
            }
        }
        C::CfgInvalid | C::ArgInvalid => {
            if let Some(k) = ctx_str(e, "key").or_else(|| ctx_str(e, "field")) {
                out.push_str(&format!("：{k}"));
            }
        }
        C::NetHttpStatus => {
            if let Some(s) = e.context.get("http_status") {
                out.push_str(&format!("（{s}）"));
            }
        }
        C::NetApiCode => {
            if let Some(m) = ctx_str(e, "api_message").filter(|m| !m.is_empty()) {
                out.push_str(&format!("：{m}"));
            }
        }
        C::IoPermission | C::IoNotFound | C::IoOther => {
            if let Some(p) = ctx_str(e, "path") {
                out.push_str(&format!("：{p}"));
            }
        }
        _ => {}
    }
    out
}

/// `--verbose` 时追加的诊断信息：英文的开发者说明与结构化参数。
pub fn detail(e: &CoreError) -> String {
    let ctx = if e.context.is_empty() {
        String::new()
    } else {
        format!(" {}", Value::Object(e.context.clone()))
    };
    format!("[{}] {}{ctx}", e.code, e.dev_message)
}

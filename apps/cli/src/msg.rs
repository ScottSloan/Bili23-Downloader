//! 错误码 → 界面语言的一句话（ADR-006 §6 规则 2：core 只给错误码与结构化参数，文案由前端生成）。

use bili23_domain::{CoreError, ErrorCode, Lang};
use serde_json::Value;

use crate::{i18n, t};

fn ctx_str<'a>(e: &'a CoreError, key: &str) -> Option<&'a str> {
    e.context.get(key).and_then(Value::as_str)
}

/// 一句话的说明。
#[allow(clippy::too_many_lines)] // 错误码逐个对应一句话，拆开反而难查
pub fn message(l: Lang, e: &CoreError) -> String {
    use ErrorCode as C;
    let s = match e.code {
        C::ArgInvalidUrl if ctx_str(e, "reason") == Some("bad_bvid") => {
            return t!(
                l,
                "BV 号格式不对（应为 BV1 加 9 位字母或数字，共 12 位）：{0}",
                ctx_str(e, "bvid").unwrap_or_default()
            );
        }
        C::ArgInvalidUrl => "无法识别的链接",
        // CLI 自己构造的"没有选中任何条目"带 `select`；用例层的语法错误带 `expr`
        C::ArgBadSelection if e.context.contains_key("select") => "没有选中任何条目",
        C::ArgBadSelection => "选择表达式无效",
        C::ArgInvalidNamingRule => "命名规则无效",
        C::ArgInvalid => return arg_invalid(l, e),
        C::NetTimeout => "网络超时",
        C::NetConnect => "连接失败",
        C::NetProxyTunnel => "代理隧道建立失败",
        C::NetTls => "TLS 握手或证书验证失败",
        C::NetHttpStatus => "HTTP 状态码异常",
        C::NetProxyConnect => "代理连接失败",
        C::NetProxyAuth => "代理要求认证或认证失败",
        C::NetDns => "域名解析失败",
        C::NetRedirectBlocked => "跳转目标不在允许的域名内",
        C::NetSigningKeysUnavailable => "获取接口签名密钥失败",
        C::NetApiCode => "接口返回错误",
        C::AuthRequired => match (ctx_str(e, "state"), ctx_str(e, "reason")) {
            (Some("expired"), _) => "二维码已过期（重新运行 bili23 login qr）",
            (Some("failed" | "cancelled"), _) => "扫码登录失败",
            (_, Some("non_interactive")) => "扫码登录需要交互终端（bili23 login cookie）",
            _ => "需要登录（bili23 login qr）",
        },
        C::AuthExpired => "登录已过期（bili23 login qr）",
        C::AuthPermission => "当前账号无权访问",
        C::Risk412 => "请求被风控拦截（HTTP 412）",
        C::Risk352 => "风控校验失败（-352）",
        C::Risk509 => "请求过于频繁（-509）",
        C::RiskCaptchaRequired => "需要人机验证",
        C::ResNotFound => "资源不存在或已下架",
        C::ResRegionLocked => "该内容有地区限制",
        C::ResPaidOnly => "付费内容",
        C::ResVipOnly => "大会员专享内容",
        C::ResDrmProtected => "内容受 DRM 保护，不支持下载",
        C::ParseUnsupported => "不支持的内容",
        C::ParseSchemaChanged => "接口返回的结构与预期不符",
        C::ParseShortLinkInvalid => "短链已失效",
        C::DlAllCdnFailed => "所有 CDN 节点均失败",
        C::DlIntegrity => "下载的文件完整性校验失败",
        C::DlDiskFull => "磁盘空间不足",
        C::DlPartialFailure => "部分任务失败",
        C::MediaFfmpegMissing => {
            "找不到 FFmpeg：把 ffmpeg 放在 bili23 同一目录或加入 PATH，或者 bili23 config set postprocess.ffmpeg_source custom 并设置 postprocess.ffmpeg_dir"
        }
        C::MediaFfmpegFailed => "FFmpeg 执行失败",
        C::MediaWatchdog => "FFmpeg 长时间没有进展，已终止",
        C::MediaComponentMissing => "FFmpeg 缺少必需组件",
        C::MediaDanmakuDecode => "弹幕数据无法解码",
        C::MediaSubtitleFormat => "字幕格式不符",
        C::LibRootUnreachable => "媒体库根目录无法访问",
        C::LibDuplicate => "库中已有，已跳过",
        C::LibRelocateMismatch => "新位置的抽样验证没有通过",
        C::LibNotFound => "媒体库中没有这项记录",
        C::LibFileChanged => {
            "文件与登记时不一致，没有删除（确认是同一个文件后，先 bili23 library accept-changed）"
        }
        C::CfgInvalid if e.context.contains_key("key") => "配置值无效",
        C::CfgInvalid if e.context.contains_key("path") => "配置文件无效",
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
    let mut out = i18n::tr(l, s).to_owned();
    // 少量常用的结构化参数直接拼进去
    match e.code {
        C::IoEngineBusy => {
            if let (Some(p), Some(pid)) = (ctx_str(e, "program"), e.context.get("pid")) {
                out = t!(l, "{0}（{1}，PID {2}）", out, p, pid);
            }
        }
        C::ArgInvalidUrl => {
            if let Some(u) = ctx_str(e, "url") {
                out = t!(l, "{0}：{1}", out, u);
            }
        }
        C::ArgBadSelection => {
            if let Some(x) = ctx_str(e, "select").or_else(|| ctx_str(e, "expr")) {
                out = t!(l, "{0}：{1}", out, x);
            }
        }
        C::CfgInvalid => {
            if let Some(k) = ctx_str(e, "key") {
                out = t!(l, "{0}：{1}（取值见 bili23 config schema）", out, k);
            } else if let Some(p) = ctx_str(e, "path") {
                out = t!(l, "{0}：{1}", out, p);
            }
        }
        C::NetHttpStatus => {
            if let Some(s) = e.context.get("http_status") {
                out = t!(l, "{0}（{1}）", out, s);
            }
        }
        C::NetApiCode => {
            if let Some(c) = e.context.get("api_code") {
                out.push_str(&format!(" {c}"));
            }
            if let Some(m) = ctx_str(e, "api_message").filter(|m| !m.is_empty()) {
                out = t!(l, "{0}：{1}", out, m);
            }
        }
        C::LibRootUnreachable | C::LibFileChanged => {
            if let Some(p) = ctx_str(e, "path") {
                out = t!(l, "{0}：{1}", out, p);
            }
        }
        C::IoPermission | C::IoNotFound | C::IoOther | C::DlDiskFull => {
            if ctx_str(e, "field") == Some("output_dir") {
                out = t!(l, "输出目录不可用（{0}）", out);
            }
            if let Some(p) = ctx_str(e, "path") {
                out = t!(l, "{0}：{1}", out, display_path(p));
            }
        }
        C::MediaComponentMissing => {
            if let Some(m) = e.context.get("missing").and_then(Value::as_object) {
                let list: Vec<String> = m
                    .iter()
                    .flat_map(|(kind, names)| {
                        names
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_str)
                            .map(move |n| format!("{kind} {n}"))
                    })
                    .collect();
                if !list.is_empty() {
                    out = t!(l, "{0}：{1}", out, list.join(t!(l, "、")));
                }
            }
            out = t!(
                l,
                "{0}（改用随包 FFmpeg：放在 bili23 同一目录，或 bili23 config set postprocess.ffmpeg_source bundled）",
                out
            );
        }
        _ => {}
    }
    out
}

/// 错误中的路径：任务临时目录（`<输出目录>/.bili23-tmp/tsk_…`）只显示到输出目录，用户不需要知道内部的临时目录。
fn display_path(p: &str) -> &str {
    p.find(".bili23-tmp")
        .map_or(p, |i| p[..i].trim_end_matches(['\\', '/']))
}

/// `ARG_INVALID`：按结构化参数说明是哪个参数、什么值。
fn arg_invalid(l: Lang, e: &CoreError) -> String {
    let reason = ctx_str(e, "reason");
    if reason == Some("not_merge_failure") {
        return t!(l, "不是合并失败的任务").to_owned();
    }
    // 引擎拒绝操作（任务当前状态不允许）；调用方在后面补上状态
    if ctx_str(e, "task_id").is_some() && ctx_str(e, "state").is_some() {
        return t!(l, "当前状态不允许此操作").to_owned();
    }
    if let Some(id) = ctx_str(e, "task_id") {
        return if reason == Some("not_found") {
            t!(l, "任务不存在：{0}", id)
        } else {
            t!(l, "任务 ID 无效：{0}", id)
        };
    }
    if let Some(id) = ctx_str(e, "item_id") {
        return t!(l, "条目 ID 无效：{0}", id);
    }
    if let Some(s) = ctx_str(e, "state") {
        return t!(l, "未知任务状态：{0}", s);
    }
    if let Some(c) = ctx_str(e, "choice") {
        return if reason == Some("unknown") {
            t!(l, "未知回答：{0}（skip / keep_both / replace）", c)
        } else {
            t!(l, "不能作为回答：{0}", c)
        };
    }
    match reason {
        Some("no_url") => return t!(l, "没有链接（标准输入为空）").to_owned(),
        Some("missing_url") => return t!(l, "缺少链接：bili23 download <链接…>").to_owned(),
        Some("permanent_delete") => return t!(l, "永久删除需要 --yes").to_owned(),
        Some("relocate") => return t!(l, "非交互时重新指定位置需要 --yes").to_owned(),
        _ => {}
    }
    if reason == Some("root_not_empty") {
        let files = e
            .context
            .get("files")
            .map_or(0, |v| v.as_u64().unwrap_or(0));
        return t!(
            l,
            "媒体库中还有 {0} 个文件在这个文件夹里，不能移除。先移除这些条目的记录（bili23 library remove）",
            files
        );
    }
    if let Some(k) = ctx_str(e, "key") {
        return t!(l, "未知配置键：{0}", k);
    }
    match (ctx_str(e, "field"), ctx_str(e, "value")) {
        (Some("output_dir"), _) => t!(
            l,
            "没有输出目录（-o 或 bili23 config set download.default_dir）"
        )
        .to_owned(),
        // 命令行参数写成 `--参数 值`；其他（例如 `dedup.same_variant`）原样
        (
            Some(
                f @ ("quality" | "codec" | "audio" | "on_exists" | "danmaku" | "subtitles"
                | "cover" | "jobs"),
            ),
            Some(v),
        ) => {
            t!(l, "参数无效：--{0} {1}", f.replace('_', "-"), v)
        }
        (Some(f), Some(v)) => t!(l, "参数无效：{0} {1}", f, v),
        (Some(f), None) => t!(l, "参数无效：{0}", f),
        _ => match e.context.iter().next() {
            Some((k, v)) => t!(
                l,
                "参数无效：{0}={1}",
                k,
                v.as_str().map_or_else(|| v.to_string(), ToOwned::to_owned)
            ),
            None => t!(l, "参数无效").to_owned(),
        },
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_with_files_cannot_be_removed() {
        let e = CoreError::new(ErrorCode::ArgInvalid, "")
            .with("field", "root_id")
            .with("reason", "root_not_empty")
            .with("files", 3);
        for l in [Lang::ZhCn, Lang::ZhTw, Lang::EnUs] {
            let s = message(l, &e);
            assert!(s.contains('3') && !s.contains("root_id"), "{s}");
        }
    }
}

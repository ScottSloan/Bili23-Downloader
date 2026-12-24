/**
 * 错误码 → 界面文案（ADR-006 §6：core 只给错误码与结构化参数，文案由前端生成）。
 * 对照 CLI 的 apps/cli/src/msg.rs，去掉了命令行的用法提示，改为界面上的说法。
 */
import { CoreFailure, isCoreError } from "./invoke";
import type { CoreError, ErrorCode, Notice } from "./types.gen";
import { tr } from "../i18n";

const BASE: Record<ErrorCode, string> = {
  ARG_INVALID_URL: tr`无法识别的链接`,
  ARG_BAD_SELECTION: tr`选择表达式无效`,
  ARG_INVALID_NAMING_RULE: tr`命名规则无效`,
  ARG_INVALID: tr`参数无效`,
  NET_TIMEOUT: tr`网络超时`,
  NET_CONNECT: tr`连接失败`,
  NET_PROXY_TUNNEL: tr`代理隧道建立失败`,
  NET_TLS: tr`TLS 握手或证书验证失败`,
  NET_HTTP_STATUS: tr`HTTP 状态码异常`,
  NET_PROXY_CONNECT: tr`代理连接失败`,
  NET_PROXY_AUTH: tr`代理要求认证或认证失败`,
  NET_DNS: tr`域名解析失败`,
  NET_REDIRECT_BLOCKED: tr`跳转目标不在允许的域名内`,
  NET_SIGNING_KEYS_UNAVAILABLE: tr`获取接口签名密钥失败`,
  NET_API_CODE: tr`接口返回错误`,
  AUTH_REQUIRED: tr`需要登录`,
  AUTH_EXPIRED: tr`登录已过期，请重新登录`,
  AUTH_PERMISSION: tr`当前账号无权访问`,
  RISK_412: tr`请求被 B 站风控拦截（HTTP 412），请稍后再试或更换网络环境`,
  RISK_352: tr`风控校验失败（-352）`,
  RISK_509: tr`请求过于频繁（-509）`,
  RISK_CAPTCHA_REQUIRED: tr`需要人机验证`,
  RES_NOT_FOUND: tr`资源不存在或已下架`,
  RES_REGION_LOCKED: tr`该内容有地区限制`,
  RES_PAID_ONLY: tr`付费内容`,
  RES_VIP_ONLY: tr`大会员专享内容`,
  RES_DRM_PROTECTED: tr`内容受 DRM 保护，不支持下载`,
  PARSE_UNSUPPORTED: tr`不支持的内容`,
  PARSE_SCHEMA_CHANGED: tr`接口返回的结构与预期不符`,
  PARSE_SHORT_LINK_INVALID: tr`短链已失效`,
  DL_ALL_CDN_FAILED: tr`所有 CDN 节点均失败`,
  DL_INTEGRITY: tr`下载的文件完整性校验失败`,
  DL_DISK_FULL: tr`磁盘空间不足`,
  DL_PARTIAL_FAILURE: tr`部分任务失败`,
  MEDIA_FFMPEG_MISSING: tr`找不到 FFmpeg：请在“设置 › 高级”中指定 FFmpeg 所在目录，或使用随包 FFmpeg`,
  MEDIA_FFMPEG_FAILED: tr`FFmpeg 执行失败`,
  MEDIA_WATCHDOG: tr`FFmpeg 长时间没有进展，已终止`,
  MEDIA_COMPONENT_MISSING: tr`FFmpeg 缺少必需组件`,
  MEDIA_DANMAKU_DECODE: tr`弹幕数据无法解码`,
  MEDIA_SUBTITLE_FORMAT: tr`字幕格式不符`,
  LIB_ROOT_UNREACHABLE: tr`媒体库文件夹无法访问`,
  LIB_DUPLICATE: tr`库中已有，已跳过`,
  LIB_RELOCATE_MISMATCH: tr`新位置的抽样验证没有通过`,
  LIB_NOT_FOUND: tr`媒体库中没有这项记录`,
  LIB_FILE_CHANGED: tr`文件和登记时不一样了，没有删除。确认是同一个文件后，在作品详情里选择“接受改动”，再移除`,
  CFG_INVALID: tr`配置无效`,
  CFG_VERSION_TOO_NEW: tr`配置文件来自更新的版本`,
  CFG_MIGRATION_FAILED: tr`配置迁移失败`,
  IO_PERMISSION: tr`没有权限`,
  IO_NOT_FOUND: tr`文件或目录不存在`,
  IO_SECRET_UNAVAILABLE: tr`系统凭据库不可用`,
  IO_OTHER: tr`读写文件失败`,
  IO_TRASH_UNSUPPORTED: tr`这个位置不支持回收站（不会改为永久删除）`,
  IO_DATABASE: tr`数据库错误`,
  IO_DB_VERSION_TOO_NEW: tr`数据库来自更新的版本`,
  IO_ENGINE_BUSY: tr`数据目录正被另一个进程使用（例如命令行 bili23 正在下载）`,
  POLICY_BLOCKED: tr`合规限制，不支持该操作`,
  INTERNAL: tr`内部错误`,
};

const str = (e: CoreError, k: string): string | undefined => {
  const v = e.context?.[k];
  return typeof v === "string" ? v : undefined;
};

/** 任务临时目录（`<输出目录>/.bili23-tmp/tsk_…`）只显示到输出目录。 */
function displayPath(p: string): string {
  const i = p.indexOf(".bili23-tmp");
  return i < 0 ? p : p.slice(0, i).replace(/[\\/]+$/, "");
}

function argInvalid(e: CoreError): string {
  const reason = str(e, "reason");
  if (str(e, "task_id") && str(e, "state")) return tr`任务当前的状态不允许此操作`;
  if (str(e, "task_id")) return reason === "not_found" ? tr`任务不存在` : tr`任务 ID 无效`;
  if (str(e, "field") === "output_dir") return tr`没有输出目录：请在下载选项或“设置 › 下载”中指定`;
  if (reason === "root_not_empty") return tr`媒体库中还有 ${Number(e.context?.files ?? 0)} 个文件在这个文件夹里，不能移除`;
  const key = str(e, "key");
  if (key) return tr`未知配置项：${key}`;
  const field = str(e, "field");
  const value = str(e, "value");
  if (field && value) return tr`参数无效：${field} ${value}`;
  if (field) return tr`参数无效：${field}`;
  return BASE.ARG_INVALID;
}

/** 命名规则文本的语法错误（crates/naming/src/text.rs `TextErrorKind`） */
const RULE_SYNTAX: Record<string, string> = {
  unclosed_var: tr`“{”没有闭合`,
  stray_close_brace: tr`多余的“}”`,
  unclosed_optional: tr`“<”没有闭合`,
  stray_close_angle: tr`多余的“>”`,
  unclosed_first_of: tr`“[”没有闭合`,
  stray_close_bracket: tr`多余的“]”`,
  stray_pipe: tr`多余的“|”`,
  first_of_arity: tr`“[ ]”里至少要有两个用“|”分开的选项`,
  separator_in_group: tr`可选段不能跨越多层文件夹`,
  bad_var_name: tr`变量名不对`,
  unknown_formatter: tr`没有这种格式`,
  bad_formatter_args: tr`格式的参数不对`,
  bad_shorthand: tr`“??”两边只能是变量名`,
  dangling_escape: tr`末尾的“\\”后面缺少字符`,
  too_deep: tr`嵌套得太深`,
};

function namingRule(e: CoreError): string {
  const syntax = str(e, "syntax");
  if (syntax) return tr`第 ${Number(e.context?.offset ?? 0) + 1} 个字符：${RULE_SYNTAX[syntax] ?? tr`写法不对`}`;
  if (str(e, "reason") === "not_found") return tr`命名规则不存在，可能已被删除：请在“设置 › 命名”中另选一条`;
  if (str(e, "reason") === "empty_file_name") return tr`命名规则没有文件名`;
  return BASE.ARG_INVALID_NAMING_RULE;
}

/** 一句话的说明。 */
export function describeError(e: CoreError): string {
  if (e.code === "ARG_INVALID") return argInvalid(e);
  if (e.code === "ARG_INVALID_NAMING_RULE") return namingRule(e);
  if (e.code === "ARG_INVALID_URL" && str(e, "reason") === "bad_bvid") {
    return tr`BV 号格式不对（应为 BV1 加 9 位字母或数字，共 12 位）：${str(e, "bvid") ?? ""}`;
  }
  let out = BASE[e.code] ?? tr`错误 ${e.code}`;
  switch (e.code) {
    case "IO_ENGINE_BUSY": {
      const program = str(e, "program");
      const pid = e.context?.pid;
      if (program && pid != null) out += tr`（${program}，PID ${String(pid)}）`;
      break;
    }
    case "ARG_INVALID_URL": {
      const url = str(e, "url");
      if (url) out += tr`：${url}`;
      break;
    }
    case "ARG_BAD_SELECTION": {
      const expr = str(e, "expr");
      if (expr) out += tr`：${expr}`;
      break;
    }
    case "CFG_INVALID": {
      const key = str(e, "key");
      const reason = str(e, "reason");
      if (key) out += tr`：${key}${reason ? tr`（${reason}）` : ""}`;
      break;
    }
    case "NET_HTTP_STATUS": {
      const s = e.context?.http_status;
      if (s != null) out += tr`（${String(s)}）`;
      break;
    }
    case "NET_API_CODE": {
      const c = e.context?.api_code;
      const m = str(e, "api_message");
      if (c != null) out += ` ${String(c)}`;
      if (m) out += tr`：${m}`;
      break;
    }
    case "LIB_ROOT_UNREACHABLE":
    case "LIB_FILE_CHANGED": {
      const p = str(e, "path");
      if (p) out += tr`：${p}`;
      break;
    }
    case "IO_PERMISSION":
    case "IO_NOT_FOUND":
    case "IO_OTHER":
    case "DL_DISK_FULL": {
      if (str(e, "field") === "output_dir") out = tr`输出目录不可用（${out}）`;
      const p = str(e, "path");
      if (p) out += tr`：${displayPath(p)}`;
      break;
    }
    default:
      break;
  }
  return out;
}

/** 通知的说明：按错误码，个别通知有自己的说法。 */
export function describeNotice(n: Notice): string {
  const text = describeError({ code: n.code, context: n.context } as CoreError);
  return n.context?.what === "library_backup" ? tr`媒体库没有备份成功，下次启动时会再试（${text}）` : text;
}

/** 任意异常的说明：core 的错误（抛出的，或结果里带的错误对象）按错误码，其他按消息。 */
export function errorText(e: unknown): string {
  if (e instanceof CoreFailure) return describeError(e.error);
  if (isCoreError(e)) return describeError(e);
  if (e instanceof Error) return e.message;
  return String(e);
}

/** 诊断信息（错误详情里显示）：错误码、开发者说明与结构化参数。 */
export function errorDetail(e: unknown): string | undefined {
  if (!(e instanceof CoreFailure)) return undefined;
  const ctx = e.error.context && Object.keys(e.error.context).length ? ` ${JSON.stringify(e.error.context)}` : "";
  return `[${e.error.code}] ${e.error.dev_message}${ctx}`;
}

/* 由 scripts/gen-types.mjs 从 src/core/schemas.json 生成，请勿手改（ADR-008）。 */

/**
 * 带类型前缀的 ID：`<前缀>_<32 位小写十六进制>`（ADR-006 §3）
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "OperationId".
 */
export type OperationId = string
/**
 * 带类型前缀的 ID：`<前缀>_<32 位小写十六进制>`（ADR-006 §3）
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "SourceId".
 */
export type SourceId = string
/**
 * 任务服务的状态。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "EngineStatus".
 */
export type EngineStatus = ("starting" | "running" | "failed")
/**
 * 错误类别：用于 CLI 退出码映射与界面分组。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ErrorCategory".
 */
export type ErrorCategory = ("ARG" | "NET" | "AUTH" | "RISK" | "RES" | "PARSE" | "DL" | "MEDIA" | "LIB" | "CFG" | "IO" | "POLICY" | "INTERNAL")
/**
 * 稳定的错误码。字符串形式是对外契约（CLI `--json`、Tauri、RPC）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ErrorCode".
 */
export type ErrorCode = ("ARG_INVALID_URL" | "ARG_BAD_SELECTION" | "ARG_INVALID_NAMING_RULE" | "ARG_INVALID" | "NET_TIMEOUT" | "NET_CONNECT" | "NET_PROXY_TUNNEL" | "NET_TLS" | "NET_HTTP_STATUS" | "NET_PROXY_CONNECT" | "NET_PROXY_AUTH" | "NET_DNS" | "NET_REDIRECT_BLOCKED" | "NET_SIGNING_KEYS_UNAVAILABLE" | "NET_API_CODE" | "AUTH_REQUIRED" | "AUTH_EXPIRED" | "AUTH_PERMISSION" | "RISK_412" | "RISK_352" | "RISK_509" | "RISK_CAPTCHA_REQUIRED" | "RES_NOT_FOUND" | "RES_REGION_LOCKED" | "RES_PAID_ONLY" | "RES_VIP_ONLY" | "RES_DRM_PROTECTED" | "PARSE_UNSUPPORTED" | "PARSE_SCHEMA_CHANGED" | "PARSE_SHORT_LINK_INVALID" | "DL_ALL_CDN_FAILED" | "DL_INTEGRITY" | "DL_DISK_FULL" | "DL_PARTIAL_FAILURE" | "MEDIA_FFMPEG_MISSING" | "MEDIA_FFMPEG_FAILED" | "MEDIA_WATCHDOG" | "MEDIA_COMPONENT_MISSING" | "MEDIA_DANMAKU_DECODE" | "MEDIA_SUBTITLE_FORMAT" | "LIB_ROOT_UNREACHABLE" | "LIB_DUPLICATE" | "LIB_RELOCATE_MISMATCH" | "LIB_NOT_FOUND" | "LIB_FILE_CHANGED" | "CFG_INVALID" | "CFG_VERSION_TOO_NEW" | "CFG_MIGRATION_FAILED" | "IO_PERMISSION" | "IO_NOT_FOUND" | "IO_SECRET_UNAVAILABLE" | "IO_OTHER" | "IO_TRASH_UNSUPPORTED" | "IO_DATABASE" | "IO_DB_VERSION_TOO_NEW" | "IO_ENGINE_BUSY" | "POLICY_BLOCKED" | "INTERNAL")
/**
 * 带类型前缀的 ID：`<前缀>_<32 位小写十六进制>`（ADR-006 §3）
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "LoginId".
 */
export type LoginId = string
/**
 * 检查的范围。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "CheckScope".
 */
export type CheckScope = ({
/**
 * 条目
 */
item_ids: MediaItemId[]
scope: "items"
} | {
/**
 * 根目录
 */
root_id: number
scope: "root"
} | {
scope: "all"
})
/**
 * 带类型前缀的 ID：`<前缀>_<32 位小写十六进制>`（ADR-006 §3）
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "MediaItemId".
 */
export type MediaItemId = string
/**
 * 查重之后怎么做（草案 03 §6.2 的"策略"）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "DedupAction".
 */
export type DedupAction = ("proceed" | "skip" | "ask" | "download_anyway" | "new_variant" | "replace" | "overwrite" | "find_first")
/**
 * 带类型前缀的 ID：`<前缀>_<32 位小写十六进制>`（ADR-006 §3）
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "TaskId".
 */
export type TaskId = string
/**
 * 下载哪几路流（配置 `download.streams`、`task.create` 的选项）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "StreamSelection".
 */
export type StreamSelection = ("av" | "video_only" | "audio_only" | "none")
/**
 * 带类型前缀的 ID：`<前缀>_<32 位小写十六进制>`（ADR-006 §3）
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "NodeId".
 */
export type NodeId = string
/**
 * 查重命中的情形（草案 03 §6.2）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "DedupCase".
 */
export type DedupCase = ("not_in_library" | "same_variant_present" | "other_variant" | "missing" | "unreachable")
/**
 * 关闭窗口时做什么。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "CloseAction".
 */
export type CloseAction = ("ask" | "tray" | "exit")
/**
 * 一条诊断。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "Diagnostic".
 */
export type Diagnostic = ({
/**
 * AST 中的位置
 */
path?: (number[] | null)
/**
 * 渲染结果中的段下标
 */
segment?: (number | null)
/**
 * 严重程度
 */
severity: Severity
} & Diagnostic1)
/**
 * 严重程度。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "Severity".
 */
export type Severity = ("info" | "warning" | "error")
export type Diagnostic1 = ({
code: "unknown_variable"
/**
 * 变量名
 */
name: string
} | {
code: "formatter"
/**
 * 第几个格式化器（`None` 表示链的末尾）
 */
index?: (number | null)
/**
 * 种类
 */
kind: FormatErrorKind
} | {
code: "literal_separator"
} | {
code: "first_of_arity"
} | {
code: "too_deep"
} | {
code: "optional_without_variable"
} | {
code: "unavailable_variable"
/**
 * 变量名
 */
name: string
} | {
code: "empty_variable"
/**
 * 变量名
 */
name: string
} | {
code: "empty_result"
} | {
code: "sanitized"
/**
 * 被替换的字符数
 */
count: number
} | {
code: "reserved_name"
} | {
code: "truncated"
/**
 * 截断前的字符数
 */
from_chars: number
/**
 * 保留的字符数（不含省略符）
 */
kept_chars: number
} | {
code: "root_too_long"
/**
 * 完整路径长度（UTF-16 单元）
 */
total_utf16: number
} | {
code: "pending_stream_variable"
/**
 * 变量名
 */
name: string
} | {
code: "duplicate"
/**
 * 与之重名的样本下标
 */
with: number
})
/**
 * 格式化器链的错误（稳定代码）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "FormatErrorKind".
 */
export type FormatErrorKind = ("type_mismatch" | "time_without_date" | "illegal_char_in_pattern" | "tz_after_date")
/**
 * 诊断项的结论。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "CheckStatus".
 */
export type CheckStatus = ("ok" | "warn" | "fail" | "skipped")
/**
 * 事件种类。字符串是点分 snake 形式（CLI `--jsonl`、JSON-RPC 通知使用这一形式），
 * Rust 变体是对应的 PascalCase（ADR-006 §4）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "EventKind".
 */
export type EventKind = ("parse.source_added" | "parse.source_state_changed" | "parse.nodes_appended" | "parse.nodes_updated" | "parse.pagination_changed" | "operation.progress" | "operation.finished" | "task.created" | "task.state_changed" | "task.progress" | "task.removed" | "task.counts_changed" | "task.queue_drained" | "auth.state_changed" | "login.qr_state_changed" | "notice" | "notice.dismissed" | "system.update_available" | "config.changed" | "parse.target_located" | "parse.target_pending" | "parse.target_unresolvable" | "parse.session_dormant" | "parse.session_closed" | "system.resync" | "library.item_changed" | "library.file_state_changed" | "library.root_reachability_changed")
/**
 * 批量解析时来源的展开策略（草案 01 §4.1）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ExpandPolicy".
 */
export type ExpandPolicy = ("natural" | "target_only")
/**
 * 账号侧列表中一项的种类（`account.folders`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "FolderKind".
 */
export type FolderKind = ("favorites" | "collected_favorites" | "season")
/**
 * 追番列表的两类（`account.follows`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "FollowKind".
 */
export type FollowKind = ("bangumi" | "cinema")
/**
 * 格式化器（草案 02 §3）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "Formatter".
 */
export type Formatter = ({
/**
 * 模式串
 */
pattern: string
type: "date"
} | {
type: "tz"
/**
 * 时区
 */
tz: TzSpec
} | {
/**
 * 填充字符
 */
fill: string
type: "pad"
/**
 * 宽度
 */
width: number
} | {
/**
 * 偏移量
 */
delta: number
type: "offset"
} | {
/**
 * 截断时追加的省略符
 */
ellipsis?: (string | null)
/**
 * 最多保留的字符数（不含省略符）
 */
max: number
type: "truncate"
} | {
/**
 * 原文
 */
from: string
/**
 * 替换为
 */
to: string
type: "replace"
} | {
type: "upper"
} | {
type: "lower"
} | {
/**
 * 默认文本
 */
text: string
type: "default"
})
/**
 * 时区设置。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "TzSpec".
 */
export type TzSpec = ({
type: "local"
} | {
seconds: number
type: "fixed"
})
/**
 * 片段。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "Fragment".
 */
export type Fragment = ({
/**
 * 文本
 */
text: string
type: "literal"
} | (VarRef & {
type: "var"
}) | {
/**
 * 段内片段
 */
fragments: Fragment[]
type: "optional"
} | {
/**
 * 分支（至少两个）
 */
alternatives: Fragment[][]
type: "first_of"
})
/**
 * 转换中发现的问题。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ImportIssue".
 */
export type ImportIssue = ({
code: "unknown_variable"
/**
 * 变量名
 */
name: string
} | {
code: "unsupported"
/**
 * 原因
 */
reason: UnsupportedReason
/**
 * 原文片段
 */
text: string
} | {
code: "renamed"
/**
 * 2.x 变量名
 */
from: string
/**
 * 3.x 变量名
 */
to: string
} | {
code: "timestamp_unit"
/**
 * 变量名
 */
name: string
} | {
code: "dropped_delimiter"
/**
 * 位置（按字符计）
 */
offset: number
} | {
code: "pattern_sanitized"
/**
 * 变量名
 */
name: string
})
/**
 * 无法转换的原因。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "UnsupportedReason".
 */
export type UnsupportedReason = ("bad_braces" | "conversion" | "nested_spec" | "format_spec" | "strftime" | "cross_layer_optional" | "too_deep")
/**
 * 内容类型（替代 2.x 的 VIDEO / BANGUMI / CHEESE / LESSON / AUDIO 位）。
 * 同时是命名变量 `content_kind` 的取值（草案 02 §4.2）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ContentKind".
 */
export type ContentKind = ("ugc" | "pgc" | "cheese" | "lesson" | "audio")
/**
 * 文件角色：`main`、`original_video`、`original_audio`、`danmaku:{格式}`、`subtitle:{语言}:{格式}`、`cover`、`nfo`、`info_json`、`tvshow_nfo`、`poster`
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "FileRole".
 */
export type FileRole = string
/**
 * 文件状态（草案 03 §3）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "FileState".
 */
export type FileState = ("present" | "changed" | "missing" | "unreachable" | "unknown")
/**
 * 条目与变体的汇总状态（草案 03 §3）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ItemStatus".
 */
export type ItemStatus = ("complete" | "partial" | "missing" | "unreachable")
/**
 * 变体的种类（草案 03 §2 `Variant.profile.kind`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "VariantKind".
 */
export type VariantKind = ("av" | "audio_only" | "video_only" | "attachments_only")
/**
 * 作品的种类：媒体库的海报墙一部作品显示为一张海报。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "WorkKind".
 */
export type WorkKind = ("season" | "collection" | "archive" | "course" | "single")
/**
 * 作品的排序依据。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "WorkSort".
 */
export type WorkSort = ("added" | "title" | "uploader" | "pubtime")
/**
 * HTTP 端点是否在运行。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "McpState".
 */
export type McpState = ("off" | "running" | "failed")
/**
 * 为什么给不出 `bili23 mcp` 的配置。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "McpProgramProblem".
 */
export type McpProgramProblem = ("app_image" | "translocated" | "missing")
/**
 * 视频的动态范围。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "DynamicRange".
 */
export type DynamicRange = ("sdr" | "hdr10" | "hlg" | "dolby_vision")
/**
 * 命名上下文：沿用 2.x 的 11 类，加上音频共 12 个（草案 02 §4.3）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "NamingContext".
 */
export type NamingContext = ("normal" | "part" | "collection" | "interactive" | "bangumi" | "course" | "favorite" | "space" | "history" | "watch_later" | "weekly" | "audio")
/**
 * 变量的值。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "Value".
 */
export type Value = ({
type: "text"
value: string
} | {
type: "int"
value: number
} | {
type: "time"
value: string
})
/**
 * 当前登录的账号能不能下载这个条目（由 [`Availability`] 与账号状态换算）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ItemAccess".
 */
export type ItemAccess = ("allowed" | "restricted" | "invalid")
/**
 * 条目的可用性（草案 01 §3.2）。2.x 的 `badge` 原文只用于展示，不再承担语义（R1 §4 第 3 条）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "Availability".
 */
export type Availability = ("available" | "expired" | "needs_login" | "paid_only" | "vip_only" | "charge_only" | "region_locked" | "unknown")
/**
 * 条目标记，按名字以 ` | ` 连接，例如 `PREVIEW | TRIAL`；没有标记时为空串
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ItemFlags".
 */
export type ItemFlags = string
/**
 * 条目形态（替代 NORMAL / PART / INTERACTIVE 位）。分P序号放在条目的 `part_number` 字段中。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "Shape".
 */
export type Shape = ("single" | "part" | "interactive_node")
/**
 * 来源类型，记录在 Source 上，不放在节点上（替代 `SPACE` / `FAVLIST` / `WATCH_LATER` / `HISTORY` / `WEEKLY` /
 * `COLLECTION_LIST` 位，草案 01 §3.2）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "SourceKind".
 */
export type SourceKind = ("direct" | "space" | "favlist" | "watch_later" | "history" | "popular" | "collection_list" | "audio_menu")
/**
 * 来源键，例如 `bili:ugc:170001:279786`、`bili:pgc:ep:12345`（草案 01 §3.3）
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "SourceKey".
 */
export type SourceKey = string
/**
 * 任务状态（P3 清单 Q2）。
 * 
 * 主路径：`queued` → `resolving` →（`awaiting_decision`）→ `downloading` → `post_processing`
 * → `registering` → `completed` / `completed_with_warnings`；旁路：`paused`、`failed`、`cancelled`、`skipped`。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "TaskState".
 */
export type TaskState = ("queued" | "resolving" | "awaiting_decision" | "downloading" | "paused" | "post_processing" | "registering" | "completed" | "completed_with_warnings" | "failed" | "cancelled" | "skipped")
/**
 * 节点种类（草案 01 §3.1，替代 `TREE_NODE` 位）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "NodeKind".
 */
export type NodeKind = ("root" | "collection" | "section" | "multi_part" | "interactive_graph" | "item")
/**
 * 分派的原因。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "DispatchReason".
 */
export type DispatchReason = ({
by: "media_kind"
value: ContentKind
} | {
by: "source"
value: SourceKind
} | {
by: "structure"
value: Shape
} | {
by: "collection"
})
/**
 * 带类型前缀的 ID：`<前缀>_<32 位小写十六进制>`（ADR-006 §3）
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "NoticeId".
 */
export type NoticeId = string
/**
 * 带类型前缀的 ID：`<前缀>_<32 位小写十六进制>`（ADR-006 §3）
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "SessionId".
 */
export type SessionId = string
/**
 * 通知的级别。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "NoticeSeverity".
 */
export type NoticeSeverity = ("info" | "warning" | "error")
/**
 * 快照的投影（草案 01 §7）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "Projection".
 */
export type Projection = ("tree" | "items")
/**
 * 删除记录时如何处理文件（草案 03 §8）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "RemoveFiles".
 */
export type RemoveFiles = ("none" | "trash" | "permanent")
/**
 * 打开文件位置的结果。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "RevealOutcome".
 */
export type RevealOutcome = ({
outcome: "revealed"
/**
 * 文件路径
 */
path: string
} | {
outcome: "opened_dir"
/**
 * 目录
 */
path: string
})
/**
 * 打开文件位置的对象（`library.reveal` 的参数）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "RevealTarget".
 */
export type RevealTarget = ({
/**
 * 条目
 */
item_id: MediaItemId
target: "item"
} | {
/**
 * 文件
 */
file_id: number
target: "file"
})
/**
 * `number` 别名的指向。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "NumberAlias".
 */
export type NumberAlias = ("order" | "index_in_group" | "episode_number" | "batch_index")
/**
 * 互动视频剧情图的探查状态（草案 01 §8）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ExploreStatus".
 */
export type ExploreStatus = ("unexplored" | "exploring" | "partial" | "complete")
/**
 * 13 类链接。代码与 2.x 的解析类型标识一致（`util/common/data/url_pattern.py:4-24`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "LinkKind".
 */
export type LinkKind = ("video" | "bangumi" | "cheese" | "lesson" | "list" | "favlist" | "space" | "popular" | "watch_later" | "history" | "festival" | "b23" | "audio")
/**
 * 来源的加载状态（草案 01 §4.3）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "SourceState".
 */
export type SourceState = ("pending" | "loading" | "loaded" | "failed" | "paused")
/**
 * 目标定位的状态（草案 01 §5）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "TargetState".
 */
export type TargetState = ({
state: "none"
} | {
state: "pending"
} | {
/**
 * 目标节点
 */
node_ids: NodeId[]
state: "located"
} | {
state: "unresolvable"
})
/**
 * 封面缩略图的尺寸档位（`cover.thumbnail`）。只分几档，避免同一张图存出很多尺寸。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "SizeClass".
 */
export type SizeClass = ("small" | "medium" | "large" | "poster" | "original")
/**
 * 音频编码。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "AudioCodec".
 */
export type AudioCodec = ("AAC" | "FLAC" | "EAC3")
/**
 * 音质。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "AudioQuality".
 */
export type AudioQuality = ("HI_RES" | "DOLBY_ATMOS" | "192K" | "132K" | "64K")
/**
 * 媒体形式（2.x `MediaType`，`previewer.py:111-124`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "MediaForm".
 */
export type MediaForm = ("dash" | "flv" | "mp4" | "m4a")
/**
 * 取流的对象：由条目决定走哪个取流接口、带哪些参数。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "StreamTarget".
 */
export type StreamTarget = ({
api: "ugc"
/**
 * bvid
 */
bvid: string
/**
 * cid
 */
cid: number
} | {
api: "pgc"
/**
 * bvid
 */
bvid: string
/**
 * cid
 */
cid: number
} | {
/**
 * aid
 */
aid: number
api: "pugv"
/**
 * cid
 */
cid: number
/**
 * `ep_id`
 */
ep_id: number
} | {
api: "audio"
/**
 * 音频 sid
 */
sid: number
} | {
api: "lesson"
/**
 * 小节的定位信息
 */
ids: LessonIds
})
/**
 * 视频编码。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "VideoCodec".
 */
export type VideoCodec = ("AVC" | "HEVC" | "AV1")
/**
 * 画质。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "VideoQuality".
 */
export type VideoQuality = ("8K" | "DOLBY_VISION" | "HDR" | "4K_SDR" | "4K" | "1080P60" | "1080P+" | "AI" | "1080P" | "720P" | "480P" | "360P")
/**
 * 任务列表的排序键。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "TaskSort".
 */
export type TaskSort = ("created" | "completed" | "title")
/**
 * 变量在某个命名上下文中的可用性。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "VarAvailability".
 */
export type VarAvailability = ("always" | "sometimes" | "never")
/**
 * 求值时机（草案 02 §7.2）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "EvalStage".
 */
export type EvalStage = ("on_create" | "on_stream_selected")
/**
 * 变量分组。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "VarGroup".
 */
export type VarGroup = ("common" | "title" | "index" | "time" | "id" | "source" | "media")
/**
 * 变量的类型。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "VarType".
 */
export type VarType = ("text" | "int" | "time")
/**
 * 选中的作品（`library.select`）：换成其中的全部条目，用于批量检查、刷新、移除。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "WorkSelection".
 */
export type WorkSelection = ({
select: "works"
/**
 * 作品
 */
work_ids: string[]
} | {
/**
 * 查询条件
 */
query: LibraryWorksQuery
select: "query"
})

/**
 * 由 apps/gui/src-tauri/src/schema.rs 生成，请勿手改
 */
export interface CoreTypes {
AddSourcesResult?: AddSourcesResult
AdoptReport?: AdoptReport
AppStatus?: AppStatus
AuthStatus?: AuthStatus
Captcha?: Captcha
CaptchaStart?: CaptchaStart
CheckScope?: CheckScope
ConfigChange?: ConfigChange
ConfigImport?: ConfigImport
ConflictDecision?: ConflictDecision
CoreError?: CoreError
CreateOptions?: CreateOptions
CreateReport?: CreateReport
DedupAction?: DedupAction
DedupCase?: DedupCase
DedupChoice?: DedupChoice
DesktopPrefs?: DesktopPrefs
DesktopStatus?: DesktopStatus
Diagnostic?: Diagnostic
DiagnosticsBundle?: DiagnosticsBundle
DoctorReport?: DoctorReport
ErrorCode?: ErrorCode
EventKind?: EventKind
ExpandPolicy?: ExpandPolicy
FindMovedReport?: FindMovedReport
FolderEntry?: FolderEntry
FolderKind?: FolderKind
FollowKind?: FollowKind
FollowPage?: FollowPage
Formatter?: Formatter
Fragment?: Fragment
GeetestResult?: GeetestResult
ImportIssue?: ImportIssue
ImportResult?: ImportResult
ItemDetail?: ItemDetail
LegacyInstall?: LegacyInstall
LibraryListQuery?: LibraryListQuery
LibraryPage?: LibraryPage
LibraryWorkDetail?: LibraryWorkDetail
LibraryWorksPage?: LibraryWorksPage
LibraryWorksQuery?: LibraryWorksQuery
LookupEntry?: LookupEntry
McpStatus?: McpStatus
MediaInfoEntry?: MediaInfoEntry
NamingContext?: NamingContext
NamingPreview?: NamingPreview
NodeDetail?: NodeDetail
NodeNaming?: NodeNaming
NodeRange?: NodeRange
NodeView?: NodeView
Notice?: Notice
PathsView?: PathsView
Projection?: Projection
QrStart?: QrStart
RefreshReport?: RefreshReport
RelocateReport?: RelocateReport
RemoveFiles?: RemoveFiles
RemovePreview?: RemovePreview
RemoveReport?: RemoveReport
RevealOutcome?: RevealOutcome
RevealTarget?: RevealTarget
RootView?: RootView
RuleBook?: RuleBook
RuleDraft?: RuleDraft
RuleOptions?: RuleOptions
RuleView?: RuleView
Scope?: Scope
SelectionResult?: SelectionResult
SessionSnapshot?: SessionSnapshot
SessionSummary?: SessionSummary
SizeClass?: SizeClass
SmsSent?: SmsSent
SourceSummary?: SourceSummary
StreamOptions?: StreamOptions
StreamPreference?: StreamPreference
SubtitleOption?: SubtitleOption
TaskListQuery?: TaskListQuery
TaskPage?: TaskPage
TaskProgress?: TaskProgress
TaskRejection?: TaskRejection
TaskState?: TaskState
TaskSummary?: TaskSummary
TaskTransition?: TaskTransition
Template?: Template
UpdateInfo?: UpdateInfo
VariableView?: VariableView
VersionInfo?: VersionInfo
WorkSelection?: WorkSelection
}
/**
 * `parse.add_sources` 的结果。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "AddSourcesResult".
 */
export interface AddSourcesResult {
operation_id: OperationId
source_ids: SourceId[]
}
/**
 * `library.adopt` 的结果（`operation.finished` 的 `result`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "AdoptReport".
 */
export interface AdoptReport {
/**
 * 已经在库中的（跳过）
 */
already_known: number
/**
 * 中途取消：已经读完的照常登记，其余的没有处理
 */
cancelled?: boolean
/**
 * 新登记的主文件中可能损坏的（完整路径）
 */
damaged?: string[]
/**
 * 只确定到稿件、分P未确定的
 */
part_unresolved: number
/**
 * 新登记的组（变体）数
 */
registered: number
/**
 * 识别不了的
 */
unrecognized: number
}
/**
 * 宿主状态：启动是否成功、任务服务是否在运行、是否处于风控暂停。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "AppStatus".
 */
export interface AppStatus {
/**
 * 任务服务
 */
engine: EngineStatus
/**
 * 任务服务启动失败的错误
 */
engine_error?: (CoreError | null)
/**
 * 引擎锁的持有者
 */
engine_holder?: (EngineHolder | null)
/**
 * 界面语言：`zh-CN`、`zh-TW` 或 `en-US`（core 没有启动时按系统语言）
 */
language: string
/**
 * 风控暂停中（解析的自动加载与下载派发都已停止，`task_run` 解除）
 */
risk_paused: boolean
/**
 * `App::start` 失败时的错误；有值时其余命令都不可用
 */
start_error?: (CoreError | null)
}
/**
 * core 对外的错误（ADR-006 §6）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "CoreError".
 */
export interface CoreError {
/**
 * 类别（由 `code` 决定，序列化时一并输出，方便前端分组）
 */
category: ErrorCategory
/**
 * 稳定的错误码
 */
code: ErrorCode
/**
 * 结构化参数（不含敏感信息）
 */
context?: {
[k: string]: unknown | undefined
}
/**
 * 英文，只用于日志和诊断，不直接展示给用户
 */
dev_message: string
/**
 * 是否可重试
 */
retryable: boolean
}
/**
 * 引擎持有者（另一个进程持有数据目录的引擎锁时，`IO_ENGINE_BUSY` 的提示用）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "EngineHolder".
 */
export interface EngineHolder {
pid: number
program: string
since_ms: number
}
/**
 * 登录状态（`login.status`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "AuthStatus".
 */
export interface AuthStatus {
/**
 * 头像地址
 */
face?: (string | null)
/**
 * 是否已登录
 */
logged_in: boolean
/**
 * uid
 */
uid?: (number | null)
/**
 * 用户名
 */
uname?: (string | null)
/**
 * 是否为有效的大会员
 */
vip: boolean
}
/**
 * 极验参数（`login.captcha.start`，L04）。geetest 由前端渲染（ADR-006）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "Captcha".
 */
export interface Captcha {
/**
 * geetest 的 challenge
 */
challenge: string
/**
 * geetest 的 gt
 */
gt: string
/**
 * 登录流程的 token
 */
token: string
}
/**
 * `login.captcha_start` 的结果。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "CaptchaStart".
 */
export interface CaptchaStart {
captcha: Captcha
login_id: LoginId
}
/**
 * 修改配置的结果（`config.set` / `config.reset`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ConfigChange".
 */
export interface ConfigChange {
/**
 * 点分键；整份配置重置时为空串
 */
key: string
/**
 * 要重启程序才生效（例如代理、User-Agent：HTTP 客户端在启动时建立）
 */
restart_required: boolean
/**
 * 修改后的值（整份重置时为整份配置）
 */
value: {
[k: string]: unknown | undefined
}
}
/**
 * 导入配置的结果（`config.import`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ConfigImport".
 */
export interface ConfigImport {
/**
 * 导入之前的配置的备份文件
 */
backup?: (string | null)
/**
 * 绑定的命名规则在本机不存在、改回内置规则的命名上下文
 */
dropped_bindings: string[]
/**
 * 导入的配置来自更早的版本，已按迁移链升级；值是原来的版本号
 */
migrated_from?: (number | null)
/**
 * 要重启程序才全部生效
 */
restart_required: boolean
/**
 * 本程序不认识、没有导入的键（点分键）
 */
unknown_keys: string[]
}
/**
 * 对一个查重问题的回答（`task.resolve_conflicts` 的输入，草案 03 §6.2）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ConflictDecision".
 */
export interface ConflictDecision {
/**
 * 回答：该情形允许的动作之一（`DedupCase::allowed_actions`，不能是 `ask`）；不允许的动作按跳过处理
 */
choice: DedupAction
/**
 * 任务
 */
id: TaskId
}
/**
 * `task.create` 的选项（下载选项对话框 / CLI 参数）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "CreateOptions".
 */
export interface CreateOptions {
/**
 * `batch_index` 的起始号（D3；默认 1）
 */
batch_start?: (number | null)
/**
 * 查重策略；不设置时用配置 `library.dedup`（草案 03 §6.2，P4-11）
 */
dedup?: (DedupPolicy | null)
/**
 * 附加内容：只覆盖给出的项，其余沿用配置 `extras.*`
 */
extras?: (ExtrasOverride | null)
/**
 * 同一来源键已有没有结束的任务、而这次的选项不同时：保留旧任务、不新建，列在结果的 `kept` 中
 * （默认替换旧任务）。不是用户亲手操作的调用方（MCP）用它，避免丢掉已有进度
 */
keep_existing?: boolean
/**
 * 是否合并音视频；不设置时用配置 `postprocess.merge`
 */
merge?: (boolean | null)
/**
 * 这一次临时改用的命名规则 ID，对所有条目生效；不设置时按命名上下文取配置 `naming.bindings`（P5-04）
 */
naming_rule?: (string | null)
/**
 * 非交互（CLI `--non-interactive`、非终端）：查重的"询问"按跳过处理（草案 03 §6.1）
 */
non_interactive?: boolean
/**
 * 输出目录；不设置时用配置 `download.default_dir`
 */
output_dir?: (string | null)
/**
 * 选流偏好；不设置时用配置（全部"自动"）
 */
preference?: (StreamPreference | null)
/**
 * 下载哪几路流；不设置时用配置
 */
streams?: (StreamSelection | null)
}
/**
 * 各命中情形的默认策略（草案 03 §11，【已定】）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "DedupPolicy".
 */
export interface DedupPolicy {
/**
 * 文件缺失时
 */
missing?: (DedupAction & string)
/**
 * 已有其他变体时
 */
other_variant?: (DedupAction & string)
/**
 * 相同变体已存在时
 */
same_variant?: (DedupAction & string)
/**
 * 文件位于不可达根目录时
 */
unreachable?: (DedupAction & string)
}
/**
 * `task.create` 对附加内容配置（`extras.*`）的覆盖：`None` 表示沿用配置。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ExtrasOverride".
 */
export interface ExtrasOverride {
/**
 * 章节（嵌入主文件）
 */
chapters?: (boolean | null)
/**
 * 封面（另存为图片）
 */
cover?: (boolean | null)
/**
 * 另存的封面格式（`jpg` / `png` / `webp` / `avif`）
 */
cover_format?: (string | null)
/**
 * 弹幕格式（`xml` / `json` / `ass`，可以多选；空表示不下载）
 */
danmaku_formats?: (string[] | null)
/**
 * JSON 元数据
 */
json_metadata?: (boolean | null)
/**
 * NFO
 */
nfo?: (boolean | null)
/**
 * 字幕文件格式（`srt` / `ass` / `lrc` / `txt` / `json`）
 */
subtitle_format?: (string | null)
/**
 * 只要这些语言的字幕（接口的语言代码）；空表示全部
 */
subtitle_languages?: (string[] | null)
/**
 * 字幕
 */
subtitles?: (boolean | null)
}
/**
 * 选流偏好。`None` 表示"自动"（2.x 的 200 / 20 / 30300）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "StreamPreference".
 */
export interface StreamPreference {
/**
 * 音质 `id`
 */
audio_quality?: (number | null)
/**
 * 音质优先级（`id`）
 */
audio_quality_priority: number[]
/**
 * 编码 `codecid`
 */
video_codec?: (number | null)
/**
 * 编码优先级（`codecid`）
 */
video_codec_priority: number[]
/**
 * 画质 `qn`
 */
video_quality?: (number | null)
/**
 * 画质优先级（`qn`）
 */
video_quality_priority: number[]
}
/**
 * `task.create` 的结果（W21-c：同一批中来源键相同的节点只建第一个）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "CreateReport".
 */
export interface CreateReport {
/**
 * 因为与同一批中前面的节点来源键相同而没有建任务的节点
 */
duplicates: NodeId[]
/**
 * 原样保留的已有任务（`keep_existing`）：同一来源键已有没有结束的任务、但这次的选项不同，没有新建，
 * 也不在 `tasks` 中
 */
kept?: TaskId[]
/**
 * 被替换掉的已有任务：同一来源键已有没有结束的任务、但这次的选项不同，旧任务的记录与临时文件已删除，
 * 按这次的选项新建（新任务在 `tasks` 中）
 */
replaced?: TaskId[]
/**
 * `tasks` 中复用的已有任务：同一来源键已有没有结束的任务（排队、暂停、失败、等待决定），且这次的选项
 * （输出目录、流偏好、流选择、附加内容、后处理、查重策略）与它相同时不新建，暂停的继续、失败的重试，沿用断点
 */
reused?: TaskId[]
/**
 * 新任务，顺序与去重后的节点顺序相同
 */
tasks: TaskId[]
}
/**
 * 一种查重情形可以怎么处理：设置界面与查重问题的选项由它生成。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "DedupChoice".
 */
export interface DedupChoice {
/**
 * 允许的动作，按显示顺序
 */
actions: DedupAction[]
/**
 * 情形
 */
case: DedupCase
/**
 * 对应的配置键 `library.dedup.<key>`
 */
key: string
}
/**
 * 桌面偏好。默认值与 2.x 相同：除"每次询问"外全部关闭。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "DesktopPrefs".
 */
export interface DesktopPrefs {
/**
 * 窗口置顶
 */
always_on_top: boolean
/**
 * 关闭窗口时
 */
close_action: CloseAction
/**
 * 云母效果（Windows 11）
 */
mica: boolean
/**
 * 下载完成或失败时发系统通知
 */
notify: boolean
/**
 * 记住窗口的位置、大小与最大化状态
 */
remember_window: boolean
/**
 * 启动时不显示窗口，只留托盘图标
 */
silent_start: boolean
}
/**
 * 桌面环境支持什么，界面据此显示或停用设置项。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "DesktopStatus".
 */
export interface DesktopStatus {
/**
 * 支持云母效果
 */
mica: boolean
/**
 * 托盘图标可用；不可用时关闭窗口就是退出
 */
tray: boolean
}
/**
 * 诊断包（`system.doctor_bundle`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "DiagnosticsBundle".
 */
export interface DiagnosticsBundle {
/**
 * 包里的文件
 */
files: string[]
/**
 * 生成的 zip 文件
 */
path: string
/**
 * zip 的大小（字节）
 */
size: number
}
/**
 * 诊断报告（`system.doctor`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "DoctorReport".
 */
export interface DoctorReport {
/**
 * 各诊断项，顺序固定
 */
checks: DoctorCheck[]
/**
 * 版本
 */
version: VersionInfo
}
/**
 * 一个诊断项（`system.doctor`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "DoctorCheck".
 */
export interface DoctorCheck {
/**
 * 结构化的细节（路径、版本、来源……），前端据此拼文案
 */
detail?: {
[k: string]: unknown | undefined
}
/**
 * 出错时的错误
 */
error?: (CoreError | null)
/**
 * 诊断项的稳定代码：`ffmpeg`、`ffmpeg_components`、`ffprobe`、`dir_config`、`dir_data`、`dir_cache`、`dir_logs`、
 * `secret_store`、`engine_lock`、`proxy`、`network`、`update`
 */
id: string
/**
 * 结论
 */
status: CheckStatus
}
/**
 * 版本信息（`system.version`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "VersionInfo".
 */
export interface VersionInfo {
/**
 * CPU 架构（`x86_64` / `aarch64`）
 */
arch: string
/**
 * 操作系统（`windows` / `macos` / `linux`）
 */
os: string
/**
 * 程序版本（语义化版本号）
 */
version: string
}
/**
 * `library.find_moved` 的结果。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "FindMovedReport".
 */
export interface FindMovedReport {
/**
 * 找回的文件：文件 ID 与新路径
 */
found: [number, string][]
/**
 * 仍然缺失的文件数
 */
still_missing: number
}
/**
 * 登录账号自己的收藏夹与订阅（`account.folders`；只读本人数据，ADR-000 R6）。
 * 每一项给出可以直接解析的链接，界面点开后走普通的解析流程。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "FolderEntry".
 */
export interface FolderEntry {
/**
 * 封面地址（接口给出时）
 */
cover?: (string | null)
/**
 * 收藏夹或合集的 ID
 */
id: number
/**
 * 种类
 */
kind: FolderKind
/**
 * 内容数
 */
media_count: number
/**
 * 创建者（订阅的收藏夹与合集）
 */
owner?: (string | null)
/**
 * 标题
 */
title: string
/**
 * 解析用的链接
 */
url: string
}
/**
 * 追番列表的一页（`account.follows`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "FollowPage".
 */
export interface FollowPage {
/**
 * 这一页的内容
 */
entries: FollowEntry[]
/**
 * 后面还有没有
 */
has_more: boolean
/**
 * 页码，从 1 开始
 */
page: number
/**
 * 总数
 */
total: number
}
/**
 * 登录账号追的一部番剧或影视（`account.follows`；只读本人数据，ADR-000 R6）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "FollowEntry".
 */
export interface FollowEntry {
/**
 * 封面地址
 */
cover?: (string | null)
/**
 * 更新到哪一集（接口原文，例如"全 12 话"）
 */
latest?: (string | null)
/**
 * 看到哪里（接口原文）
 */
progress?: (string | null)
/**
 * 季的 ID（ssid）
 */
season_id: number
/**
 * 类型的名称（接口原文，例如"番剧""电影"）
 */
season_type: string
/**
 * 标题
 */
title: string
/**
 * 解析用的链接
 */
url: string
}
/**
 * 变量引用。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "VarRef".
 */
export interface VarRef {
/**
 * 格式化器链，按书写顺序执行
 */
formatters?: Formatter[]
/**
 * 变量名
 */
name: string
}
/**
 * geetest 完成后的结果（前端回传）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "GeetestResult".
 */
export interface GeetestResult {
/**
 * seccode
 */
seccode: string
/**
 * validate
 */
validate: string
}
/**
 * 转换结果。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ImportResult".
 */
export interface ImportResult {
/**
 * 发现的问题
 */
issues: ImportIssue[]
/**
 * 转换出的模板；有 `UnknownVariable` 或 `Unsupported` 时为 `None`
 */
template?: (Template | null)
/**
 * 模板的规范文本
 */
text?: (string | null)
}
/**
 * 模板：若干目录层，最后一层是文件基名（不含扩展名）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "Template".
 */
export interface Template {
/**
 * 目录层
 */
segments: PathSegment[]
}
/**
 * 一个目录层。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "PathSegment".
 */
export interface PathSegment {
/**
 * 片段
 */
fragments: Fragment[]
/**
 * 可选目录层：层内（不含嵌套段）引用的变量为空时，整层不创建
 */
optional?: boolean
}
/**
 * `library.item` 的结果。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ItemDetail".
 */
export interface ItemDetail {
/**
 * 内容类型
 */
content_kind: ContentKind
/**
 * 首次登记时间（Unix 毫秒）
 */
first_added_at_ms: number
/**
 * 关联到条目所在组的共享文件（`tvshow.nfo`、海报）
 */
group_files: FileView[]
/**
 * 条目 ID
 */
item_id: MediaItemId
/**
 * 元数据快照；没有记录时各字段都是未知
 */
meta?: MediaMeta
/**
 * 来源键
 */
source_key: string
/**
 * 汇总状态
 */
status: ItemStatus
/**
 * 标题快照
 */
title: string
/**
 * 变体
 */
variants: VariantView[]
/**
 * 所属作品的 ID（`library.work` 的参数）；不属于任何组时就是条目自己
 */
work_id?: string
}
/**
 * 一个文件。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "FileView".
 */
export interface FileView {
/**
 * 文件 ID（库内）
 */
file_id: number
/**
 * 上次检查的时间（Unix 毫秒）
 */
last_checked_at_ms?: (number | null)
/**
 * 由根目录当前路径拼出的完整路径
 */
path: string
/**
 * 相对根目录的路径（`/` 分隔）
 */
rel_path: string
/**
 * 角色
 */
role: FileRole
/**
 * 根目录 ID
 */
root_id: number
/**
 * 大小
 */
size: number
/**
 * 状态
 */
state: FileState
}
/**
 * 条目与作品共用的元数据快照（草案 03 §2 `meta_ref`，L2）。文字为空、数字为 0 都表示未知。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "MediaMeta".
 */
export interface MediaMeta {
/**
 * 封面地址（番剧、课程的作品级为竖版海报，其余为横版封面）
 */
cover?: string
/**
 * 简介
 */
description?: string
/**
 * 时长（秒）
 */
duration?: number
/**
 * 会员购课程的定位信息（来源键里没有 `lesson_id`、`item_id`，刷新元数据时要用）
 */
lesson?: (LessonIds | null)
/**
 * 发布时间（Unix 秒）
 */
pubtime?: number
/**
 * 作品内的序号：番剧、课程的集号，多P稿件的分P号
 */
sort_no?: number
/**
 * 标签、番剧的风格
 */
tags?: string[]
/**
 * UP 主
 */
uploader?: string
/**
 * UP 主 uid
 */
uploader_uid?: number
/**
 * 页面地址
 */
url?: string
}
/**
 * 会员购课程的定位信息（该类课程没有 aid / cid / `ep_id`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "LessonIds".
 */
export interface LessonIds {
/**
 * `courseId`
 */
course_id: number
/**
 * `itemId`
 */
item_id: number
/**
 * `lessonId`
 */
lesson_id: number
/**
 * `sectionId`
 */
section_id: number
}
/**
 * 一个变体。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "VariantView".
 */
export interface VariantView {
/**
 * 完成时间（Unix 毫秒）
 */
completed_at_ms: number
/**
 * 已嵌入主文件的内容（`cover`、`subtitle:zh-CN`、`chapters`……），不作为独立文件登记
 */
embedded: string[]
/**
 * 文件
 */
files: FileView[]
/**
 * profile
 */
profile: VariantProfile
/**
 * 汇总状态
 */
status: ItemStatus
/**
 * 产生它的任务（接管的文件没有）
 */
task_id?: (TaskId | null)
/**
 * 变体 ID（库内）
 */
variant_id: number
}
/**
 * 变体的身份（以规范化后的形式比较）。各代码取 `bili23-domain::quality` 的稳定代码；
 * 作为"偏好"使用时（建任务时的查重第 1 检查点），`None` 表示"不限"。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "VariantProfile".
 */
export interface VariantProfile {
/**
 * 音质代码
 */
audio_quality?: (string | null)
/**
 * 容器（`mp4` / `mkv` / `m4a` / `mp3` / `flv`）
 */
container?: (string | null)
/**
 * 画质、编码、音质由文件内容推断（收编的文件），不是下载时选定的：分不出的档位按较低的一档记
 */
inferred?: boolean
/**
 * 种类
 */
kind: VariantKind
/**
 * 是否保留了原始音视频流
 */
original_files?: boolean
/**
 * 视频编码代码
 */
video_codec?: (string | null)
/**
 * 画质代码
 */
video_quality?: (string | null)
}
/**
 * 检测到的 1.x / 2.x 安装（`system.legacy_install`，ADR-002 第 4 节）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "LegacyInstall".
 */
export interface LegacyInstall {
/**
 * 可以由 `system.legacy_trash` 移到废纸篓（macOS）
 */
can_trash: boolean
/**
 * 安装位置
 */
path?: (string | null)
/**
 * 卸载命令，由用户自己在终端中运行（Linux）
 */
uninstall_command?: (string | null)
/**
 * 版本号；读不到时为空
 */
version?: (string | null)
}
/**
 * `library.list` 的查询。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "LibraryListQuery".
 */
export interface LibraryListQuery {
/**
 * 上一页的游标
 */
after?: (string | null)
/**
 * 内容类型
 */
content_kind?: (ContentKind | null)
/**
 * 每页条数（1～1000）
 */
limit?: number
/**
 * 标题包含的文字
 */
text?: (string | null)
}
/**
 * `library.list` 的一页。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "LibraryPage".
 */
export interface LibraryPage {
/**
 * 条目
 */
items: LibraryListItem[]
/**
 * 下一页的游标
 */
next?: (string | null)
}
/**
 * `library.list` 的一项。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "LibraryListItem".
 */
export interface LibraryListItem {
/**
 * 所属的多P稿件的标题（条目是其中一个分P时）
 */
archive_title?: (string | null)
/**
 * 内容类型
 */
content_kind: ContentKind
/**
 * 封面地址，未知时为空
 */
cover?: string
/**
 * 时长（秒），未知时为 0
 */
duration?: number
/**
 * 首次登记时间
 */
first_added_at_ms: number
/**
 * 条目 ID
 */
item_id: MediaItemId
/**
 * 发布时间（Unix 秒），未知时为 0
 */
pubtime?: number
/**
 * 作品内的序号，未知时为 0
 */
sort_no?: number
/**
 * 来源键
 */
source_key: string
/**
 * 汇总状态
 */
status: ItemStatus
/**
 * 标题
 */
title: string
/**
 * UP 主，未知时为空
 */
uploader?: string
/**
 * 变体数
 */
variant_count: number
}
/**
 * 作品详情（`library.work`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "LibraryWorkDetail".
 */
export interface LibraryWorkDetail {
/**
 * 作品共用的文件（`tvshow.nfo`、海报）
 */
files: FileView[]
/**
 * 条目，按作品内的顺序
 */
items: LibraryListItem[]
/**
 * 作品级的元数据
 */
meta: MediaMeta
/**
 * 作品
 */
work: LibraryWork
}
/**
 * 一部作品。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "LibraryWork".
 */
export interface LibraryWork {
/**
 * 内容类型
 */
content_kind: ContentKind
/**
 * 封面地址，未知时为空
 */
cover: string
/**
 * 库中的条目数
 */
item_count: number
/**
 * 单个条目时，条目的 ID
 */
item_id?: (MediaItemId | null)
/**
 * 种类
 */
kind: WorkKind
/**
 * 最近一个条目加入的时间
 */
last_added_at_ms: number
/**
 * 其中文件缺失的条目数
 */
missing_count: number
/**
 * 其中部分下载的条目数
 */
partial_count: number
/**
 * 发布时间（Unix 秒），未知时为 0
 */
pubtime: number
/**
 * 汇总状态：各条目状态相同时就是它，否则为 `partial`
 */
status: ItemStatus
/**
 * 标题
 */
title: string
/**
 * 其中无法访问的条目数
 */
unreachable_count: number
/**
 * UP 主，未知时为空
 */
uploader: string
/**
 * UP 主 uid，未知时为 0
 */
uploader_uid: number
/**
 * 作品 ID：组为 `g:{组 ID}`，单个条目为 `i:{条目 ID}`；只用于后续操作，不长期承诺
 */
work_id: string
}
/**
 * `library.works` 的一页。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "LibraryWorksPage".
 */
export interface LibraryWorksPage {
/**
 * 各状态的作品数
 */
counts: WorkCounts
/**
 * 库中的条目总数（不受条件影响）
 */
library_items: number
/**
 * 符合条件的作品总数
 */
total: number
/**
 * 作品
 */
works: LibraryWork[]
}
/**
 * 各状态的作品数（按当前的文字、类型条件，不受状态条件影响），筛选菜单用。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "WorkCounts".
 */
export interface WorkCounts {
/**
 * 全部
 */
all: number
/**
 * 全部条目都完整的
 */
complete: number
/**
 * 含有文件缺失的条目的
 */
missing: number
/**
 * 含有部分下载的条目的
 */
partial: number
/**
 * 含有无法访问的条目的
 */
unreachable: number
}
/**
 * `library.works` 的查询。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "LibraryWorksQuery".
 */
export interface LibraryWorksQuery {
/**
 * 内容类型
 */
content_kind?: (ContentKind | null)
/**
 * 不归并为作品，每个条目各成一项
 */
flat?: boolean
/**
 * 最多返回几项（1～1000）
 */
limit?: number
/**
 * 跳过前几项
 */
offset?: number
/**
 * 反向排序。默认方向：时间从新到旧，文字按字典序
 */
reverse?: boolean
/**
 * 排序依据
 */
sort?: (WorkSort & string)
/**
 * 只要含有这种状态的条目的作品；`complete` 表示全部条目都完整
 */
status?: (ItemStatus | null)
/**
 * 作品标题、条目标题或 UP 主包含的文字，不区分大小写
 */
text?: (string | null)
}
/**
 * `library.lookup` 的一项。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "LookupEntry".
 */
export interface LookupEntry {
/**
 * 库中的条目（没有时为 `None`）
 */
item_id?: (MediaItemId | null)
/**
 * 稿件级的键（`bili:ugc:{aid}`）：库中已完整下载的分P数（"已下载 3/5 个分P"，草案 03 §6.3）
 */
parts_complete?: (number | null)
/**
 * 查询的来源键
 */
source_key: string
/**
 * 汇总状态（没有条目时为 `None`）
 */
status?: (ItemStatus | null)
/**
 * 各变体的摘要（不含文件列表）
 */
variants: VariantSummary[]
}
/**
 * 变体摘要。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "VariantSummary".
 */
export interface VariantSummary {
/**
 * profile
 */
profile: VariantProfile
/**
 * 汇总状态
 */
status: ItemStatus
/**
 * 变体 ID
 */
variant_id: number
}
/**
 * 设置页显示的内容。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "McpStatus".
 */
export interface McpStatus {
/**
 * 打不开的原因；端口被占用时 `context.reason` 是 `port_in_use`
 */
error?: (CoreError | null)
/**
 * 直接连接的配置，令牌用圆点代替；没有运行时为空
 */
http_config?: (string | null)
/**
 * 正在运行的端口
 */
port?: (number | null)
state: McpState
/**
 * 由客户端启动 `bili23 mcp` 的配置，不含令牌
 */
stdio_config?: (string | null)
/**
 * 没有 `stdio_config` 的原因
 */
stdio_problem?: (McpProgramProblem | null)
}
/**
 * `library.media_info` 的一项：读到了信息，或者说明为什么读不到。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "MediaInfoEntry".
 */
export interface MediaInfoEntry {
/**
 * 读不到的原因（文件不在、没有 ffprobe……）
 */
error?: (CoreError | null)
/**
 * 文件
 */
file_id: number
/**
 * 媒体信息
 */
info?: (MediaInfo | null)
}
/**
 * 一个主文件的媒体信息（`library.media_info`），由 ffprobe 读出。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "MediaInfo".
 */
export interface MediaInfo {
/**
 * 音频流
 */
audio?: AudioTrack[]
/**
 * 总码率（bit/s），未知时为 0
 */
bit_rate?: number
/**
 * 章节数
 */
chapters?: number
/**
 * 文件可能损坏：读不出内容，或者内容比标明的时长短很多
 */
damaged?: boolean
/**
 * 时长（毫秒），未知时为 0
 */
duration_ms?: number
/**
 * 容器（ffprobe 的名字）
 */
format?: string
/**
 * 内嵌封面
 */
has_cover?: boolean
/**
 * 文件里记的来源键（3.x 的产物才有）
 */
source_key?: (string | null)
/**
 * 内嵌字幕
 */
subtitles?: SubtitleTrackInfo[]
/**
 * 视频流
 */
video?: VideoTrack[]
}
/**
 * 媒体信息中的音频流。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "AudioTrack".
 */
export interface AudioTrack {
/**
 * 杜比全景声
 */
atmos: boolean
/**
 * 码率（bit/s），未知时为 0
 */
bit_rate: number
/**
 * 声道数
 */
channels: number
/**
 * 编码（`aac`、`flac`、`eac3`、`mp3`……）
 */
codec: string
/**
 * 语言，未知时为空
 */
language: string
/**
 * 采样率
 */
sample_rate: number
/**
 * 标题，没有时为空
 */
title: string
}
/**
 * 内嵌的字幕（含弹幕轨）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "SubtitleTrackInfo".
 */
export interface SubtitleTrackInfo {
/**
 * 格式（`ass`、`subrip`……）
 */
codec: string
/**
 * 语言，未知时为空
 */
language: string
/**
 * 标题，没有时为空
 */
title: string
}
/**
 * 媒体信息中的视频流。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "VideoTrack".
 */
export interface VideoTrack {
/**
 * 位深，未知时为 0
 */
bit_depth: number
/**
 * 码率（bit/s），未知时为 0
 */
bit_rate: number
/**
 * 编码（ffprobe 的名字：`h264`、`hevc`、`av1`……）
 */
codec: string
/**
 * 动态范围
 */
dynamic_range: DynamicRange
/**
 * 帧率，未知时为 0
 */
frame_rate: number
/**
 * 高
 */
height: number
/**
 * 编码档次（`High`、`Main 10`……），未知时为空
 */
profile: string
/**
 * 宽
 */
width: number
}
/**
 * `naming.preview` 的结果。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "NamingPreview".
 */
export interface NamingPreview {
/**
 * 对模板本身的诊断（含"这个上下文没有这个变量"的警告）
 */
diagnostics: Diagnostic[]
/**
 * 各样本的渲染结果；模板有错误时为空
 */
samples: SamplePreview[]
/**
 * 模板的规范文本
 */
text: string
/**
 * 能不能保存（没有错误级的诊断）
 */
valid: boolean
}
/**
 * 一个样本的渲染结果。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "SamplePreview".
 */
export interface SamplePreview {
/**
 * 样本所属的命名上下文
 */
context: NamingContext
/**
 * 诊断
 */
diagnostics: Diagnostic[]
/**
 * 被省略的可选段、可选目录层
 */
dropped: DropTrace[]
/**
 * 这个样本去掉了"有时才有"的变量（用来看可选段、可选目录层省略后的样子）
 */
minimal: boolean
/**
 * 路径段（最后一段是文件基名，不含扩展名）
 */
segments: string[]
/**
 * 变量的渲染过程
 */
vars: VarTrace[]
}
/**
 * 被丢弃的可选段、可选目录层或 FirstOf 分支。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "DropTrace".
 */
export interface DropTrace {
/**
 * 因为哪些变量为空
 */
because: string[]
/**
 * AST 位置
 */
path: number[]
}
/**
 * 一个变量片段的渲染过程。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "VarTrace".
 */
export interface VarTrace {
/**
 * 格式化之后、清洗之前
 */
formatted?: (string | null)
/**
 * 变量名
 */
name: string
/**
 * 清洗之后
 */
output?: (string | null)
/**
 * AST 位置
 */
path: number[]
/**
 * 原始值
 */
raw?: (Value | null)
/**
 * 被清洗替换的字符位置（按字符计）
 */
replaced: number[]
}
/**
 * `parse.node_detail` 的结果。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "NodeDetail".
 */
export interface NodeDetail {
/**
 * 条目引用的元数据快照（没有时为 `null`）
 */
meta?: {
[k: string]: unknown | undefined
}
node: NodeView
}
/**
 * 快照中的一个节点。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "NodeView".
 */
export interface NodeView {
/**
 * 深度（根分组为 0）
 */
depth: number
/**
 * 条目内容（分组节点为 `None`）
 */
item?: (ItemView | null)
/**
 * 分组下的条目数（条目节点为 0）
 */
item_count: number
/**
 * 种类
 */
kind: NodeKind
/**
 * 节点 ID
 */
node_id: NodeId
/**
 * 父节点（来源的根分组没有父节点）
 */
parent_id?: (NodeId | null)
/**
 * 所属来源
 */
source_id: SourceId
/**
 * 标题
 */
title: string
}
/**
 * 条目节点的内容。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ItemView".
 */
export interface ItemView {
/**
 * 当前账号能不能下载（登录状态变化时以 `parse.nodes_updated` 通知）
 */
access: ItemAccess
/**
 * aid
 */
aid: number
/**
 * 按单个视频下载
 */
as_single_video: boolean
/**
 * 可用性（由角标推出，原始角标见 `badge`）
 */
availability: Availability
/**
 * 角标原文（只用于展示）
 */
badge: string
/**
 * bvid
 */
bvid: string
/**
 * cid
 */
cid: number
/**
 * 所属合集的 `season_id`（UP 主空间的条目，有意差异 D18；未知时为 0）
 */
collection_id?: number
/**
 * 内容类型
 */
content: ContentKind
/**
 * 封面地址
 */
cover: string
/**
 * 同一会话中另一个来源也有这个条目（建任务时去重，草案 01 §3.3）
 */
duplicate_in_session: boolean
/**
 * 时长（秒）
 */
duration: number
/**
 * 番剧 / 课堂的 `ep_id`
 */
ep_id: number
/**
 * 集号（番剧、课堂的正片）
 */
episode_number: number
/**
 * 剧情 / 副标题
 */
episode_plot: string
/**
 * 收藏夹中的多P稿件
 */
fav_multi_part: boolean
/**
 * 收藏 / 加入时间
 */
favtime: number
/**
 * 由接口字段得出的标记（预告、试看、合作、充电专属）；一个条目可以有多个，角标只有一个
 */
flags?: ItemFlags
/**
 * 属于合集
 */
in_collection: boolean
/**
 * 会员购课程的定位信息
 */
lesson?: (LessonIds | null)
/**
 * 库内状态；不在库中、或宿主没有启用条目状态时省略（P5 新增）
 */
library_state?: (ItemLibraryState | null)
/**
 * 引用的元数据快照（`ParsedSource::metas` 的下标）
 */
meta?: (number | null)
/**
 * 来源内的全局序号，从 1 开始，跨页、跨章节都不重置（W7-4）
 */
order: number
/**
 * 所在页码
 */
page: number
/**
 * 稿件的分P总数（只有收藏夹条目可知，0 表示未知）
 */
page_count: number
/**
 * 分P号
 */
part_number: number
/**
 * 发布时间
 */
pubtime: number
/**
 * 形态（2.x 有的条目不标形态，例如合集中的稿件）
 */
shape?: (Shape | null)
/**
 * 音频 sid
 */
sid: number
/**
 * 来源类型（直接解析的稿件为 `None`）
 */
source?: (SourceKind | null)
/**
 * 业务身份（与媒体库共用）
 */
source_key?: (SourceKey | null)
/**
 * 没有结束的任务；没有、或宿主没有启用条目状态时省略（P5 新增）
 */
task_state?: (ItemTaskState | null)
/**
 * 标题
 */
title: string
/**
 * 层级标题（`collection_title`、`section_title`、`season_title` 等，与命名变量对应）
 */
titles: {
[k: string]: string | undefined
}
/**
 * 缺少 cid 等信息，需要二次解析（草案 01 §3.4）
 */
unresolved: boolean
/**
 * 条目级 UP 主
 */
uploader?: (Uploader | null)
/**
 * 条目地址
 */
url: string
/**
 * 观看时间
 */
viewtime: number
}
/**
 * 条目的库内状态（草案 03 §6.3）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ItemLibraryState".
 */
export interface ItemLibraryState {
/**
 * 还没有展开的稿件：已完整下载的分P数
 */
parts_complete?: (number | null)
/**
 * 汇总状态。还没有展开的稿件由它的分P得出：分P总数已知且都已下载为 `complete`，否则为 `partial`
 */
status: ItemStatus
/**
 * 已有文件的画质代码
 */
video_quality?: (string | null)
}
/**
 * 条目对应的没有结束的任务。还没有展开的稿件有多个分P任务时，取进行中的那个。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "ItemTaskState".
 */
export interface ItemTaskState {
/**
 * 状态
 */
state: TaskState
/**
 * 任务 ID
 */
task_id: TaskId
}
/**
 * 条目级的 UP 主（歌单等每条作者不同的来源，R1）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "Uploader".
 */
export interface Uploader {
/**
 * 名称
 */
name: string
/**
 * uid（未知时为 0）
 */
uid: number
}
/**
 * `naming.preview`（真实条目）：一个节点会用哪条规则、存成什么路径。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "NodeNaming".
 */
export interface NodeNaming {
/**
 * 命名上下文
 */
context: NamingContext
/**
 * 节点
 */
node_id: NodeId
/**
 * 为什么是这个上下文
 */
reason: DispatchReason
/**
 * 用的规则
 */
rule_id: string
/**
 * 规则的显示名（内置规则与 ID 相同）
 */
rule_name: string
/**
 * 相对输出目录的路径段；选定码流后才有值的变量显示为占位符 `{变量名}`
 */
segments: string[]
}
/**
 * 快照的区间（半开区间 `[start, end)`），虚拟列表按需取数用。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "NodeRange".
 */
export interface NodeRange {
end: number
start: number
}
/**
 * 一条通知（`notice` 事件的负载，也是 `notice.pending` 的条目）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "Notice".
 */
export interface Notice {
/**
 * 最近一次发生的时间（UTC 毫秒）
 */
at_ms: number
/**
 * 代码
 */
code: ErrorCode
/**
 * 结构化参数（脱敏规则与 `CoreError.context` 相同）
 */
context?: {
[k: string]: unknown | undefined
}
/**
 * 发生的次数
 */
count: number
/**
 * 同类通知的键：收件箱中已有同键的通知时合并成一条，累加 `count`
 */
group_key?: (string | null)
/**
 * ID；同类通知合并时不变
 */
notice_id: NoticeId
/**
 * 作用域
 */
scope?: Scope
/**
 * 级别
 */
severity: NoticeSeverity
/**
 * 保留在收件箱中，直到用户关闭或原因消除；为假时是瞬时提示，不进收件箱
 */
sticky: boolean
}
/**
 * 事件的作用域；订阅时可以按它过滤（例如 GUI 的一个标签页只订阅自己的 `session_id`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "Scope".
 */
export interface Scope {
/**
 * 登录尝试
 */
login_id?: (LoginId | null)
/**
 * 长操作
 */
operation_id?: (OperationId | null)
/**
 * 解析会话
 */
session_id?: (SessionId | null)
/**
 * 任务
 */
task_id?: (TaskId | null)
}
/**
 * 四个根目录（`App::paths`，ADR-002）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "PathsView".
 */
export interface PathsView {
/**
 * 缓存目录
 */
cache: string
/**
 * 配置目录
 */
config: string
/**
 * 数据目录（任务库、媒体库、引擎持有者锁）
 */
data: string
/**
 * 日志目录
 */
logs: string
/**
 * 来源：`system`（系统目录）、`portable`（Windows 便携模式）、`override`（`--data-dir` 或 `BILI23_DATA_DIR`）
 */
mode: string
}
/**
 * 扫码登录的开始（`login.qr.start`）。二维码图片由前端用 `url` 渲染。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "QrStart".
 */
export interface QrStart {
/**
 * 登录尝试 ID（事件的 `scope.login_id`）
 */
login_id: LoginId
/**
 * 二维码内容
 */
url: string
}
/**
 * `library.refresh` 的结果（`operation.finished` 的 `result`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "RefreshReport".
 */
export interface RefreshReport {
/**
 * 用户取消。已经完成的保留
 */
cancelled: boolean
/**
 * 没有成功的条目数
 */
failed: number
/**
 * 没能写入的 NFO 与 JSON（最多列出 200 个；`context.path` 是完整路径）
 */
files_failed: CoreError[]
/**
 * 跳过的 NFO 与 JSON：被改过，或者不是本程序写的（完整路径，最多列出 200 个）
 */
files_skipped: string[]
/**
 * 内容有变化、已经重写的 NFO 与 JSON 文件数
 */
files_written: number
/**
 * 没有成功的条目（最多列出 200 个）
 */
problems: RefreshProblem[]
/**
 * 已更新的条目数
 */
refreshed: number
/**
 * 提前停下的原因：触发风控、连不上网络、磁盘已满。已经完成的保留
 */
stopped?: (CoreError | null)
/**
 * 范围内的条目数
 */
total: number
}
/**
 * 刷新元数据时没有成功的一个条目：原有的信息保持不变。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "RefreshProblem".
 */
export interface RefreshProblem {
/**
 * 原因：稿件已失效（`RES_NOT_FOUND`）、不支持刷新（`PARSE_UNSUPPORTED`）、需要登录……
 */
error: CoreError
/**
 * 条目
 */
item_id: MediaItemId
/**
 * 标题
 */
title: string
}
/**
 * 重定位的抽样验证报告（草案 03 §5.3）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "RelocateReport".
 */
export interface RelocateReport {
/**
 * 在新路径下找到且大小、快速哈希一致的数量
 */
matched: number
/**
 * 不一致的相对路径（最多 20 条）
 */
mismatches: string[]
/**
 * 新路径
 */
new_path: string
/**
 * 是否达到阈值（默认 90%）
 */
passed: boolean
/**
 * 根目录
 */
root_id: number
/**
 * 抽样数
 */
sampled: number
}
/**
 * 移除之前的统计（`library.remove_preview`）：让用户在确认之前看到会涉及多少内容。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "RemovePreview".
 */
export interface RemovePreview {
/**
 * 只属于这些条目的文件数（连同文件一起移除时会处理的）
 */
files: number
/**
 * 其中没有发现问题的文件数（按最近一次检查）
 */
files_intact: number
/**
 * 条目数
 */
items: number
/**
 * 涉及的作品数
 */
works: number
}
/**
 * `library.remove_records` 的结果。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "RemoveReport".
 */
export interface RemoveReport {
/**
 * 删除（或移入回收站）的文件
 */
deleted_files: string[]
/**
 * 没有移除的条目与原因：所在的文件夹没有接入、文件与登记时不一致、删除文件失败（记录都保留），
 * 或者条目已经不在库中
 */
failed: [MediaItemId, CoreError][]
/**
 * 因为还被其他条目或组使用而保留的共享文件
 */
kept_shared: string[]
/**
 * 删除了记录的条目
 */
removed: MediaItemId[]
}
/**
 * 根目录。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "RootView".
 */
export interface RootView {
/**
 * 其下登记的文件数
 */
file_count: number
/**
 * 用户给的名字
 */
label?: (string | null)
/**
 * 上次确认可达的时间（Unix 毫秒）
 */
last_reachable_at_ms?: (number | null)
/**
 * 文件夹不能访问，但它所在的磁盘接在别的位置（换了盘符）：文件夹现在的路径，可以直接用来重新指定位置
 */
moved_to?: (string | null)
/**
 * 当前路径
 */
path: string
/**
 * 之前用过的路径（可以撤销）
 */
path_history: string[]
/**
 * 上次检查时能不能访问；还没有检查过时为空
 */
reachable?: (boolean | null)
/**
 * 根目录 ID
 */
root_id: number
}
/**
 * `naming.rules.list`：规则库与绑定。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "RuleBook".
 */
export interface RuleBook {
/**
 * 每个命名上下文下载时用的规则 ID（没有另外设置的是 `builtin.<上下文>`）
 */
bindings: {
[k: string]: string | undefined
}
/**
 * 自定义规则在前（按建立顺序），内置规则在后
 */
rules: RuleView[]
}
/**
 * 一条规则及其文本形式。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "RuleView".
 */
export interface RuleView {
/**
 * 内置规则（只读）
 */
builtin: boolean
/**
 * 规则
 */
rule: NamingRule
/**
 * 模板的规范文本
 */
text: string
}
/**
 * 一条命名规则。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "NamingRule".
 */
export interface NamingRule {
/**
 * 编写时依据的变量目录版本
 */
catalog_version: number
/**
 * 规则 ID（规则库内唯一）
 */
id: string
/**
 * 显示名
 */
name: string
/**
 * 规则选项
 */
options?: RuleOptions
/**
 * AST 的 schema 版本
 */
schema_version: number
/**
 * 模板
 */
template: Template
}
/**
 * 规则选项（草案 02 §4.2"编号策略"）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "RuleOptions".
 */
export interface RuleOptions {
/**
 * 变量 `number` 指向哪一个序号变量
 */
number?: (NumberAlias & string)
}
/**
 * `naming.rules.save` 的参数。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "RuleDraft".
 */
export interface RuleDraft {
/**
 * 修改已有的规则时给出；新建时不给
 */
id?: (string | null)
/**
 * 显示名
 */
name: string
/**
 * 规则选项
 */
options?: RuleOptions
/**
 * 模板
 */
template: Template
}
/**
 * 选择表达式展开的结果（`selection.resolve`，草案 01 §6）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "SelectionResult".
 */
export interface SelectionResult {
/**
 * 用到了媒体库相关的子句，但媒体库还不可用（P3 之前 `not-in-library` 不过滤任何条目）
 */
library_unavailable: boolean
/**
 * 表达式要求"全部"，但这些来源还有未加载的页：建任务前要先加载完（#489）
 */
needs_loading: SourceId[]
/**
 * 选中的条目节点（按快照中的顺序）
 */
node_ids: NodeId[]
/**
 * 选中但尚未展开的条目：建任务前要先二次解析（草案 01 §3.4）
 */
unresolved: NodeId[]
}
/**
 * 会话快照（`parse.session_snapshot`；ADR-006"先取快照，再接增量"）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "SessionSnapshot".
 */
export interface SessionSnapshot {
/**
 * 是否休眠
 */
dormant: boolean
/**
 * 节点（按投影与区间）
 */
nodes: NodeView[]
/**
 * 本次返回的区间起点
 */
range_start: number
/**
 * 取快照时的事件序号；订阅时传入它，之后只会收到比它新的事件
 */
seq: number
/**
 * 会话 ID
 */
session_id: SessionId
/**
 * 各来源
 */
sources: SourceSummary[]
/**
 * 标题
 */
title: string
/**
 * 投影后的节点总数（用于虚拟列表）
 */
total_nodes: number
}
/**
 * 来源的摘要。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "SourceSummary".
 */
export interface SourceSummary {
/**
 * 来源类别（2.x 的键，例如 `USER_UPLOADS`）
 */
category: string
/**
 * 失败的原因
 */
error?: (CoreError | null)
/**
 * 是否已加载全部页
 */
exhausted: boolean
/**
 * 用户输入的原始链接
 */
input: string
/**
 * 互动视频的探查情况；其他来源省略
 */
interactive?: (InteractiveState | null)
/**
 * 已加载的条目数
 */
item_count: number
/**
 * 链接类型（识别失败时为 `None`）
 */
link_kind?: (LinkKind | null)
/**
 * 已加载的页码
 */
loaded_pages: number[]
/**
 * 每页条数（分页的来源）
 */
page_size?: (number | null)
/**
 * 解析中经过的跳转
 */
redirects: string[]
/**
 * 正在按哪个关键词搜索这个来源的全部内容（空串为没有搜索）；接口不支持搜索的来源为 `None`。
 * 换关键词用 `parse.search_url`
 */
search_keyword?: (string | null)
/**
 * 来源 ID
 */
source_id: SourceId
/**
 * 状态
 */
state: SourceState
/**
 * 建议勾选的条目（草案 01 §6：目标定位结果 + 默认策略），由前端在加载完成时应用
 */
suggested: NodeId[]
/**
 * 目标定位
 */
target: TargetState
/**
 * 标题
 */
title: string
/**
 * 条目总数（接口提供时）
 */
total_items?: (number | null)
/**
 * 来源的 UP 主（投稿、番剧等由来源的元数据给出；条目自己带有 UP 主时以条目的为准）
 */
uploader?: (string | null)
/**
 * 展开短链、活动页后的链接
 */
url: string
}
/**
 * 互动视频来源的探查情况。刷新界面、恢复会话之后也能看出来源需要探查。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "InteractiveState".
 */
export interface InteractiveState {
/**
 * 剧情图根分组的节点 ID，探查时传入
 */
node_id: NodeId
/**
 * 正在进行的探查，可以取消
 */
operation_id?: (OperationId | null)
/**
 * 状态
 */
status: ExploreStatus
}
/**
 * 会话的摘要（`parse.list_sessions`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "SessionSummary".
 */
export interface SessionSummary {
/**
 * 是否休眠
 */
dormant: boolean
/**
 * 条目数
 */
item_count: number
/**
 * 当前的事件序号
 */
seq: number
/**
 * 会话 ID
 */
session_id: SessionId
/**
 * 来源数
 */
source_count: number
/**
 * 标题
 */
title: string
}
/**
 * 短信已发送（`login.sms.send`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "SmsSent".
 */
export interface SmsSent {
/**
 * 多少秒后可以重发（2.x 写死 60 秒）
 */
resend_after_secs: number
/**
 * 登录时回传
 */
sms_ticket: string
}
/**
 * `media.stream_options` 中一个节点的结果（P3 清单 Q4）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "StreamOptions".
 */
export interface StreamOptions {
/**
 * 失败原因
 */
error?: (CoreError | null)
/**
 * 按当前配置的偏好自动选流时的预计大小（字节）：流给出 `size` 时用它，否则按码率 × 时长估算；无法估算时为 `None`
 */
estimated_bytes?: (number | null)
/**
 * 可选流；取流失败或节点不能取流时为 `None`
 */
info?: (StreamInfo | null)
/**
 * 节点
 */
node_id: NodeId
}
/**
 * 一个条目的可选流。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "StreamInfo".
 */
export interface StreamInfo {
/**
 * 响应中给出的音频流
 */
audio: AudioStream[]
/**
 * 可选音质，按 2.x 的优先顺序：Hi-Res、杜比、192K、132K、64K（2.x `audio_quality_choice_data` 去掉"自动"）
 */
audio_qualities: AudioQualityOption[]
/**
 * 投稿接口声明的画质与编码，从高到低；其他接口为空（2.x `declared_quality_map`）
 */
declared: DeclaredQuality[]
/**
 * 媒体形式
 */
form: MediaForm
/**
 * 只能试看（接口的 `is_preview`）
 */
preview_only: boolean
/**
 * 取流对象（来源条目）
 */
target: StreamTarget
/**
 * 时长（毫秒；接口给出时）
 */
timelength_ms: number
/**
 * 响应中给出的视频流（同一画质、编码只保留一条）
 */
video: VideoStream[]
/**
 * 可选画质，从高到低（2.x `video_quality_choice_data` 去掉"自动"）
 */
video_qualities: VideoQualityOption[]
}
/**
 * 一条音频流。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "AudioStream".
 */
export interface AudioStream {
/**
 * 带宽（bit/s）
 */
bandwidth: number
/**
 * 码表中的音频编码
 */
codec?: (AudioCodec | null)
/**
 * RFC 6381 编码串（例如 `mp4a.40.2`）
 */
codecs: string
/**
 * 杜比全景声
 */
dolby: boolean
/**
 * 音质 `id`（杜比全景声统一为 30250，Hi-Res 无损为 30251）
 */
id: number
/**
 * Hi-Res 无损
 */
lossless: boolean
/**
 * MIME 类型（m4a 为空）
 */
mime_type: string
/**
 * 码表中的音质
 */
quality?: (AudioQuality | null)
/**
 * 文件大小（接口给出时）
 */
size?: (number | null)
}
/**
 * 一档可选音质。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "AudioQualityOption".
 */
export interface AudioQualityOption {
/**
 * 音频流 `id`（杜比全景声统一为 30250，Hi-Res 无损为 30251，与 2.x 一致）
 */
id: number
/**
 * 码表中的音质（码表中没有的 `id` 为 `None`）
 */
quality?: (AudioQuality | null)
}
/**
 * 投稿接口 `support_formats` 声明的一档画质及其编码（2.x `parse/quality.py:207-249`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "DeclaredQuality".
 */
export interface DeclaredQuality {
/**
 * 声明的编码（`codecid`，按声明顺序去重）
 */
codecids: number[]
/**
 * `qn`
 */
qn: number
}
/**
 * 一条视频流。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "VideoStream".
 */
export interface VideoStream {
/**
 * 带宽（bit/s；MP4 / FLV 为 0）
 */
bandwidth: number
/**
 * 码表中的编码
 */
codec?: (VideoCodec | null)
/**
 * 编码 `codecid`
 */
codecid: number
/**
 * RFC 6381 编码串（例如 `avc1.640032`；MP4 / FLV 为空）
 */
codecs: string
/**
 * 杜比视界（qn 126）
 */
dolby_vision: boolean
/**
 * 帧率原文（例如 `"25"`、`"29.970"`；MP4 / FLV 为空）
 */
frame_rate: string
/**
 * HDR 真彩（qn 125）
 */
hdr: boolean
/**
 * 高（MP4 / FLV 为 0）
 */
height: number
/**
 * MIME 类型（例如 `video/mp4`）
 */
mime_type: string
/**
 * 画质 `qn`
 */
qn: number
/**
 * 码表中的画质
 */
quality?: (VideoQuality | null)
/**
 * 文件大小（接口给出时）
 */
size?: (number | null)
/**
 * 宽（MP4 / FLV 为 0）
 */
width: number
}
/**
 * 一档可选画质。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "VideoQualityOption".
 */
export interface VideoQualityOption {
/**
 * 接口中的 `qn`
 */
qn: number
/**
 * 码表中的画质（码表中没有的 `qn` 为 `None`）
 */
quality?: (VideoQuality | null)
}
/**
 * 条目有哪些字幕（`media.subtitle_options`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "SubtitleOption".
 */
export interface SubtitleOption {
/**
 * 自动生成的字幕
 */
ai: boolean
/**
 * 语言代码（`extras.subtitle_languages` 用它），例如 `zh-CN`、`ai-zh`
 */
language: string
/**
 * 可读名称，例如"中文（简体）"
 */
name: string
}
/**
 * `task.list` 的查询（ADR-006 §2；ledger 第 4、5 行：排序、筛选与分页都在库中完成）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "TaskListQuery".
 */
export interface TaskListQuery {
/**
 * 上一页返回的游标；为空表示第一页
 */
after?: (string | null)
/**
 * 是否降序
 */
descending?: boolean
/**
 * 每页条数（1～1000）
 */
limit?: number
/**
 * 排序键
 */
sort?: (TaskSort & string)
/**
 * 只列出这些状态；为空表示不限
 */
states?: TaskState[]
/**
 * 标题包含的文字（不区分大小写，按字面匹配）
 */
text?: (string | null)
}
/**
 * `task.list` 的一页结果。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "TaskPage".
 */
export interface TaskPage {
/**
 * 本页条目
 */
items: TaskSummary[]
/**
 * 下一页的游标；为空表示没有更多
 */
next?: (string | null)
}
/**
 * 列表中的一个任务。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "TaskSummary".
 */
export interface TaskSummary {
/**
 * 完成时间（Unix 毫秒）
 */
completed_at_ms?: (number | null)
/**
 * 内容类型
 */
content_kind: ContentKind
/**
 * 封面地址（建任务时条目的封面快照；没有封面时省略。P5 起提供）
 */
cover?: (string | null)
/**
 * 创建时间（Unix 毫秒）
 */
created_at_ms: number
/**
 * 已下载字节数
 */
done_bytes: number
/**
 * 时长（秒；未知时省略）
 */
duration?: (number | null)
/**
 * 最终路径（取流后定下，不含扩展名的基名；P4 起提供）
 */
final_path?: (string | null)
/**
 * 任务 ID
 */
id: TaskId
/**
 * 最近一次进入当前状态时的附带信息（与 `TaskTransition::detail` 相同：失败的错误、警告、跳过的原因、
 * 待回答的查重问题；P4 起提供）。取流之后的各状态（下载中、合并中、入库中、完成、完成有警告）带
 * `selected`：实际选中的流（[`crate::stream::SelectedStreams`]）
 */
outcome?: {
[k: string]: unknown | undefined
}
/**
 * 来源键的规范字符串
 */
source_key: string
/**
 * 状态
 */
state: TaskState
/**
 * 标题快照
 */
title: string
/**
 * 总字节数（取流后才知道）
 */
total_bytes?: (number | null)
/**
 * UP 主（建任务时的快照；番剧、课程等没有 UP 主时省略）
 */
uploader?: (string | null)
/**
 * 条目的页面地址（建任务时的快照；用来重新解析、在浏览器中打开）
 */
url?: (string | null)
}
/**
 * 一个任务的进度（`task.progress` 的载荷，按 tick 合并后批量推送）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "TaskProgress".
 */
export interface TaskProgress {
/**
 * 已下载字节数（全部文件之和）
 */
done: number
/**
 * 任务
 */
id: TaskId
/**
 * 最近一个 tick 的速度（字节每秒）
 */
speed_bps: number
/**
 * 总字节数（全部文件之和；还没取到大小的文件不计入）
 */
total: number
}
/**
 * 一批操作中被拒绝的任务（`task.pause/resume/cancel/retry/remove/resolve_conflicts` 的结果）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "TaskRejection".
 */
export interface TaskRejection {
/**
 * 原因（`ARG_INVALID`，`context.state` 为任务当时的状态）
 */
error: CoreError
/**
 * 任务
 */
id: TaskId
}
/**
 * 一次状态迁移（`task.state_changed` 的载荷，可以批量携带多项；ADR-006 §4"不丢、不覆盖"）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "TaskTransition".
 */
export interface TaskTransition {
/**
 * 附带信息：失败时为 `CoreError`，`completed_with_warnings` 时为警告列表，`awaiting_decision` 时为待回答的问题，
 * 自动重试排队时为 `{"auto_retry_in_secs": n, "auto_retry_at_ms": t, "attempt": k}`
 */
detail?: {
[k: string]: unknown | undefined
}
/**
 * 原状态；新建的任务为 `None`
 */
from?: (TaskState | null)
/**
 * 任务
 */
id: TaskId
/**
 * 新状态
 */
to: TaskState
}
/**
 * 检查更新的结果（`system.check_update`，ADR-005 §4）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "UpdateInfo".
 */
export interface UpdateInfo {
/**
 * 当前版本
 */
current_version: string
/**
 * 更新说明（Markdown 原文，按请求的语言）
 */
notes: string
/**
 * 最新版本是预发布版本
 */
prerelease: boolean
/**
 * 服务端要求必须更新
 */
required: boolean
/**
 * 有比当前更新的版本
 */
should_update: boolean
/**
 * 自动检查时命中了用户选择跳过的版本（`update.skipped_version`）：前端不提示
 */
skipped: boolean
/**
 * 标题
 */
title?: (string | null)
/**
 * 下载页地址（由用户自己下载安装，不做自动更新）
 */
url: string
/**
 * 最新版本号
 */
version: string
}
/**
 * 变量目录中的一项（`naming.variables`）。
 * 
 * This interface was referenced by `CoreTypes`'s JSON-Schema
 * via the `definition` "VariableView".
 */
export interface VariableView {
/**
 * 在各命名上下文中的可用性
 */
availability: {
[k: string]: VarAvailability | undefined
}
/**
 * 求值时机
 */
eval_stage: EvalStage
/**
 * 分组
 */
group: VarGroup
/**
 * 变量名
 */
name: string
/**
 * 示例值
 */
sample: Value
/**
 * 类型
 */
type: VarType
}

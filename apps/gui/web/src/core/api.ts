/**
 * core 用例的前端入口：一个函数对应宿主的一个命令（apps/gui/src-tauri/src/commands），按用例分组。
 * 类型全部来自 types.gen.ts（ADR-008：不手写 DTO 类型）。这里不写业务逻辑。
 */
import { call } from "./invoke";
import type {
  LinkKind,
  FolderEntry,
  FollowKind,
  FollowPage,
  AddSourcesResult,
  AppStatus,
  AuthStatus,
  CaptchaStart,
  CheckScope,
  ConfigChange,
  ConfigImport,
  CloseAction,
  ConflictDecision,
  CreateOptions,
  CreateReport,
  DesktopPrefs,
  DesktopStatus,
  DiagnosticsBundle,
  DoctorReport,
  ExpandPolicy,
  GeetestResult,
  ImportResult,
  DedupChoice,
  ItemDetail,
  LegacyInstall,
  LibraryListQuery,
  LibraryPage,
  LibraryWorkDetail,
  LibraryWorksPage,
  LibraryWorksQuery,
  LookupEntry,
  McpStatus,
  MediaItemId,
  MediaInfoEntry,
  WorkSelection,
  NamingContext,
  NamingPreview,
  NodeDetail,
  NodeId,
  NodeNaming,
  Notice,
  NoticeId,
  NodeRange,
  OperationId,
  PathsView,
  Projection,
  QrStart,
  RelocateReport,
  RemoveFiles,
  RemovePreview,
  RemoveReport,
  RevealOutcome,
  RevealTarget,
  RootView,
  RuleBook,
  RuleDraft,
  RuleOptions,
  RuleView,
  SelectionResult,
  SessionId,
  SessionSnapshot,
  SessionSummary,
  SmsSent,
  SourceId,
  StreamOptions,
  SubtitleOption,
  StreamPreference,
  TaskListQuery,
  TaskPage,
  TaskRejection,
  TaskState,
  TaskSummary,
  Template,
  UpdateInfo,
  VariableView,
  VersionInfo,
} from "./types.gen";

/** 任务 ID（`tsk_…`）。 */
export type TaskId = string;
/** 登录尝试 ID（`lgn_…`）。 */
export type LoginId = string;

export const system = {
  status: () => call<AppStatus>("app_status"),
  /** 任务服务启动失败后重试（取引擎锁） */
  startTaskService: () => call<AppStatus>("task_service_start"),
  version: () => call<VersionInfo>("system_version"),
  paths: () => call<PathsView>("system_paths"),
  /** 用系统的文件管理器打开默认保存位置、日志目录或配置目录 */
  openFolder: (folder: "downloads" | "logs" | "config") => call<void>("open_folder", { folder }),
  checkUpdate: (manual: boolean) => call<UpdateInfo>("system_check_update", { manual }),
  doctor: (offline: boolean) => call<DoctorReport>("system_doctor", { offline }),
  /** 导出脱敏诊断包（zip） */
  doctorBundle: (path: string) => call<DiagnosticsBundle>("system_doctor_bundle", { path }),
  /** 把文本画成二维码 SVG（扫码登录） */
  qrSvg: (text: string) => call<string>("qr_svg", { text }),
  /** 已安装的旧版（macOS、Linux） */
  legacyInstall: () => call<LegacyInstall | null>("system_legacy_install"),
  /** 把旧版移到废纸篓（macOS） */
  legacyTrash: () => call<void>("system_legacy_trash"),
};

/** 桌面行为：托盘、窗口、通知 */
export const desktop = {
  status: () => call<DesktopStatus>("desktop_status"),
  apply: (prefs: DesktopPrefs, dark: boolean) => call<void>("desktop_apply", { prefs, dark }),
  /** 关闭窗口的对话框里的选择 */
  close: (action: CloseAction) => call<void>("desktop_close", { action }),
};

/** 识别剪贴板中的链接：内容只在宿主里判断，前端只拿到链接 */
export const clipboard = {
  /** 内容变了、并且是要解析的链接时返回它；同一份内容只返回一次 */
  takeLink: () => call<string | null>("clipboard_take_link"),
  /** 把当前内容记为已看过（在本程序里复制的内容不算新链接） */
  markSeen: () => call<void>("clipboard_mark_seen"),
};

/** 通知收件箱 */
export const notice = {
  pending: () => call<Notice[]>("notice_pending"),
  dismiss: (notice_ids: NoticeId[]) => call<void>("notice_dismiss", { notice_ids }),
};

export const uiPrefs = {
  load: () => call<Record<string, unknown> | null>("ui_prefs_load"),
  save: (prefs: Record<string, unknown>) => call<void>("ui_prefs_save", { prefs_value: prefs }),
};

export const config = {
  get: <T = unknown>(key?: string) => call<T>("config_get", { key: key ?? null }),
  set: (key: string, value: unknown) => call<ConfigChange>("config_set", { key, value }),
  reset: (key?: string) => call<ConfigChange>("config_reset", { key: key ?? null }),
  schema: () => call<Record<string, unknown>>("config_schema"),
  /** 导出为 TOML 文件（不含凭据） */
  export: (path: string) => call<void>("config_export", { path }),
  /** 用导出的 TOML 文本替换现有配置（core 先迁移、校验并备份） */
  import: (text: string) => call<ConfigImport>("config_import", { text }),
  /** 凭据库里有没有代理密码 */
  proxyPasswordSaved: () => call<boolean>("proxy_password_saved"),
  /** 存进系统凭据库；null 表示清除 */
  setProxyPassword: (password: string | null) => call<void>("proxy_password_set", { password }),
};

/** AI 助手（MCP，ADR-010）；开关与端口用 `config.set`。令牌只由宿主写进剪贴板，这里拿不到 */
export const mcp = {
  status: () => call<McpStatus>("mcp_status"),
  /** 端点上次没有打开成功时再试一次 */
  retry: () => call<McpStatus>("mcp_retry"),
  /** 换一个新的令牌，旧的立即失效 */
  resetToken: () => call<void>("mcp_reset_token"),
  copy: (what: "stdio" | "http" | "token") => call<void>("mcp_copy", { what }),
};

/** 命名规则（草案 02 §10）：校验、预览、转换都在 core */
export const naming = {
  variables: () => call<VariableView[]>("naming_variables"),
  rules: () => call<RuleBook>("naming_rules"),
  saveRule: (draft: RuleDraft) => call<RuleView>("naming_rule_save", { draft }),
  deleteRule: (rule_id: string) => call<RuleBook>("naming_rule_delete", { rule_id }),
  /** `rule_id` 为 null 时改回内置规则 */
  bind: (context: NamingContext, rule_id: string | null) => call<RuleBook>("naming_bind", { context, rule_id }),
  parseText: (text: string) => call<Template>("naming_parse_text", { text }),
  importV2: (text: string) => call<ImportResult>("naming_import_v2", { text }),
  /** 用示例值预览，兼做校验 */
  preview: (template: Template, options: RuleOptions, contexts: NamingContext[]) =>
    call<NamingPreview>("naming_preview", { template, options, contexts }),
  /** 用真实条目预览；`rule_id` 为 null 时按各自的类型取规则 */
  previewNodes: (session_id: SessionId, node_ids: NodeId[], rule_id: string | null) =>
    call<NodeNaming[]>("naming_preview_nodes", { session_id, node_ids, rule_id }),
};

/** 登录账号自己的数据（只读本人，ADR-000 R6） */
export const account = {
  /** 自己的收藏夹，以及订阅的收藏夹、合集 */
  folders: () => call<FolderEntry[]>("account_folders"),
  /** 自己的追番、追剧，按页取（从 1 开始） */
  follows: (kind: FollowKind, page: number) => call<FollowPage>("account_follows", { kind, page }),
};

export const login = {
  status: () => call<AuthStatus>("login_status"),
  qrStart: () => call<QrStart>("login_qr_start"),
  qrCancel: (login_id: LoginId) => call<void>("login_qr_cancel", { login_id }),
  captchaStart: () => call<CaptchaStart>("login_captcha_start"),
  smsSend: (login_id: LoginId, cid: number, tel: string, geetest: GeetestResult) =>
    call<SmsSent>("login_sms_send", { login_id, cid, tel, geetest }),
  smsVerify: (login_id: LoginId, cid: number, tel: string, code: string, sms_ticket: string) =>
    call<AuthStatus>("login_sms_verify", { login_id, cid, tel, code, sms_ticket }),
  cookieImport: (text: string) => call<AuthStatus>("login_cookie_import", { text }),
  logout: () => call<void>("logout"),
};

export const parse = {
  openSession: (title: string | null, policy: ExpandPolicy) =>
    call<SessionId>("parse_open_session", { title, policy }),
  closeSession: (session_id: SessionId) => call<void>("parse_close_session", { session_id }),
  listSessions: () => call<SessionSummary[]>("parse_list_sessions"),
  cancelOperation: (operation_id: OperationId) => call<boolean>("parse_cancel_operation", { operation_id }),
  addSources: (session_id: SessionId, inputs: string[]) =>
    call<AddSourcesResult>("parse_add_sources", { session_id, inputs }),
  /** 在来源的全部内容中搜索用的链接 */
  searchUrl: (link_kind: LinkKind, url: string, keyword: string) => call<string>("parse_search_url", { link_kind, url, keyword }),
  /** 从文字中找出链接与编号 */
  findLinks: (text: string) => call<string[]>("parse_find_links", { text }),
  loadPage: (session_id: SessionId, source_id: SourceId, page: number) =>
    call<OperationId>("parse_load_page", { session_id, source_id, page }),
  loadMore: (session_id: SessionId, source_id: SourceId) =>
    call<OperationId>("parse_load_more", { session_id, source_id }),
  loadRange: (session_id: SessionId, source_id: SourceId, from: number, to: number) =>
    call<OperationId>("parse_load_range", { session_id, source_id, from, to }),
  loadAll: (session_id: SessionId, source_id: SourceId, cap: number) =>
    call<OperationId>("parse_load_all", { session_id, source_id, cap }),
  refresh: (session_id: SessionId, source_id: SourceId | null) =>
    call<OperationId>("parse_refresh", { session_id, source_id }),
  makeDormant: (session_id: SessionId) => call<void>("parse_make_dormant", { session_id }),
  snapshot: (session_id: SessionId, projection: Projection, range: NodeRange | null = null) =>
    call<SessionSnapshot>("parse_session_snapshot", { session_id, projection, range }),
  nodeDetail: (session_id: SessionId, node_id: NodeId) =>
    call<NodeDetail>("parse_node_detail", { session_id, node_id }),
  /** 标签（投稿才有），每次发一个请求 */
  nodeTags: (session_id: SessionId, node_id: NodeId) => call<string[]>("parse_node_tags", { session_id, node_id }),
  resolveNodes: (session_id: SessionId, node_ids: NodeId[]) =>
    call<OperationId>("parse_resolve_nodes", { session_id, node_ids }),
  sourceIds: (session_id: SessionId) => call<SourceId[]>("parse_source_ids", { session_id }),
  exploreInteractive: (session_id: SessionId, node_id: NodeId, budget: number | null = null) =>
    call<OperationId>("parse_explore_interactive", { session_id, node_id, budget }),
};

export const selection = {
  /** 展开表达式，并按需加载“全部”涉及的页、二次解析未展开的条目 */
  prepare: (session_id: SessionId, expr: string, load_cap: number) =>
    call<SelectionResult>("selection_prepare", { session_id, expr, load_cap }),
  /** 只按已加载的节点展开，不发请求 */
  resolve: (session_id: SessionId, expr: string) => call<SelectionResult>("selection_resolve", { session_id, expr }),
};

export const media = {
  streamOptions: (session_id: SessionId, node_ids: NodeId[], force = false) =>
    call<StreamOptions[]>("media_stream_options", { session_id, node_ids, force }),
  streamPreference: () => call<StreamPreference>("media_stream_preference"),
  /** 条目有哪些字幕；条目要先展开 */
  subtitleOptions: (session_id: SessionId, node_id: NodeId) =>
    call<SubtitleOption[]>("media_subtitle_options", { session_id, node_id }),
  /** 封面另存为文件，格式由扩展名决定（jpg、png、webp、avif） */
  saveCover: (url: string, path: string) => call<void>("cover_save", { url, path }),
};

export const task = {
  run: () => call<void>("task_run"),
  create: (session_id: SessionId, node_ids: NodeId[], options: CreateOptions) =>
    call<CreateReport>("task_create", { session_id, node_ids, options }),
  list: (query: Partial<TaskListQuery>) => call<TaskPage>("task_list", { query }),
  get: (id: TaskId) => call<TaskSummary | null>("task_get", { id }),
  counts: () => call<Partial<Record<TaskState, number>>>("task_counts"),
  pause: (ids: TaskId[]) => call<TaskRejection[]>("task_pause", { ids }),
  resume: (ids: TaskId[]) => call<TaskRejection[]>("task_resume", { ids }),
  cancel: (ids: TaskId[]) => call<TaskRejection[]>("task_cancel", { ids }),
  retry: (ids: TaskId[]) => call<TaskRejection[]>("task_retry", { ids }),
  keepStreams: (ids: TaskId[]) => call<TaskRejection[]>("task_keep_streams", { ids }),
  remove: (ids: TaskId[]) => call<TaskRejection[]>("task_remove", { ids }),
  resolveConflicts: (decisions: ConflictDecision[]) => call<TaskRejection[]>("task_resolve_conflicts", { decisions }),
  defaultOutputDir: () => call<string | null>("task_default_output_dir"),
};

export const library = {
  lookup: (source_keys: string[]) => call<LookupEntry[]>("library_lookup", { source_keys }),
  dedupCases: () => call<DedupChoice[]>("library_dedup_cases"),
  item: (id_or_key: string) => call<ItemDetail>("library_item", { id_or_key }),
  list: (query: Partial<LibraryListQuery>) => call<LibraryPage>("library_list", { query }),
  works: (query: Partial<LibraryWorksQuery>) =>
    call<LibraryWorksPage>("library_works", { query }),
  work: (work_id: string) => call<LibraryWorkDetail>("library_work", { work_id }),
  /** 作品或筛选结果中的全部条目 */
  select: (works: WorkSelection) => call<MediaItemId[]>("library_select", { selection: works }),
  /** `work_ids` 中仍然符合条件的作品 */
  stillListed: (query: Partial<LibraryWorksQuery>, work_ids: string[]) => call<string[]>("library_still_listed", { query, work_ids }),
  refresh: (scope: CheckScope) => call<OperationId>("library_refresh", { scope }),
  mediaInfo: (file_ids: number[]) => call<MediaInfoEntry[]>("library_media_info", { file_ids }),
  check: (scope: CheckScope, force = false) => call<OperationId>("library_check", { scope, force }),
  verifyFull: (scope: CheckScope) => call<OperationId>("library_verify_full", { scope }),
  /** 看各文件夹是否接入；变化由事件发出 */
  checkRoots: () => call<void>("library_check_roots"),
  roots: () => call<RootView[]>("library_roots"),
  renameRoot: (root_id: number, label: string | null) => call<void>("library_rename_root", { root_id, label }),
  /** 只能移除没有文件记录的；不碰磁盘上的文件夹 */
  removeRoot: (root_id: number) => call<void>("library_remove_root", { root_id }),
  relocatePreview: (root_id: number, new_path: string) =>
    call<RelocateReport>("library_relocate_preview", { root_id, new_path }),
  relocateCommit: (root_id: number, new_path: string, force = false) =>
    call<void>("library_relocate_commit", { root_id, new_path, force }),
  undoRelocate: (root_id: number) => call<void>("library_undo_relocate", { root_id }),
  findMoved: (scope: CheckScope, search_dir: string) => call<OperationId>("library_find_moved", { scope, search_dir }),
  acceptChanged: (file_ids: number[]) => call<void>("library_accept_changed", { file_ids }),
  /** 移除之前的统计：不碰磁盘 */
  removePreview: (item_ids: MediaItemId[]) => call<RemovePreview>("library_remove_preview", { item_ids }),
  removeRecords: (item_ids: MediaItemId[], files: RemoveFiles) =>
    call<RemoveReport>("library_remove_records", { item_ids, files }),
  reveal: (target: RevealTarget) => call<RevealOutcome>("library_reveal", { target }),
  adopt: (dir: string) => call<OperationId>("library_adopt", { dir }),
};

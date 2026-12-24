/**
 * 解析页的视图模型：会话（标签页）→ 来源 → 分组 → 条目（可带分P）。由 core 的会话快照
 * （`parse.session_snapshot`，树投影，草案 01 §7）换算而来，界面组件只认这里的结构。
 *
 * 库内状态与任务状态由 core 随节点给出（`library_state` / `task_state`），这里只换算成图标与说明；
 * 下载进度变化太快，不经过快照，取自下载任务列表。
 */
import { describeError } from "../core/errors";
import type {
  Availability,
  ExploreStatus,
  ItemAccess, ItemView,
  LinkKind,
  NodeView,
  SessionSnapshot,
  SourceSummary,
  TaskState,
} from "../core/types.gen";
import { VIDEO_QUALITY_LABEL } from "./quality";
import { tr } from "../i18n";

/** 库内状态；queued = 已在下载队列中排队，downloading = 正在下载（带进度） */
export type LibStatus = "none" | "complete" | "missing" | "offline" | "partial" | "queued" | "downloading";
/**
 * 当前账号能不能下载（core 给出）：allowed = 可以；restricted = 角标表明有门槛（大会员、付费、充电、地区等），
 * 仍然可以选，由服务器取流时判定（ADR-000：只取账号本来能播放的内容，不绕过）；invalid = 已失效，不能选。
 */
export type Access = ItemAccess;

export interface ParseItem {
  /** 节点 ID（`nod_…`），建任务、选择表达式都用它 */
  id: string;
  /** 来源内全局连续的序号（草案 01 §1-5） */
  order: number;
  title: string;
  duration: number;
  /** B 站图床上的封面地址 */
  cover?: string;
  /** 在网页端的地址 */
  url?: string;
  access: Access;
  /** 不能下载时的原因（显示在提示里） */
  accessNote?: string;
  /** 要显示的标记：core 给出的条目标记，加上没有对应标记的角标原文（例如"会员""独家"） */
  flags: string[];
  lib: LibStatus;
  libNote?: string;
  /** 媒体库中已有文件的画质（单独显示为一个徽标） */
  quality?: string;
  /** 正在下载时的进度（0～1） */
  progress?: number;
  isTarget?: boolean;
  /** 还没展开（收藏夹里的稿件等），建任务前要二次解析 */
  unresolved?: boolean;
  /** 正在排队或下载的任务 */
  taskId?: string;
  /** 多P视频的分P（树视图里可展开；卡片视图里成为二级分组） */
  parts?: ParseItem[];
  /** 时间（毫秒）：按来源不同是发布时间、收藏时间、观看时间 */
  time?: number;
  /** UP 主或出品方 */
  up?: string;
  /** 所在页码（分页来源；不分页的来源都是 1） */
  page: number;
}

export interface ParseGroup {
  id: string;
  title: string;
  kind: "section" | "season" | "page" | "parts";
  items: ParseItem[];
}

/** 来源的加载状态：partial = 还有未加载的页 */
export type SourceState = "loaded" | "loading" | "partial" | "failed";

export interface ParseSource {
  id: string;
  /** 添加来源时的链接（已去掉分享文案里的其他文字） */
  input: string;
  url: string;
  title: string;
  kindLabel: string;
  linkKind?: LinkKind;
  upName: string;
  cover?: string;
  state: SourceState;
  /** 失败原因（已换成文案） */
  error?: string;
  /** 风控暂停（等待用户重试） */
  paused?: boolean;
  pagesLoaded?: number;
  pagesTotal?: number;
  /** 已加载的页码（升序） */
  loadedPages: number[];
  /** 下一个要加载的页码 */
  nextPage?: number;
  /** 接口支持按关键词搜索全部内容；值是当前的关键词，空串为没有搜索 */
  searchKeyword?: string;
  /** core 建议勾选的条目（目标定位结果 + 默认策略） */
  suggested: string[];
  /** 互动视频剧情分支的读取情况；count 是已找到的节点数 */
  interactive?: { nodeId: string; status: ExploreStatus; operationId?: string; count: number };
  groups: ParseGroup[];
}

export interface ParseSession {
  id: string;
  title: string;
  dormant: boolean;
  sources: ParseSource[];
}

const LINK_KIND_LABEL: Record<LinkKind, string> = {
  video: tr`视频`,
  bangumi: tr`番剧`,
  cheese: tr`课程`,
  lesson: tr`课程`,
  list: tr`合集`,
  favlist: tr`收藏夹`,
  space: tr`个人空间`,
  popular: tr`热门`,
  watch_later: tr`稍后再看`,
  history: tr`历史记录`,
  festival: tr`活动页`,
  b23: tr`短链`,
  audio: tr`音频`,
};

export const kindLabelOf = (k: LinkKind | null | undefined) => (k ? LINK_KIND_LABEL[k] : tr`链接`);

/** 列表视图"时间"列在这个来源里代表什么（2.x 的 dyn_time：发布 / 收藏 / 观看时间） */
export function timeLabelOf(src: { linkKind?: LinkKind }): string {
  if (src.linkKind === "favlist") return tr`收藏时间`;
  if (src.linkKind === "history") return tr`观看时间`;
  if (src.linkKind === "watch_later") return tr`添加时间`;
  return tr`发布时间`;
}

const AVAILABILITY_NOTE: Record<Availability, string | undefined> = {
  available: undefined,
  expired: tr`已失效`,
  needs_login: tr`需要登录`,
  paid_only: tr`付费内容`,
  vip_only: tr`大会员专享`,
  charge_only: tr`充电专属`,
  region_locked: tr`地区限制`,
  unknown: undefined,
};

/** `ItemFlags` 按名字以 ` | ` 连接 */
const FLAG_LABEL: Record<string, string> = { PREVIEW: tr`预告`, TRIAL: tr`试看`, COOPERATION: tr`合作`, CHARGING: tr`充电专属`, UNION: tr`联合投稿` };

function flagLabels(flags: string | undefined, badge: string): string[] {
  const labels = (flags ?? "")
    .split("|")
    .map((x) => FLAG_LABEL[x.trim()])
    // 角标说得更具体时（"部分试看"）以角标为准，不重复显示
    .filter((x) => x && (x === badge || !badge.includes(x)));
  return badge && !labels.includes(badge) ? [...labels, badge] : labels;
}

/** 可以勾选、下载（已失效的不行） */
export const selectable = (it: { access: Access }) => it.access !== "invalid";

export interface Hints {
  /** 进行中任务的进度（0～1，按任务 ID）；状态本身由 core 随节点给出 */
  progress: Map<string, number>;
}

const ACTIVE: TaskState[] = ["downloading", "post_processing", "registering", "resolving"];
const WAITING: TaskState[] = ["queued", "awaiting_decision", "paused"];

/** 节点上的任务状态与库内状态 → 一个图标：有进行中或等待的任务时显示任务，否则显示库内状态 */
function libStatus({ library_state: l, task_state: t }: ItemView, hints: Hints): Pick<ParseItem, "lib" | "libNote" | "quality" | "progress" | "taskId"> {
  if (t && ACTIVE.includes(t.state)) return { lib: "downloading", taskId: t.task_id, progress: hints.progress.get(t.task_id), libNote: tr`正在下载` };
  if (t && WAITING.includes(t.state)) return { lib: "queued", taskId: t.task_id, libNote: t.state === "paused" ? tr`已暂停` : tr`排队中` };
  if (!l) return { lib: "none" };
  const code = l.video_quality;
  const quality = code ? (VIDEO_QUALITY_LABEL[code as keyof typeof VIDEO_QUALITY_LABEL] ?? code).replace(/ .*/, "") : undefined;
  switch (l.status) {
    case "complete":
      return { lib: "complete", libNote: tr`已下载`, quality };
    case "partial":
      return { lib: "partial", libNote: l.parts_complete ? tr`已下载 ${l.parts_complete} 个分P` : tr`部分已下载`, quality };
    case "missing":
      return { lib: "missing", libNote: tr`文件缺失` };
    case "unreachable":
      return { lib: "offline", libNote: tr`磁盘未接入` };
  }
}

function timeOf(n: NodeView, kind: LinkKind | null | undefined): number | undefined {
  const it = n.item;
  if (!it) return undefined;
  const s = kind === "favlist" ? it.favtime : kind === "history" ? it.viewtime : it.pubtime;
  return s > 0 ? s * 1000 : it.pubtime > 0 ? it.pubtime * 1000 : undefined;
}

function itemOf(n: NodeView, src: SourceSummary, targets: Set<string>, hints: Hints): ParseItem {
  const it = n.item!;
  return {
    id: n.node_id,
    order: it.order,
    title: it.title || n.title,
    duration: it.duration,
    cover: it.cover || undefined,
    url: it.url.replace(/^http:/, "https:") || undefined,
    access: it.access,
    accessNote: AVAILABILITY_NOTE[it.availability],
    flags: flagLabels(it.flags, it.badge),
    isTarget: targets.has(n.node_id) || undefined,
    unresolved: it.unresolved || undefined,
    time: timeOf(n, src.link_kind),
    up: it.uploader?.name || src.uploader || undefined,
    page: it.page,
    ...libStatus(it, hints),
  };
}

function sourceState(s: SourceSummary): SourceState {
  switch (s.state) {
    case "pending":
    case "loading":
      return "loading";
    case "failed":
    case "paused":
      return "failed";
    case "loaded":
      return s.exhausted ? "loaded" : "partial";
  }
}

/** 多P稿件：自己的状态按分P汇总 */
function withParts(parent: ParseItem, parts: ParseItem[]): ParseItem {
  const done = parts.filter((p) => p.lib === "complete").length;
  const active = parts.find((p) => p.lib === "downloading");
  if (active) return { ...parent, parts, lib: "downloading", progress: active.progress, libNote: tr`正在下载` };
  if (parts.some((p) => p.lib === "queued")) return { ...parent, parts, lib: "queued", libNote: tr`排队中` };
  if (!done) return { ...parent, parts };
  if (done < parts.length) return { ...parent, parts, lib: "partial", libNote: tr`已下载 ${done}/${parts.length} 个分P` };
  return { ...parent, parts, lib: "complete", libNote: tr`已下载`, quality: parts[0].quality };
}

const GROUP_KIND: Partial<Record<NodeView["kind"], ParseGroup["kind"]>> = {
  collection: "season",
  section: "section",
};

/**
 * 树投影 → 视图模型。树投影按深度优先给出全部节点（分组 + 条目），用 `parent_id` 还原层级：
 * - 来源的根分组下直接的条目归入一个无标题的分组；
 * - 合集 / 章节成为一个分组（嵌套的章节摊平，按出现顺序）；
 * - 多P稿件（multi_part）成为一个带 `parts` 的条目；互动视频的剧情图同样当作多P处理。
 */
export function buildSession(snap: SessionSnapshot, hints: Hints): ParseSession {
  const children = new Map<string, NodeView[]>();
  const roots = new Map<string, NodeView>();
  for (const n of snap.nodes) {
    if (n.parent_id) {
      let list = children.get(n.parent_id);
      if (!list) children.set(n.parent_id, (list = []));
      list.push(n);
    } else roots.set(n.source_id, n);
  }

  const sources = snap.sources.map((src): ParseSource => {
    const targets = new Set(src.target.state === "located" ? src.target.node_ids : []);
    const groups: ParseGroup[] = [];
    const loose: ParseItem[] = [];
    const multi = (n: NodeView): ParseItem => {
      const parts = (children.get(n.node_id) ?? []).filter((c) => c.item).map((c) => itemOf(c, src, targets, hints));
      const first = parts[0];
      const parent: ParseItem = {
        id: n.node_id,
        order: first?.order ?? 0,
        page: first?.page ?? 1,
        title: n.title,
        duration: parts.reduce((t, p) => t + p.duration, 0),
        cover: first?.cover,
        // 分P的地址去掉页码就是稿件的地址
        url: first?.url?.replace(/\?p=\d+$/, ""),
        access: parts.some((p) => p.access === "allowed") ? "allowed" : parts.some(selectable) ? "restricted" : (first?.access ?? "allowed"),
        flags: [],
        lib: "none",
        up: first?.up,
        time: first?.time,
        isTarget: parts.some((p) => p.isTarget) || undefined,
      };
      return withParts(parent, parts);
    };
    const collect = (g: NodeView, into: ParseItem[]) => {
      for (const c of children.get(g.node_id) ?? []) {
        if (c.item) into.push(itemOf(c, src, targets, hints));
        else if (c.kind === "multi_part" || c.kind === "interactive_graph") into.push(multi(c));
        else {
          // 嵌套的分组：单独成组，按出现顺序排在后面
          const items: ParseItem[] = [];
          collect(c, items);
          if (items.length) groups.push({ id: c.node_id, title: c.title, kind: GROUP_KIND[c.kind] ?? "section", items });
        }
      }
    };
    const root = roots.get(src.source_id);
    if (root) collect(root, loose);
    if (loose.length) groups.unshift({ id: root!.node_id, title: "", kind: "page", items: loose });

    const all = groups.flatMap((g) => g.items);
    const pageSize = src.page_size ?? 0;
    const pagesTotal = pageSize && src.total_items ? Math.ceil(src.total_items / pageSize) : undefined;
    const pagesLoaded = src.loaded_pages.length || undefined;
    const maxPage = src.loaded_pages.length ? Math.max(...src.loaded_pages) : 0;
    return {
      id: src.source_id,
      input: src.input,
      url: src.url || src.input,
      title: src.title || src.input,
      kindLabel: kindLabelOf(src.link_kind),
      linkKind: src.link_kind ?? undefined,
      searchKeyword: src.search_keyword ?? undefined,
      upName: all.find((i) => i.up)?.up ?? "",
      cover: all.find((i) => i.cover)?.cover,
      state: sourceState(src),
      error: src.error ? describeError(src.error) : undefined,
      paused: src.state === "paused" || undefined,
      pagesLoaded,
      pagesTotal,
      loadedPages: [...src.loaded_pages].sort((a, b) => a - b),
      nextPage: src.exhausted ? undefined : maxPage + 1,
      suggested: src.suggested,
      interactive: src.interactive
        ? { nodeId: src.interactive.node_id, status: src.interactive.status, operationId: src.interactive.operation_id ?? undefined, count: src.item_count }
        : undefined,
      groups,
    };
  });
  // 会话没有标题时：单个来源用来源标题，多个来源是"批量解析"
  const title = snap.title || (sources.length === 1 ? sources[0].title : sources.length ? tr`批量解析（${sources.length} 个来源）` : tr`正在解析…`);
  return { id: snap.session_id, title, dormant: snap.dormant, sources };
}

/** 遍历一个会话中的叶子条目（有分P时取分P），包括不能下载的 */
export function* leaves(s: ParseSession): Generator<ParseItem> {
  for (const src of s.sources)
    for (const g of src.groups)
      for (const it of g.items) {
        if (it.parts) yield* it.parts;
        else yield it;
      }
}

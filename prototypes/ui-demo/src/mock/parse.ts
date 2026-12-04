/**
 * 解析会话的模拟数据，结构对照设计草案 01：会话（标签页）→ 来源 → 分组 → 条目（可带分P）。
 * 全部虚构；封面用本地生成的占位图（coverSeed），不引用任何外部资源。
 */
import { WORDS, int, pick, rng } from "./rand";

/** 库内状态；queued = 已在下载队列中排队，downloading = 正在下载（带进度） */
export type LibStatus = "none" | "complete" | "missing" | "offline" | "partial" | "queued" | "downloading";
export type Access = "ok" | "vip" | "invalid";

export interface ParseItem {
  id: string;
  /** 来源内全局连续的序号（草案 01 §1-5） */
  order: number;
  title: string;
  duration: number;
  coverSeed: number;
  access: Access;
  /** 结构化标记，例如"预告""独家" */
  flags: string[];
  lib: LibStatus;
  libNote?: string;
  /** 媒体库中已有文件的画质（单独显示为一个徽标） */
  quality?: string;
  /** 正在下载时的进度（0～1） */
  progress?: number;
  isTarget?: boolean;
  /** 多P视频的分P（树视图里可展开；卡片视图里成为二级分组） */
  parts?: ParseItem[];
  /** 时间（毫秒）：按来源不同是发布时间、收藏时间、观看时间或添加时间（列表视图的"时间"列，见 timeLabelOf） */
  time?: number;
  /** UP 主或出品方 */
  up?: string;
}

/** 列表视图"时间"列在这个来源里代表什么（2.x 的 dyn_time：发布 / 收藏 / 观看时间） */
export function timeLabelOf(src: { kindLabel: string }): string {
  if (src.kindLabel === "收藏夹") return "收藏时间";
  if (src.kindLabel === "历史记录") return "观看时间";
  if (src.kindLabel === "稍后再看") return "添加时间";
  return "发布时间";
}

export interface ParseGroup {
  id: string;
  title: string;
  kind: "section" | "season" | "page" | "parts";
  items: ParseItem[];
}

export type SourceState = "loaded" | "loading" | "partial" | "failed";

export interface ParseSource {
  id: string;
  url: string;
  title: string;
  kindLabel: string;
  upName: string;
  coverSeed: number;
  state: SourceState;
  error?: string;
  /** 还有未加载的分页 */
  pagesLoaded?: number;
  pagesTotal?: number;
  groups: ParseGroup[];
}

export interface ParseSession {
  id: string;
  title: string;
  sources: ParseSource[];
}

let uid = 0;
const nid = (p: string) => `${p}${++uid}`;

const DAY = 86_400_000;
/** 模拟数据里最新的一条内容的时间 */
const LATEST = Date.UTC(2026, 10, 30, 12);

function item(
  r: () => number,
  order: number,
  title: string,
  extra: Partial<ParseItem> = {},
): ParseItem {
  const duration = int(r, 90, 1600);
  const coverSeed = int(r, 1, 99999);
  return {
    id: nid("n"),
    order,
    title,
    duration,
    coverSeed,
    access: "ok",
    flags: [],
    lib: "none",
    // 越靠后越早（收藏夹、投稿都是新的在前），大约隔一天一条；时分由封面种子推出来，不额外消耗随机数
    time: LATEST - order * 1.3 * DAY - (coverSeed % 600) * 60_000,
    ...extra,
  };
}

/** 收藏夹、稍后再看里的一条：来自不同 UP 主的单个视频；订阅合集（给出 owner）里的都来自同一位 UP 主 */
function singleVideo(r: () => number, order: number, owner = ""): ParseItem {
  const up = owner || pick(r, WORDS.ups);
  return item(r, order, `${owner ? "" : `【${up}】`}${pick(r, WORDS.places)}的${pick(r, WORDS.acts)}`, { up });
}

/** 来源有明确的 UP 主或出品方时，里面的条目都用这个名字；收藏夹这类来源（upName 为"我"）的条目各有各的 UP 主 */
function owned(src: ParseSource): ParseSource {
  if (!src.upName || src.upName === "我") return src;
  const up = src.upName.replace(/^出品方：/, "");
  for (const g of src.groups) for (const it of g.items) for (const x of [it, ...(it.parts ?? [])]) x.up = up;
  return src;
}

function bangumi(): ParseSession {
  const r = rng(7);
  let order = 0;
  // 每周更新一话（第 7 话是 2026-04-05，与命名规则页的样本一致）
  const premiere = Date.UTC(2026, 1, 22, 12);
  const main: ParseItem[] = WORDS.epTitles.map((t, i) => {
    const ep = i + 1;
    let lib: LibStatus = "none";
    let libNote: string | undefined;
    let quality: string | undefined;
    if (ep <= 4) {
      lib = "complete";
      libNote = "已下载";
      quality = "1080P";
    } else if (ep === 5) {
      lib = "missing";
      libNote = "文件缺失";
    } else if (ep === 6) {
      lib = "offline";
      libNote = "磁盘未接入";
    } else if (ep === 8) {
      lib = "downloading";
    } else if (ep === 9 || ep === 10) {
      lib = "queued";
    }
    return item(r, ++order, `第 ${ep} 话 ${t}`, {
      duration: int(r, 1380, 1460),
      access: ep >= 21 ? "vip" : "ok",
      flags: ep >= 21 ? ["会员"] : [],
      lib,
      libNote,
      quality,
      progress: ep === 8 ? 0.42 : undefined,
      isTarget: ep === 7,
      time: premiere + i * 7 * DAY,
    });
  });
  const pv = ["正式预告", "角色 PV · 领航员", "主题曲 MV"].map((t, i) =>
    item(r, ++order, t, { duration: int(r, 60, 200), flags: ["预告"], time: premiere - (30 - i * 9) * DAY }),
  );
  const extras = ["幕后制作访谈", "配音花絮", "设定集速览", "第一季回顾", "片尾曲无字幕版"].map((t, i) =>
    item(r, ++order, t, { duration: int(r, 180, 900), time: premiere + (170 + i * 5) * DAY }),
  );
  return {
    id: "s-bangumi",
    title: "星海旅人 第一季",
    sources: [
      {
        id: "src-b1",
        url: "https://www.bilibili.com/bangumi/play/ep000007",
        title: "星海旅人 第一季",
        kindLabel: "番剧",
        upName: "出品方：示例动画工作室",
        coverSeed: 4242,
        state: "loaded",
        groups: [
          { id: nid("g"), title: "正片", kind: "section", items: main },
          { id: nid("g"), title: "PV", kind: "section", items: pv },
          { id: nid("g"), title: "花絮", kind: "section", items: extras },
        ],
      },
    ],
  };
}

function collection(): ParseSession {
  const r = rng(11);
  let order = 0;
  const chapters = [
    { t: "第一章 · 准备环境", n: 6 },
    { t: "第二章 · 所有权与借用", n: 9 },
    { t: "第三章 · 异步编程", n: 12 },
    { t: "第四章 · 实战项目", n: 14 },
  ];
  const groups: ParseGroup[] = chapters.map((c, ci) => ({
    id: nid("g"),
    title: c.t,
    kind: "section",
    items: Array.from({ length: c.n }, (_, i) => {
      const topic = WORDS.topics[(ci * 3 + i) % WORDS.topics.length];
      const it = item(r, ++order, `Rust 入门 ${ci + 1}-${i + 1}：${topic}`, {
        lib: ci === 0 && i < 3 ? "complete" : ci === 0 && i === 3 ? "downloading" : ci === 0 && i === 4 ? "queued" : "none",
        libNote: ci === 0 && i < 3 ? "已下载" : undefined,
        progress: ci === 0 && i === 3 ? 0.67 : undefined,
        quality: ci === 0 && i < 3 ? "1080P" : undefined,
        // 课程按章节的顺序发布
        time: Date.UTC(2026, 1, 14, 10, 30) + (order - 1) * 2.6 * DAY,
      });
      if (ci === 1 && i === 2) {
        it.title = "Rust 入门 2-3：借用检查（上中下）";
        it.parts = ["上：共享借用", "中：可变借用", "下：常见报错"].map((p, pi) =>
          item(r, pi + 1, `P${pi + 1} ${p}`, { time: it.time, ...(pi === 0 && { lib: "complete", libNote: "已下载", quality: "1080P" }) }),
        );
        it.lib = "partial";
        it.libNote = "已下载 1/3 个分P";
      }
      return it;
    }),
  }));
  return {
    id: "s-collection",
    title: "Rust 入门",
    sources: [
      {
        id: "src-c1",
        url: "https://space.bilibili.com/0/channel/collectiondetail?sid=0",
        title: "Rust 入门",
        kindLabel: "合集",
        upName: "代码与咖啡",
        coverSeed: 1717,
        state: "loaded",
        groups,
      },
    ],
  };
}

function batch(): ParseSession {
  const r = rng(23);
  let order = 0;
  const walk = Array.from({ length: 12 }, (_, i) =>
    item(r, ++order, `P${i + 1} ${pick(r, WORDS.places)}${pick(r, WORDS.acts)}`, {
      duration: int(r, 300, 1200),
      time: Date.UTC(2026, 2, 21, 10),
    }),
  );
  order = 0;
  const fav = Array.from({ length: 40 }, () => {
    const up = pick(r, WORDS.ups);
    return item(r, ++order, `【${up}】${pick(r, WORDS.places)}的${pick(r, WORDS.acts)}`, { up, access: r() < 0.05 ? "invalid" : "ok" });
  });
  fav.forEach((f) => {
    if (f.access === "invalid") {
      f.title = "已失效的视频";
      f.flags = ["已失效"];
    }
  });
  return {
    id: "s-batch",
    title: "批量解析",
    sources: [
      {
        id: "src-w",
        url: "https://www.bilibili.com/video/BV1xx0000001",
        title: "城市漫步 4K 合辑",
        kindLabel: "多P视频",
        upName: "慢镜头日记",
        coverSeed: 909,
        state: "loaded",
        groups: [{ id: nid("g"), title: "分P", kind: "parts", items: walk }],
      },
      {
        id: "src-f",
        url: "https://space.bilibili.com/0/favlist?fid=0",
        title: "我的收藏 · 治愈系",
        kindLabel: "收藏夹",
        upName: "我",
        coverSeed: 3131,
        state: "partial",
        pagesLoaded: 1,
        pagesTotal: 4,
        groups: [{ id: nid("g"), title: "第 1 页", kind: "page", items: fav }],
      },
      {
        id: "src-x",
        url: "https://b23.tv/demo404",
        title: "https://b23.tv/demo404",
        kindLabel: "短链接",
        upName: "",
        coverSeed: 1,
        state: "failed",
        error: "链接已失效或不存在（短链接无法展开）",
        groups: [],
      },
    ],
  };
}

/** 用于演示虚拟列表：一个 UP 主的 1500 条投稿，按年份分组 */
function bigSpace(): ParseSession {
  const r = rng(99);
  let order = 0;
  const years = [2026, 2025, 2024, 2023, 2022, 2021];
  const groups: ParseGroup[] = years.map((y) => ({
    id: nid("g"),
    title: `${y} 年`,
    kind: "page",
    items: Array.from({ length: 250 }, (_, i) =>
      item(r, ++order, `${pick(r, WORDS.places)}${pick(r, WORDS.acts)} · ${pick(r, WORDS.topics)} vlog #${order}`, {
        lib: r() < 0.08 ? "complete" : "none",
        libNote: "已下载",
        quality: "1080P",
        // 落在这一年里，新的在前
        time: Math.min(LATEST, Date.UTC(y, 11, 30, 12)) - i * 1.3 * DAY,
      }),
    ),
  }));
  groups.forEach((g) => g.items.forEach((i) => i.lib === "none" && ((i.libNote = undefined), (i.quality = undefined))));
  return {
    id: "s-space",
    title: "像素旅馆的投稿",
    sources: [
      {
        id: "src-s",
        url: "https://space.bilibili.com/0/video",
        title: "像素旅馆的投稿",
        kindLabel: "UP 主投稿",
        upName: "像素旅馆",
        coverSeed: 5555,
        state: "loaded",
        groups,
      },
    ],
  };
}

/** 模拟分页来源的"再加载 n 页"：生成第 from 页起的 n 页（每页 40 条），序号接着已有的往下编 */
export function morePages(src: ParseSource, n: number): ParseGroup[] {
  const r = rng(500 + (src.pagesLoaded ?? 1) * 7 + n);
  let order = src.groups.reduce((m, g) => m + g.items.length, 0);
  const from = (src.pagesLoaded ?? 1) + 1;
  return Array.from({ length: n }, (_, k) => ({
    id: nid("g"),
    title: `第 ${from + k} 页`,
    kind: "page" as const,
    items: Array.from({ length: 40 }, () => singleVideo(r, ++order, src.upName === "我" ? "" : src.upName)),
  }));
}

export function initialSessions(): ParseSession[] {
  uid = 0;
  return [bangumi(), collection(), batch(), bigSpace()].map((s) => ({ ...s, sources: s.sources.map(owned) }));
}

/** 本机的解析历史（新标签页的"最近解析"，全部虚构） */
export interface RecentParse {
  title: string;
  kind: string;
  url: string;
  time: number;
}

const hoursAgo = (h: number) => Date.now() - h * 3_600_000;

export const RECENT_PARSES: RecentParse[] = [
  { title: "星空营地手作", kind: "多P视频", url: "https://www.bilibili.com/video/BV1xx0000101", time: hoursAgo(1.3) },
  { title: "旧书店的修复 · 全集", kind: "合集", url: "https://space.bilibili.com/0/channel/collectiondetail?sid=1", time: hoursAgo(26.1) },
  { title: "雨夜车站物语 第一季", kind: "番剧", url: "https://www.bilibili.com/bangumi/play/ss000101", time: hoursAgo(141.6) },
  { title: "北纬三十度的投稿", kind: "UP 主投稿", url: "https://space.bilibili.com/0/video", time: hoursAgo(190.4) },
];

/**
 * 新标签页解析出来的会话（演示"新解析不覆盖旧结果"）：一行链接一个来源，多行放在同一个批量标签页里。
 * known：从"最近解析"再次打开时，标题与类型是已知的。
 */
export function sessionFromUrl(url: string, n: number, known?: { title: string; kind: string }): ParseSession {
  const kind = known?.kind ?? "多P视频";
  const urls = url.split("\n").map((x) => x.trim()).filter(Boolean);
  const sources = urls.map((u, i): ParseSource => {
    const r = rng(1000 + n * 31 + i);
    const up = pick(r, WORDS.ups);
    let order = 0;
    const items = Array.from({ length: int(r, 3, 8) }, (_, k) => {
      const name = `${pick(r, WORDS.places)}${pick(r, WORDS.acts)}`;
      const title = kind === "多P视频" ? `P${k + 1} ${name}` : kind === "番剧" ? `第 ${k + 1} 话 ${name}` : name;
      // 分P 是一起发布的；番剧、合集每周更新一期
      const time = kind === "多P视频" ? LATEST - 3 * DAY : kind === "番剧" || kind === "合集" ? LATEST - (60 - k * 7) * DAY : undefined;
      return item(r, ++order, title, time ? { time } : {});
    });
    return owned({
      id: nid("src"),
      url: u,
      title: known?.title ?? `${pick(r, WORDS.places)}${pick(r, WORDS.acts)}`,
      kindLabel: kind,
      upName: kind === "番剧" ? "出品方：示例动画工作室" : kind === "UP 主投稿" ? (known?.title.replace(/的投稿$/, "") ?? up) : up,
      coverSeed: int(r, 1, 9999),
      state: "loaded",
      groups: [{ id: nid("g"), title: kind === "多P视频" ? "分P" : kind === "番剧" ? "正片" : "全部", kind: kind === "多P视频" ? "parts" : "section", items }],
    });
  });
  return { id: nid("s"), title: sources.length === 1 ? sources[0].title : "批量解析", sources };
}

/** 账号自己的收藏内容（解析页新标签页"我的收藏"的数据，全部虚构） */
export interface MyCollection {
  id: string;
  title: string;
  kind: "稍后再看" | "历史记录" | "收藏夹" | "订阅合集";
  count: number;
  private?: boolean;
  coverSeed: number;
}

export const MY_COLLECTIONS: MyCollection[] = [
  { id: "later", title: "稍后再看", kind: "稍后再看", count: 12, coverSeed: 11 },
  { id: "history", title: "历史记录", kind: "历史记录", count: 86, coverSeed: 12 },
  { id: "fav-default", title: "默认收藏夹", kind: "收藏夹", count: 132, coverSeed: 21 },
  { id: "fav-1", title: "治愈系", kind: "收藏夹", count: 40, coverSeed: 22 },
  { id: "fav-2", title: "编程学习", kind: "收藏夹", count: 57, coverSeed: 23 },
  { id: "fav-3", title: "做饭教程", kind: "收藏夹", count: 18, private: true, coverSeed: 24 },
  { id: "fav-4", title: "旅行 vlog", kind: "收藏夹", count: 23, coverSeed: 25 },
  { id: "sub-1", title: "代码与咖啡 · Rust 入门", kind: "订阅合集", count: 41, coverSeed: 31 },
  { id: "sub-2", title: "慢镜头日记 · 城市漫步", kind: "订阅合集", count: 12, coverSeed: 32 },
];

/** 从"我的收藏"打开：一项一个标签页；多选时放进同一个批量标签页，每项一个来源 */
export function sessionFromCollections(list: MyCollection[]): ParseSession {
  const sources: ParseSource[] = list.map((c, ci) => {
    const r = rng(500 + ci + c.coverSeed);
    let order = 0;
    const n = Math.min(c.count, 40);
    // 订阅合集的标题是"UP 主 · 合集名"；其余来源是自己收藏、看过的
    const owner = c.kind === "订阅合集" ? c.title.split(" · ")[0] : "";
    const items = Array.from({ length: n }, () => singleVideo(r, ++order, owner));
    const pages = Math.ceil(c.count / 40);
    return {
      id: nid("src"),
      url: `bili23://my/${c.id}`,
      title: c.title,
      kindLabel: c.kind,
      upName: owner || "我",
      coverSeed: c.coverSeed,
      state: pages > 1 ? "partial" : "loaded",
      pagesLoaded: 1,
      pagesTotal: pages,
      groups: [{ id: nid("g"), title: pages > 1 ? "第 1 页" : c.kind === "订阅合集" ? "合集" : "全部", kind: "page", items }],
    };
  });
  return {
    id: nid("s"),
    title: list.length === 1 ? list[0].title : "批量解析",
    sources,
  };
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

/** 默认勾选：目标条目；没有目标时勾选全部可用条目（草案 01 §6 的 suggested_selection，demo 里由前端模拟） */
export function suggestedSelection(s: ParseSession): Set<string> {
  const sel = new Set<string>();
  const all = [...leaves(s)];
  const target = all.find((i) => i.isTarget);
  if (target) sel.add(target.id);
  else all.filter((i) => i.access === "ok").forEach((i) => sel.add(i.id));
  return sel;
}

/**
 * 全局搜索的数据源（demo 全在前端模拟；P5 中"媒体库 / 下载任务 / 收藏"改为调用 core 的查询用例）。
 *
 * 分级返回：本地就有的内容（功能、设置、已打开的标签页）立即返回；需要查询的内容按模拟耗时陆续返回，
 * 先到先显示，后到的分组追加在下方，不打乱已显示的结果（键盘高亮位置也不会跳）。
 */
import { useApp, useDownloads, useParse, useUi, type Page } from "../store";
import { MY_COLLECTIONS, leaves, type ParseItem, type ParseSession } from "../mock/parse";
import { makeLibrary, type LibraryWork } from "../mock/library";

export type GroupId = "link" | "command" | "setting" | "tab" | "parseItem" | "task" | "favorite" | "library";

export interface SearchResult {
  id: string;
  group: GroupId;
  title: string;
  sub?: string;
  /** 右侧提示：选中它会在哪里打开 */
  hint?: string;
  /** 用于封面占位图 */
  coverSeed?: number;
  icon?: string;
  run: () => void;
}

export interface Provider {
  group: GroupId;
  label: string;
  /** 模拟查询耗时（毫秒）；0 表示同步返回 */
  latency: number;
  /** 空查询时是否也显示（例如常用功能） */
  showWhenEmpty?: boolean;
  search: (q: string, ctx: SearchCtx) => SearchResult[];
}

export interface SearchCtx {
  /** 当前实际生效的明暗（"跟随系统"时由界面算出） */
  dark: boolean;
}

const URL_RE = /(?:https?:\/\/|(?:[\w-]+\.)?(?:bilibili\.com|b23\.tv)\/)[^\s，。、；！）】」”]+/gi;
/** av 号至少三位："AV1"是编码，不是视频号 */
const ID_RE = /^(?:BV[0-9A-Za-z]{10}|av\d{3,}|(?:ep|ss|md)\d+)$/i;

/** 找出文字里的链接（可以是带标题的分享文字）；BV / av / ep / ss / md 号只在整段都是链接和编号时才算 */
function extractLinks(text: string): string[] {
  const words = text.trim().split(/\s+/);
  const found = words.flatMap((w) => (ID_RE.test(w) ? [w] : (w.match(URL_RE) ?? [])));
  return found.length === words.length ? found : (text.match(URL_RE) ?? []);
}

const norm = (s: string) => s.toLowerCase().replace(/\s+/g, "");

/** 简单打分：整词开头 > 包含；不匹配返回 -1 */
export function score(text: string, q: string): number {
  if (!q) return 0;
  const t = norm(text);
  const n = norm(q);
  if (!n) return 0;
  if (t.startsWith(n)) return 3;
  if (t.includes(n)) return 2;
  // 逐字顺序匹配（"星旅"能找到"星海旅人"）
  let i = 0;
  for (const c of t) if (c === n[i]) i++;
  return i === n.length ? 1 : -1;
}

/** first：这些项直接匹配时（不是逐字匹配）排在最前面 */
function rank<T>(list: T[], q: string, text: (t: T) => string[], first?: (t: T) => boolean): T[] {
  return list
    .map((x) => ({ x, sc: Math.max(...text(x).map((t) => score(t, q))) }))
    .filter((r) => r.sc >= 0)
    .map((r) => (r.sc >= 2 && first?.(r.x) ? { ...r, sc: r.sc + 2 } : r))
    .sort((a, b) => b.sc - a.sc)
    .map((r) => r.x);
}

// ---------------------------------------------------------------- 功能

const go = (page: Page) => () => useUi.getState().setPage(page);

interface Cmd {
  id: string;
  title: string;
  sub?: string;
  keys: string[];
  icon: string;
  run: () => void;
}

function commands(dark: boolean): Cmd[] {
  const ui = useUi.getState();
  return [
    { id: "go-parse", title: "前往解析", keys: ["解析", "parse", "jiexi", "链接"], icon: "parse", run: go("parse") },
    { id: "go-library", title: "前往媒体库", keys: ["媒体库", "library", "meitiku", "本地文件"], icon: "library", run: go("library") },
    { id: "go-downloads", title: "前往下载", keys: ["下载", "download", "xiazai", "任务", "队列"], icon: "download", run: go("downloads") },
    { id: "go-naming", title: "前往命名规则", keys: ["命名规则", "naming", "文件名", "规则"], icon: "naming", run: go("naming") },
    {
      id: "go-favorites",
      title: "打开我的收藏",
      keys: ["我的收藏", "favorite", "shoucang", "收藏夹", "稍后再看", "历史记录", "订阅"],
      icon: "star",
      run: () => {
        useUi.getState().setPage("parse");
        useParse.getState().setActive("");
      },
    },
    { id: "go-settings", title: "前往设置", keys: ["设置", "settings", "shezhi", "选项", "偏好"], icon: "settings", run: go("settings") },
    {
      id: "new-tab",
      title: "新建标签页",
      keys: ["new tab", "新标签页", "标签页", "解析"],
      icon: "tab",
      run: () => {
        useParse.getState().setActive("");
        useUi.getState().setPage("parse");
      },
    },
    {
      id: "toggle-mode",
      title: dark ? "切换为浅色模式" : "切换为深色模式",
      keys: ["dark", "light", "深色", "浅色", "夜间", "主题", "明暗"],
      icon: "mode",
      run: () => useUi.getState().setMode(dark ? "light" : "dark"),
    },
    {
      id: "pause-all",
      title: "全部暂停",
      sub: "下载任务",
      keys: ["pause", "暂停", "下载"],
      icon: "pause",
      run: () => {
        useDownloads.getState().pauseAll();
        useUi.getState().setPage("downloads");
      },
    },
    {
      id: "start-all",
      title: "全部开始",
      sub: "下载任务",
      keys: ["resume", "start", "继续", "开始", "下载"],
      icon: "play",
      run: () => {
        useDownloads.getState().startAll();
        useUi.getState().setPage("downloads");
      },
    },
    {
      id: "login",
      title: useApp.getState().auth?.logged_in ? "前往账号设置" : "扫码登录",
      keys: ["login", "account", "登录", "账号", "扫码"],
      icon: "person",
      run: () => {
        if (!useApp.getState().auth?.logged_in) return ui.setLoginOpen(true);
        ui.setSearchFocus({ kind: "setting", section: "account", label: "登录账号" });
        ui.setPage("settings");
      },
    },
  ];
}

const commandProvider: Provider = {
  group: "command",
  label: "功能",
  latency: 0,
  showWhenEmpty: true,
  search: (q, ctx) => {
    const list = commands(ctx.dark);
    const hits = q ? rank(list, q, (c) => [c.title, ...c.keys]) : list.slice(0, 6);
    return hits.map((c) => ({ id: c.id, group: "command", title: c.title, sub: c.sub, icon: c.icon, run: c.run }));
  },
};

// ---------------------------------------------------------------- 设置

/** 设置项索引：label 与 SettingsPage 的条目相同；账号、关于两项定位到整节。keys 里保留旧叫法（P5 由 config.schema 生成） */
const SETTINGS: { section: string; sectionTitle: string; label: string; desc?: string; keys?: string[] }[] = [
  { section: "appearance", sectionTitle: "外观", label: "主题风格", desc: "晴空、放映厅、简约", keys: ["theme"] },
  { section: "appearance", sectionTitle: "外观", label: "明暗", desc: "跟随系统、浅色、深色", keys: ["dark", "light", "深色", "浅色"] },
  { section: "appearance", sectionTitle: "外观", label: "强调色", desc: "用于按钮、选中状态和进度条", keys: ["accent", "颜色", "配色"] },
  { section: "appearance", sectionTitle: "外观", label: "卡片样式", desc: "解析结果中标题的位置" },
  { section: "appearance", sectionTitle: "外观", label: "导航栏", desc: "窗口较窄时自动收成窄栏", keys: ["侧栏", "展开"] },
  { section: "appearance", sectionTitle: "外观", label: "语言", keys: ["language"] },
  { section: "appearance", sectionTitle: "外观", label: "云母效果", desc: "让窗口背景透出桌面壁纸的颜色，仅 Windows 11", keys: ["Mica", "窗口材质"] },
  { section: "appearance", sectionTitle: "外观", label: "减少动态效果", keys: ["动画", "动效", "motion"] },
  { section: "parse", sectionTitle: "解析", label: "默认视图", desc: "卡片、列表" },
  { section: "parse", sectionTitle: "解析", label: "列表视图的列", desc: "显示哪些列、按什么顺序", keys: ["表头", "列"] },
  { section: "parse", sectionTitle: "解析", label: "默认勾选", desc: "链接指向的条目、全部可用条目、不勾选" },
  { section: "parse", sectionTitle: "解析", label: "每次下载前弹出下载选项", desc: "关闭后直接按全局设置下载" },
  { section: "download", sectionTitle: "下载", label: "默认保存位置", keys: ["目录", "文件夹", "路径"] },
  { section: "download", sectionTitle: "下载", label: "同时下载的任务数", keys: ["并发"] },
  { section: "download", sectionTitle: "下载", label: "限速", keys: ["速度"] },
  { section: "download", sectionTitle: "下载", label: "默认画质", desc: "没有这个画质时，用最接近的较低画质", keys: ["画质偏好", "清晰度", "1080P", "4K"] },
  { section: "download", sectionTitle: "下载", label: "默认音质", keys: ["音质偏好", "音频", "192K"] },
  { section: "download", sectionTitle: "下载", label: "默认编码", desc: "自动、AVC、HEVC、AV1", keys: ["编码偏好", "AVC", "HEVC", "AV1"] },
  { section: "download", sectionTitle: "下载", label: "全部下载完成后", desc: "不做任何事、通知我、打开下载文件夹", keys: ["下载完成后"] },
  { section: "extras", sectionTitle: "附加内容", label: "弹幕", desc: "ASS / XML", keys: ["danmaku"] },
  { section: "extras", sectionTitle: "附加内容", label: "字幕", desc: "格式与语言", keys: ["字幕语言", "subtitle", "SRT"] },
  { section: "extras", sectionTitle: "附加内容", label: "封面图片", keys: ["cover"] },
  { section: "extras", sectionTitle: "附加内容", label: "章节", keys: ["chapter"] },
  { section: "extras", sectionTitle: "附加内容", label: "媒体服务器元数据（NFO）", keys: ["Jellyfin", "Kodi", "Emby"] },
  { section: "naming", sectionTitle: "命名", label: "命名规则", desc: "文件夹和文件名的格式，可以按内容类型分别设置" },
  { section: "naming", sectionTitle: "命名", label: "文件名兼容所有系统", desc: "替换 Windows、macOS、Linux 中任何一个不支持的字符", keys: ["文件名兼容性"] },
  { section: "library", sectionTitle: "媒体库", label: "媒体库文件夹" },
  { section: "library", sectionTitle: "媒体库", label: "下载已有的条目时", desc: "媒体库里已经有这一项", keys: ["查重", "重复", "已经下载过时", "跳过", "另存一份", "覆盖"] },
  { section: "library", sectionTitle: "媒体库", label: "启动时检查文件是否还在", desc: "在后台进行，会跳过网络盘" },
  { section: "network", sectionTitle: "网络", label: "代理", keys: ["proxy"] },
  { section: "network", sectionTitle: "网络", label: "下载节点", keys: ["CDN"] },
  { section: "account", sectionTitle: "账号", label: "登录账号", keys: ["登录", "退出", "账号"] },
  { section: "advanced", sectionTitle: "高级", label: "FFmpeg", desc: "用于合并视频和音频" },
  { section: "advanced", sectionTitle: "高级", label: "日志", desc: "导出的诊断信息不含登录凭据", keys: ["诊断信息"] },
  { section: "about", sectionTitle: "关于", label: "版本与开源许可", keys: ["about", "版本", "更新", "GPL"] },
];

const settingProvider: Provider = {
  group: "setting",
  label: "设置",
  latency: 0,
  search: (q) =>
    q
      ? rank(SETTINGS, q, (x) => [x.label, x.desc ?? "", ...(x.keys ?? []), x.sectionTitle]).map((x) => ({
          id: `set-${x.section}-${x.label}`,
          group: "setting" as const,
          title: x.label,
          sub: `${x.sectionTitle}${x.desc ? ` · ${x.desc}` : ""}`,
          icon: "settings",
          run: () => {
            useUi.getState().setSearchFocus({ kind: "setting", section: x.section, label: x.label });
            useUi.getState().setPage("settings");
          },
        }))
      : [],
};

// ---------------------------------------------------------------- 标签页与解析结果

const tabProvider: Provider = {
  group: "tab",
  label: "标签页",
  latency: 0,
  search: (q) =>
    q
      ? rank(useParse.getState().sessions, q, (x) => [x.title, ...x.sources.map((s) => s.upName)]).map((x) => ({
          id: `tab-${x.id}`,
          group: "tab" as const,
          title: x.title,
          sub: `${x.sources.length > 1 ? `${x.sources.length} 个来源` : (x.sources[0]?.kindLabel ?? "")} · ${[...leaves(x)].length} 项`,
          icon: "tab",
          run: () => {
            useParse.getState().setActive(x.id);
            useUi.getState().setPage("parse");
          },
        }))
      : [],
};

interface Hit {
  sess: ParseSession;
  it: ParseItem;
  /** 所属的多P稿件（条目是分P时） */
  parent?: ParseItem;
}

/** 会话里能搜到的条目：多P稿件和它的各个分P都算 */
const hitsOf = (sess: ParseSession): Hit[] =>
  sess.sources.flatMap((src) =>
    src.groups.flatMap((g) => g.items.flatMap((it) => [{ sess, it }, ...(it.parts ?? []).map((p) => ({ sess, it: p, parent: it }))])),
  );

const parseItemProvider: Provider = {
  group: "parseItem",
  label: "解析结果",
  latency: 80,
  search: (q) => {
    if (!q) return [];
    const all = useParse.getState().sessions.flatMap(hitsOf);
    // 正在看的标签页里的条目排在前面
    const current = useUi.getState().page === "parse" ? useParse.getState().activeId : "";
    return rank(all, q, (x) => [x.it.title], (x) => x.sess.id === current).map(({ sess, it, parent }) => ({
      id: `pi-${it.id}`,
      group: "parseItem",
      title: it.title,
      sub: `${sess.title} · ${parent ? parent.title : `#${it.order}`}`,
      coverSeed: it.coverSeed,
      run: () => {
        useParse.getState().setActive(sess.id);
        // 多P稿件定位到它的第一个分P
        useUi.getState().setSearchFocus({ kind: "parseItem", sessionId: sess.id, itemId: it.parts?.[0].id ?? it.id });
        useUi.getState().setPage("parse");
      },
    }));
  },
};

// ---------------------------------------------------------------- 下载任务、收藏、媒体库（模拟需要查询的内容）

const taskProvider: Provider = {
  group: "task",
  label: "下载任务",
  latency: 220,
  search: (q) =>
    q
      ? rank(useDownloads.getState().tasks, q, (t) => [t.title, t.sub]).map((t) => ({
          id: `task-${t.id}`,
          group: "task" as const,
          title: t.title,
          sub: `${t.sub} · ${t.quality}`,
          coverSeed: t.coverSeed,
          run: () => {
            useUi.getState().setSearchFocus({ kind: "task", id: t.id });
            useUi.getState().setPage("downloads");
          },
        }))
      : [],
};

const favoriteProvider: Provider = {
  group: "favorite",
  label: "收藏",
  latency: 380,
  // 没登录时没有收藏可搜
  search: (q) =>
    q && useApp.getState().auth?.logged_in
      ? rank(MY_COLLECTIONS, q, (c) => [c.title, c.kind]).map((c) => ({
          id: `fav-${c.id}`,
          group: "favorite" as const,
          title: c.title,
          sub: `${c.kind} · ${c.count} 个视频${c.private ? " · 仅自己可见" : ""}`,
          hint: "在新标签页中解析",
          icon: "star",
          run: () => {
            useParse.getState().openCollections([c]);
            useUi.getState().setPage("parse");
          },
        }))
      : [],
};

let lib: LibraryWork[] | null = null;
const libraryProvider: Provider = {
  group: "library",
  label: "媒体库",
  latency: 650,
  search: (q) => {
    if (!q) return [];
    lib ??= makeLibrary();
    return rank(lib, q, (w) => [w.title, w.up]).map((w) => ({
      id: `lib-${w.id}`,
      group: "library" as const,
      title: w.title,
      sub: `${w.kind} · ${w.up} · ${w.entries.length} 个条目 · ${w.year}`,
      coverSeed: w.coverSeed,
      run: () => {
        useUi.getState().setSearchFocus({ kind: "library", id: w.id });
        useUi.getState().setPage("library");
      },
    }));
  },
};

/** 按"返回快慢"排列：先到的在上，后到的追加在下方 */
export const PROVIDERS: Provider[] = [commandProvider, settingProvider, tabProvider, parseItemProvider, taskProvider, favoriteProvider, libraryProvider];

export function linkResult(q: string): SearchResult | null {
  const links = extractLinks(q);
  if (!links.length) return null;
  return {
    id: "link",
    group: "link",
    title: links.length > 1 ? `解析 ${links.length} 个链接` : `解析 ${links[0]}`,
    sub: "在新标签页中解析",
    icon: "link",
    run: () => {
      useParse.getState().openUrl(links.join("\n"));
      useUi.getState().setPage("parse");
    },
  };
}

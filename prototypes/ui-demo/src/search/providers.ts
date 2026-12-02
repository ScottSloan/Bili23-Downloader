/**
 * 全局搜索的数据源（demo 全在前端模拟；P5 中"媒体库 / 下载任务 / 收藏"改为调用 core 的查询用例）。
 *
 * 分级返回：本地就有的内容（功能、设置、已打开的标签）立即返回；需要查询的内容按模拟耗时陆续返回，
 * 先到先显示，后到的分组追加在下方，不打乱已显示的结果（键盘高亮位置也不会跳）。
 */
import { useDownloads, useParse, useUi, type Page } from "../store";
import { MY_COLLECTIONS, leaves } from "../mock/parse";
import { makeLibrary, type LibraryWork } from "../mock/library";

export type GroupId = "link" | "command" | "setting" | "tab" | "parseItem" | "task" | "favorite" | "library";

export interface SearchResult {
  id: string;
  group: GroupId;
  title: string;
  sub?: string;
  /** 右侧提示，例如快捷键或类别 */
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

/** 粘贴的是链接 / BV / av / ep / ss / md 号 */
export const LINK_RE = /^(https?:\/\/|www\.|b23\.tv|bilibili\.com|BV[0-9A-Za-z]{10}\b|av\d+\b|ep\d+\b|ss\d+\b|md\d+\b)/i;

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

function rank<T>(list: T[], q: string, text: (t: T) => string[]): T[] {
  return list
    .map((x) => ({ x, sc: Math.max(...text(x).map((t) => score(t, q))) }))
    .filter((r) => r.sc >= 0)
    .sort((a, b) => b.sc - a.sc)
    .map((r) => r.x);
}

// ---------------------------------------------------------------- 功能

const go = (page: Page) => () => useUi.getState().setPage(page);

interface Cmd {
  id: string;
  title: string;
  keys: string[];
  hint?: string;
  icon: string;
  run: () => void;
}

function commands(dark: boolean): Cmd[] {
  const ui = useUi.getState();
  return [
    { id: "go-parse", title: "前往 解析", keys: ["parse", "jiexi", "链接"], icon: "parse", run: go("parse") },
    { id: "go-downloads", title: "前往 下载", keys: ["download", "xiazai", "任务", "队列"], icon: "download", run: go("downloads") },
    { id: "go-library", title: "前往 媒体库", keys: ["library", "meitiku", "已下载"], icon: "library", run: go("library") },
    { id: "go-naming", title: "前往 设置 › 命名规则", keys: ["naming", "命名", "文件名", "规则"], icon: "naming", run: go("naming") },
    {
      id: "go-favorites",
      title: "打开 我的收藏（新标签页）",
      keys: ["favorite", "shoucang", "收藏夹", "稍后再看", "历史记录", "订阅"],
      icon: "star",
      run: () => {
        useUi.getState().setPage("parse");
        useParse.getState().setActive("");
      },
    },
    { id: "go-settings", title: "前往 设置", keys: ["settings", "shezhi", "选项", "偏好"], icon: "settings", run: go("settings") },
    {
      id: "new-tab",
      title: "新建解析标签",
      keys: ["new tab", "新标签", "解析"],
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
    { id: "appearance", title: "外观：主题风格、强调色、卡片样式", keys: ["appearance", "theme", "外观", "主题", "强调色", "配色", "卡片"], icon: "color", run: () => useUi.getState().setDemoPanelOpen(true) },
    {
      id: "pause-all",
      title: "暂停全部下载",
      keys: ["pause", "暂停", "下载"],
      icon: "pause",
      run: () => {
        const d = useDownloads.getState();
        d.setStatus(d.tasks.filter((t) => t.status === "downloading" || t.status === "queued").map((t) => t.id), "paused");
      },
    },
    {
      id: "resume-all",
      title: "继续全部下载",
      keys: ["resume", "start", "继续", "开始", "下载"],
      icon: "play",
      run: () => {
        const d = useDownloads.getState();
        d.setStatus(d.tasks.filter((t) => t.status === "paused").map((t) => t.id), "queued");
      },
    },
    {
      id: "login",
      title: ui.loggedIn ? "账号：示例用户" : "扫码登录",
      keys: ["login", "account", "登录", "账号", "扫码"],
      icon: "person",
      run: () => useUi.getState().setLoginOpen(true),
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
    return hits.map((c) => ({ id: c.id, group: "command", title: c.title, hint: c.hint, icon: c.icon, run: c.run }));
  },
};

// ---------------------------------------------------------------- 设置

/** 设置项索引（与 SettingsPage 中的条目一一对应；P5 由 config.schema 生成） */
const SETTINGS: { section: string; sectionTitle: string; label: string; desc?: string; keys?: string[] }[] = [
  { section: "appearance", sectionTitle: "外观", label: "主题风格", desc: "晴空、放映厅、简约", keys: ["theme"] },
  { section: "appearance", sectionTitle: "外观", label: "明暗", desc: "跟随系统、浅色、深色", keys: ["dark", "light", "深色", "浅色"] },
  { section: "appearance", sectionTitle: "外观", label: "强调色", desc: "按钮、选中状态和进度条的颜色", keys: ["accent", "颜色"] },
  { section: "appearance", sectionTitle: "外观", label: "卡片样式", desc: "标题叠在封面上 / 在封面下方" },
  { section: "appearance", sectionTitle: "外观", label: "导航栏", desc: "窄栏或展开" },
  { section: "appearance", sectionTitle: "外观", label: "语言", keys: ["language"] },
  { section: "appearance", sectionTitle: "外观", label: "窗口材质", desc: "云母（Mica）效果" },
  { section: "appearance", sectionTitle: "外观", label: "减少动态效果", keys: ["动画", "motion"] },
  { section: "parse", sectionTitle: "解析", label: "默认视图", desc: "卡片 / 列表" },
  { section: "parse", sectionTitle: "解析", label: "默认勾选", desc: "解析完成后自动勾选哪些条目" },
  { section: "parse", sectionTitle: "解析", label: "下载前弹出下载选项" },
  { section: "download", sectionTitle: "下载", label: "默认保存位置", keys: ["目录", "文件夹", "路径"] },
  { section: "download", sectionTitle: "下载", label: "同时下载的任务数", keys: ["并发"] },
  { section: "download", sectionTitle: "下载", label: "限速", keys: ["速度"] },
  { section: "download", sectionTitle: "下载", label: "画质偏好", keys: ["清晰度", "1080P", "4K"] },
  { section: "download", sectionTitle: "下载", label: "编码偏好", keys: ["AVC", "HEVC", "AV1"] },
  { section: "download", sectionTitle: "下载", label: "下载完成后", desc: "关机、睡眠等" },
  { section: "extras", sectionTitle: "附加内容", label: "弹幕", desc: "ASS / XML", keys: ["danmaku"] },
  { section: "extras", sectionTitle: "附加内容", label: "字幕", desc: "格式与语言", keys: ["字幕语言", "subtitle", "SRT"] },
  { section: "extras", sectionTitle: "附加内容", label: "封面图片", keys: ["cover"] },
  { section: "extras", sectionTitle: "附加内容", label: "章节", keys: ["chapter"] },
  { section: "extras", sectionTitle: "附加内容", label: "媒体服务器元数据（NFO）", keys: ["Jellyfin", "Kodi", "Emby"] },
  { section: "naming", sectionTitle: "命名", label: "命名规则" },
  { section: "naming", sectionTitle: "命名", label: "文件名兼容性" },
  { section: "library", sectionTitle: "媒体库", label: "媒体库文件夹" },
  { section: "library", sectionTitle: "媒体库", label: "已经下载过时", desc: "下载前按媒体库查重", keys: ["查重", "重复"] },
  { section: "library", sectionTitle: "媒体库", label: "启动时检查文件是否还在" },
  { section: "network", sectionTitle: "网络", label: "代理", keys: ["proxy"] },
  { section: "network", sectionTitle: "网络", label: "下载节点", keys: ["CDN"] },
  { section: "account", sectionTitle: "账号", label: "登录账号", keys: ["登录", "退出", "账号"] },
  { section: "advanced", sectionTitle: "高级", label: "FFmpeg" },
  { section: "advanced", sectionTitle: "高级", label: "日志", desc: "导出诊断信息" },
  { section: "about", sectionTitle: "关于", label: "版本与开源许可", keys: ["about", "版本", "GPL"] },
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
          sub: `设置 › ${x.sectionTitle}${x.desc ? ` · ${x.desc}` : ""}`,
          icon: "settings",
          run: () => {
            useUi.getState().setSearchFocus({ kind: "setting", section: x.section, label: x.label });
            useUi.getState().setPage("settings");
          },
        }))
      : [],
};

// ---------------------------------------------------------------- 解析标签与条目

const tabProvider: Provider = {
  group: "tab",
  label: "已打开的解析标签",
  latency: 0,
  search: (q) =>
    q
      ? rank(useParse.getState().sessions, q, (x) => [x.title, ...x.sources.map((s) => s.upName)]).map((x) => ({
          id: `tab-${x.id}`,
          group: "tab" as const,
          title: x.title,
          sub: `${x.sources[0]?.kindLabel ?? ""} · ${[...leaves(x)].length} 项`,
          coverSeed: x.sources[0]?.coverSeed,
          icon: "tab",
          run: () => {
            useParse.getState().setActive(x.id);
            useUi.getState().setPage("parse");
          },
        }))
      : [],
};

const parseItemProvider: Provider = {
  group: "parseItem",
  label: "解析结果中的条目",
  latency: 80,
  search: (q) => {
    if (!q) return [];
    const out: SearchResult[] = [];
    for (const sess of useParse.getState().sessions)
      for (const it of leaves(sess)) {
        const sc = score(it.title, q);
        if (sc < 0) continue;
        out.push({
          id: `pi-${it.id}`,
          group: "parseItem",
          title: it.title,
          sub: `${sess.title} · #${it.order}`,
          coverSeed: it.coverSeed,
          run: () => {
            useParse.getState().setActive(sess.id);
            useUi.getState().setSearchFocus({ kind: "parseItem", sessionId: sess.id, itemId: it.id });
            useUi.getState().setPage("parse");
          },
        });
      }
    return out;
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
            useUi.getState().setSearchFocus({ kind: "task", title: t.title });
            useUi.getState().setPage("downloads");
          },
        }))
      : [],
};

const favoriteProvider: Provider = {
  group: "favorite",
  label: "收藏",
  latency: 380,
  search: (q) =>
    q
      ? rank(MY_COLLECTIONS, q, (c) => [c.title, c.kind]).map((c) => ({
          id: `fav-${c.id}`,
          group: "favorite" as const,
          title: c.title,
          sub: `${c.kind} · ${c.count} 个视频${c.private ? " · 私密" : ""}`,
          hint: "在新标签解析",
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
  const v = q.trim();
  if (!v || !LINK_RE.test(v)) return null;
  return {
    id: "link",
    group: "link",
    title: `解析 ${v.length > 48 ? v.slice(0, 48) + "…" : v}`,
    sub: "在新标签页中解析",
    hint: "Enter",
    icon: "link",
    run: () => {
      useParse.getState().openUrl(v);
      useUi.getState().setPage("parse");
    },
  };
}

/**
 * 全局搜索的数据源：功能、设置、已打开的标签页与解析结果、下载任务在前端已有的数据里找；媒体库调用 core 的 `library.works`。
 *
 * 分级返回：本地就有的内容立即返回；需要查询的内容（`async`）陆续返回，先到先显示，后到的分组追加在下方，
 * 不打乱已显示的结果（键盘高亮位置也不会跳）。
 *
 * "收藏"分组搜登录账号的收藏夹、订阅，以及起始页上已经取到的追番追剧（追番要翻很多页，不为搜索去逐页取）。
 */
import { useAccount, useApp, useDesktop, useDownloads, useParse, useUi, type Page } from "../store";
import { library, parse } from "../core/api";
import type { FolderKind } from "../core/types.gen";
import { countLabel, STATE_LABEL, workLabel } from "../pages/library/labels";
import { leaves, type ParseItem, type ParseSession } from "../model/parse";
import { tr } from "../i18n";

export type GroupId = "link" | "command" | "setting" | "tab" | "parseItem" | "task" | "favorite" | "library";

export interface SearchResult {
  id: string;
  group: GroupId;
  title: string;
  sub?: string;
  /** 右侧提示：选中它会在哪里打开 */
  hint?: string;
  /** 封面（B 站图床地址）；有封面的结果显示缩略图 */
  cover?: string;
  icon?: string;
  run: () => void;
}

export interface Provider {
  group: GroupId;
  label: string;
  /** 需要查询（返回 Promise）：结果陆续到达 */
  async?: boolean;
  /** 空查询时是否也显示（例如常用功能） */
  showWhenEmpty?: boolean;
  search: (q: string, ctx: SearchCtx) => SearchResult[] | Promise<SearchResult[]>;
}

export interface SearchCtx {
  /** 当前实际生效的明暗（"跟随系统"时由界面算出） */
  dark: boolean;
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
    { id: "go-parse", title: tr`前往解析`, keys: [tr`解析`, "parse", "jiexi", tr`链接`], icon: "parse", run: go("parse") },
    { id: "go-library", title: tr`前往媒体库`, keys: [tr`媒体库`, "library", "meitiku", tr`本地文件`], icon: "library", run: go("library") },
    { id: "go-downloads", title: tr`前往下载`, keys: [tr`下载`, "download", "xiazai", tr`任务`, tr`队列`], icon: "download", run: go("downloads") },
    { id: "go-naming", title: tr`前往命名规则`, keys: [tr`命名规则`, "naming", tr`文件名`, tr`规则`], icon: "naming", run: go("naming") },
    {
      id: "go-favorites",
      title: tr`打开我的收藏`,
      keys: [tr`我的收藏`, "favorite", "shoucang", tr`收藏夹`, tr`稍后再看`, tr`历史记录`, tr`订阅`],
      icon: "star",
      run: () => {
        useUi.getState().setPage("parse");
        useParse.getState().setActive("");
      },
    },
    { id: "go-settings", title: tr`前往设置`, keys: [tr`设置`, "settings", "shezhi", tr`选项`, tr`偏好`], icon: "settings", run: go("settings") },
    {
      id: "new-tab",
      title: tr`新建标签页`,
      keys: ["new tab", tr`新标签页`, tr`标签页`, tr`解析`],
      icon: "tab",
      run: () => {
        useParse.getState().setActive("");
        useUi.getState().setPage("parse");
      },
    },
    {
      id: "toggle-mode",
      title: dark ? tr`切换为浅色模式` : tr`切换为深色模式`,
      keys: ["dark", "light", tr`深色`, tr`浅色`, tr`夜间`, tr`主题`, tr`明暗`],
      icon: "mode",
      run: () => useUi.getState().setMode(dark ? "light" : "dark"),
    },
    {
      id: "pause-all",
      title: tr`全部暂停`,
      sub: tr`下载任务`,
      keys: ["pause", tr`暂停`, tr`下载`],
      icon: "pause",
      run: () => {
        void useDownloads.getState().pauseAll();
        useUi.getState().setPage("downloads");
      },
    },
    {
      id: "start-all",
      title: tr`全部开始`,
      sub: tr`下载任务`,
      keys: ["resume", "start", tr`继续`, tr`开始`, tr`下载`],
      icon: "play",
      run: () => {
        void useDownloads.getState().startAll();
        useUi.getState().setPage("downloads");
      },
    },
    {
      id: "login",
      title: useApp.getState().auth?.logged_in ? tr`前往账号设置` : tr`扫码登录`,
      keys: ["login", "account", tr`登录`, tr`账号`, tr`扫码`],
      icon: "person",
      run: () => {
        if (!useApp.getState().auth?.logged_in) return ui.setLoginOpen(true);
        ui.setSearchFocus({ kind: "setting", section: "account", label: tr`登录账号` });
        ui.setPage("settings");
      },
    },
  ];
}

const commandProvider: Provider = {
  group: "command",
  label: tr`功能`,
  showWhenEmpty: true,
  search: (q, ctx) => {
    const list = commands(ctx.dark);
    const hits = q ? rank(list, q, (c) => [c.title, ...c.keys]) : list.slice(0, 6);
    return hits.map((c) => ({ id: c.id, group: "command", title: c.title, sub: c.sub, icon: c.icon, run: c.run }));
  },
};

// ---------------------------------------------------------------- 设置

/** 设置项索引：label 与 SettingsPage 的条目相同；账号、关于两项定位到整节。keys 里保留旧叫法（P5 由 config.schema 生成） */
const SETTINGS: { section: string; sectionTitle: string; label: string; desc?: string; keys?: string[]; when?: () => boolean }[] = [
  { section: "appearance", sectionTitle: tr`外观`, label: tr`主题风格`, desc: tr`晴空、放映厅、简约`, keys: ["theme"] },
  { section: "appearance", sectionTitle: tr`外观`, label: tr`明暗`, desc: tr`跟随系统、浅色、深色`, keys: ["dark", "light", tr`深色`, tr`浅色`] },
  { section: "appearance", sectionTitle: tr`外观`, label: tr`强调色`, desc: tr`用于按钮、选中状态和进度条`, keys: ["accent", tr`颜色`, tr`配色`] },
  { section: "appearance", sectionTitle: tr`外观`, label: tr`卡片样式`, desc: tr`解析结果中标题的位置` },
  { section: "appearance", sectionTitle: tr`外观`, label: tr`导航栏`, desc: tr`窗口较窄时自动收成窄栏`, keys: [tr`侧栏`, tr`展开`] },
  { section: "appearance", sectionTitle: tr`外观`, label: tr`语言`, desc: tr`简体中文、繁体中文、英文`, keys: ["language", "English", tr`多语言`] },
  { section: "appearance", sectionTitle: tr`外观`, label: tr`界面缩放`, keys: [tr`字体大小`, tr`放大`, "DPI", "zoom"] },
  { section: "appearance", sectionTitle: tr`外观`, label: tr`云母效果`, desc: tr`让窗口背景透出桌面壁纸的颜色`, keys: ["Mica", tr`窗口材质`], when: () => useDesktop.getState().status?.mica ?? false },
  { section: "appearance", sectionTitle: tr`外观`, label: tr`减少动态效果`, keys: [tr`动画`, tr`动效`, "motion"] },
  { section: "desktop", sectionTitle: tr`窗口与通知`, label: tr`关闭窗口时`, desc: tr`每次询问、最小化到托盘、退出程序`, keys: [tr`托盘`, tr`退出`, "tray"] },
  { section: "desktop", sectionTitle: tr`窗口与通知`, label: tr`启动时隐藏到托盘`, desc: tr`打开程序时不显示窗口`, keys: [tr`静默启动`, tr`后台启动`] },
  { section: "desktop", sectionTitle: tr`窗口与通知`, label: tr`记住窗口的位置和大小`, keys: [tr`最大化`] },
  { section: "desktop", sectionTitle: tr`窗口与通知`, label: tr`窗口置顶`, keys: ["always on top", tr`最前`] },
  { section: "desktop", sectionTitle: tr`窗口与通知`, label: tr`下载结束时发送系统通知`, desc: tr`任务全部完成或有任务失败时通知`, keys: [tr`提醒`, "notification"] },
  { section: "parse", sectionTitle: tr`解析`, label: tr`默认视图`, desc: tr`卡片、列表` },
  { section: "parse", sectionTitle: tr`解析`, label: tr`剪贴板中的链接解析后弹出下载选项`, keys: [tr`粘贴`, "clipboard"] },
  { section: "parse", sectionTitle: tr`解析`, label: tr`列表视图的列`, desc: tr`显示哪些列、按什么顺序`, keys: [tr`表头`, tr`列`] },
  { section: "parse", sectionTitle: tr`解析`, label: tr`默认勾选`, desc: tr`链接指向的条目、全部、不勾选` },
  { section: "parse", sectionTitle: tr`解析`, label: tr`每次下载前弹出下载选项`, desc: tr`关闭后直接按全局设置下载` },
  { section: "parse", sectionTitle: tr`解析`, label: tr`未登录时下载前先确认`, desc: tr`未登录只能下载较低的画质` },
  { section: "parse", sectionTitle: tr`解析`, label: tr`识别剪贴板中的链接`, desc: tr`复制链接后回到窗口时自动解析`, keys: [tr`粘贴`, tr`监听`, tr`监控`, "clipboard"] },
  { section: "parse", sectionTitle: tr`解析`, label: tr`保留解析记录`, keys: [tr`历史`, tr`最近解析`] },
  { section: "parse", sectionTitle: tr`解析`, label: tr`重新打开程序时恢复解析标签页`, desc: tr`只恢复链接与已加载的页`, keys: [tr`会话`, tr`上次`] },
  { section: "parse", sectionTitle: tr`解析`, label: tr`空闲时在后台展开收藏夹等条目` },
  { section: "download", sectionTitle: tr`下载`, label: tr`默认保存位置`, keys: [tr`目录`, tr`文件夹`, tr`路径`] },
  { section: "download", sectionTitle: tr`下载`, label: tr`同时下载的任务数`, keys: [tr`并发`] },
  { section: "download", sectionTitle: tr`下载`, label: tr`每个任务的连接数`, desc: tr`分成几段同时下载`, keys: [tr`线程`, tr`分片`] },
  { section: "download", sectionTitle: tr`下载`, label: tr`下载失败时自动重试的次数`, keys: [tr`重试`, "retry"] },
  { section: "download", sectionTitle: tr`下载`, label: tr`限速`, keys: [tr`速度`] },
  { section: "download", sectionTitle: tr`下载`, label: tr`默认画质`, desc: tr`没有这个画质时，用最接近的较低画质`, keys: [tr`画质偏好`, tr`清晰度`, "1080P", "4K"] },
  { section: "download", sectionTitle: tr`下载`, label: tr`默认音质`, keys: [tr`音质偏好`, tr`音频`, "192K"] },
  { section: "download", sectionTitle: tr`下载`, label: tr`只下载音频时转成 MP3`, keys: ["mp3", "m4a", tr`转码`] },
  { section: "download", sectionTitle: tr`下载`, label: tr`优先编码`, desc: tr`AVC、HEVC、AV1`, keys: [tr`编码偏好`, tr`默认编码`, "AVC", "HEVC", "AV1"] },
  { section: "download", sectionTitle: tr`下载`, label: tr`合并视频与音频`, desc: tr`容器格式、另外保留原始文件`, keys: ["MP4", "MKV", tr`容器`, "m4s", tr`不合并`] },
  { section: "extras", sectionTitle: tr`附加内容`, label: tr`弹幕`, desc: "ASS / XML", keys: ["danmaku"] },
  { section: "extras", sectionTitle: tr`附加内容`, label: tr`把弹幕嵌入视频文件`, desc: tr`只在输出 MKV 时生效`, keys: [tr`字幕轨`] },
  { section: "extras", sectionTitle: tr`附加内容`, label: tr`弹幕样式`, desc: tr`字体、描边、显示区域、不透明度`, keys: ["ASS"] },
  { section: "extras", sectionTitle: tr`附加内容`, label: tr`字幕`, desc: tr`格式与语言`, keys: [tr`字幕语言`, "subtitle", "SRT"] },
  { section: "extras", sectionTitle: tr`附加内容`, label: tr`把字幕嵌入视频文件`, desc: tr`只在输出 MKV 时生效`, keys: [tr`内嵌`, tr`字幕轨`] },
  { section: "extras", sectionTitle: tr`附加内容`, label: tr`字幕语言`, keys: ["zh-CN", tr`中文`] },
  { section: "extras", sectionTitle: tr`附加内容`, label: tr`字幕样式`, desc: tr`字体、颜色、位置`, keys: ["ASS"] },
  { section: "extras", sectionTitle: tr`附加内容`, label: tr`封面图片`, keys: ["cover"] },
  { section: "extras", sectionTitle: tr`附加内容`, label: tr`把封面嵌入视频文件`, keys: ["cover", tr`缩略图`] },
  { section: "extras", sectionTitle: tr`附加内容`, label: tr`章节`, keys: ["chapter"] },
  { section: "extras", sectionTitle: tr`附加内容`, label: tr`媒体服务器元数据（NFO）`, keys: ["Jellyfin", "Kodi", "Emby"] },
  { section: "extras", sectionTitle: tr`附加内容`, label: tr`JSON 元数据` },
  { section: "naming", sectionTitle: tr`命名`, label: tr`命名规则`, desc: tr`文件夹和文件名的格式，可以按内容类型分别设置` },
  { section: "naming", sectionTitle: tr`命名`, label: tr`兼容 260 字符的路径长度限制`, keys: [tr`长路径`, tr`截短`] },
  { section: "library", sectionTitle: tr`媒体库`, label: tr`媒体库文件夹` },
  { section: "library", sectionTitle: tr`媒体库`, label: tr`文件变动时自动更新状态`, keys: [tr`监听`, tr`同步`] },
  { section: "library", sectionTitle: tr`媒体库`, label: tr`在后台定期检查文件`, keys: [tr`移动硬盘`, tr`网络位置`] },
  { section: "library", sectionTitle: tr`媒体库`, label: tr`相同版本已在库中`, desc: tr`下载前检查`, keys: [tr`查重`, tr`重复`, tr`跳过`, tr`覆盖`] },
  { section: "library", sectionTitle: tr`媒体库`, label: tr`库中有其他画质或编码的版本`, desc: tr`下载前检查`, keys: [tr`查重`, tr`重复`, tr`跳过`, tr`覆盖`] },
  { section: "library", sectionTitle: tr`媒体库`, label: tr`库中有记录但文件缺失`, desc: tr`下载前检查`, keys: [tr`查重`, tr`重复`, tr`跳过`, tr`覆盖`] },
  { section: "library", sectionTitle: tr`媒体库`, label: tr`文件所在的磁盘未接入`, desc: tr`下载前检查`, keys: [tr`查重`, tr`重复`, tr`跳过`, tr`覆盖`] },
  { section: "network", sectionTitle: tr`网络`, label: tr`代理`, keys: ["proxy"] },
  { section: "network", sectionTitle: tr`网络`, label: tr`备用下载节点`, desc: tr`B 站给出的地址都连不上时使用`, keys: ["CDN", tr`镜像`] },
  { section: "network", sectionTitle: tr`网络`, label: "User-Agent", keys: ["UA", tr`浏览器标识`] },
  { section: "network", sectionTitle: tr`网络`, label: tr`同时进行的接口请求数`, keys: [tr`并发`, tr`风控`] },
  { section: "mcp", sectionTitle: tr`AI 助手`, label: tr`允许 AI 客户端连接正在运行的程序`, keys: ["MCP", "AI", "Claude", "Cursor", tr`端口`, tr`运行状态`] },
  { section: "mcp", sectionTitle: tr`AI 助手`, label: tr`只允许 AI 查看`, keys: ["MCP", tr`只读`] },
  { section: "mcp", sectionTitle: tr`AI 助手`, label: tr`允许 AI 读取历史记录和稍后再看`, keys: ["MCP", tr`隐私`] },
  { section: "mcp", sectionTitle: tr`AI 助手`, label: tr`客户端配置`, keys: ["MCP", "AI", "Claude", "Cursor", "JSON", tr`访问令牌`] },
  { section: "advanced", sectionTitle: tr`高级`, label: tr`配置文件`, desc: tr`导出、导入、恢复默认设置，打开配置文件夹`, keys: [tr`备份设置`, tr`导入配置`, tr`导出配置`, tr`重置`] },
  { section: "account", sectionTitle: tr`账号`, label: tr`登录账号`, keys: [tr`登录`, tr`退出`, tr`账号`] },
  { section: "advanced", sectionTitle: tr`高级`, label: "FFmpeg", desc: tr`用于合并视频和音频` },
  { section: "advanced", sectionTitle: tr`高级`, label: tr`同时进行的合并数`, keys: [tr`并行合并`, "FFmpeg"] },
  { section: "advanced", sectionTitle: tr`高级`, label: tr`诊断`, desc: tr`自检、日志、诊断包`, keys: [tr`日志`, tr`诊断信息`] },
  { section: "about", sectionTitle: tr`关于`, label: tr`版本与开源许可`, keys: ["about", tr`版本`, tr`更新`, "GPL"] },
];

const settingProvider: Provider = {
  group: "setting",
  label: tr`设置`,
  search: (q) =>
    q
      ? rank(SETTINGS.filter((x) => x.when?.() ?? true), q, (x) => [x.label, x.desc ?? "", ...(x.keys ?? []), x.sectionTitle]).map((x) => ({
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
  label: tr`标签页`,
  search: (q) =>
    q
      ? rank(useParse.getState().sessions, q, (x) => [x.title, ...x.sources.map((s) => s.upName)]).map((x) => ({
          id: `tab-${x.id}`,
          group: "tab" as const,
          title: x.title,
          sub: tr`${x.sources.length > 1 ? tr`${x.sources.length} 个来源` : (x.sources[0]?.kindLabel ?? "")} · ${[...leaves(x)].length} 项`,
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
  label: tr`解析结果`,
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
      cover: it.cover,
      run: () => {
        useParse.getState().setActive(sess.id);
        // 多P稿件定位到它的第一个分P
        useUi.getState().setSearchFocus({ kind: "parseItem", sessionId: sess.id, itemId: it.parts?.[0].id ?? it.id });
        useUi.getState().setPage("parse");
      },
    }));
  },
};

// ---------------------------------------------------------------- 下载任务、媒体库

const taskProvider: Provider = {
  group: "task",
  label: tr`下载任务`,
  search: (q) =>
    q
      ? rank(useDownloads.getState().tasks, q, (t) => [t.title]).map((t) => ({
          id: `task-${t.id}`,
          group: "task" as const,
          title: t.title,
          sub: [t.kind, t.quality].filter(Boolean).join(" · "),
          icon: "task",
          run: () => {
            useUi.getState().setSearchFocus({ kind: "task", id: t.id });
            useUi.getState().setPage("downloads");
          },
        }))
      : [],
};


const FOLDER_LABEL: Record<FolderKind, string> = { favorites: tr`收藏夹`, collected_favorites: tr`订阅的收藏夹`, season: tr`订阅的合集` };

/** 登录账号的收藏夹、订阅与追番：选中后在新标签页中解析 */
const favoriteProvider: Provider = {
  group: "favorite",
  label: tr`收藏`,
  async: true,
  search: async (q) => {
    if (!q || !useApp.getState().auth?.logged_in) return [];
    await useAccount.getState().loadFolders();
    const { folders, follows } = useAccount.getState();
    const all = [
      ...(folders ?? []).map((f) => ({ id: `${f.kind}-${f.id}`, title: f.title, sub: tr`${FOLDER_LABEL[f.kind]} · ${f.media_count} 个内容`, owner: f.owner ?? "", url: f.url })),
      ...Object.values(follows)
        .flatMap((x) => x?.entries ?? [])
        .map((f) => ({ id: `ss-${f.season_id}`, title: f.title, sub: f.season_type, owner: "", url: f.url })),
    ];
    return rank(all, q, (x) => [x.title, x.owner]).map((x) => ({
      id: `fav-${x.id}`,
      group: "favorite" as const,
      title: x.title,
      sub: x.sub,
      icon: "star",
      run: () => {
        void useParse
          .getState()
          .openUrl(x.url)
          .catch((e: unknown) => console.warn("无法开始解析", e));
        useUi.getState().setPage("parse");
      },
    }));
  },
};

/** 媒体库：core 的 `library.works`，与媒体库页面同一套匹配（作品与分集的标题、UP 主） */
const libraryProvider: Provider = {
  group: "library",
  label: tr`媒体库`,
  async: true,
  search: async (q) => {
    if (!q) return [];
    const page = await library.works({ text: q, limit: 20 });
    return page.works.map((w) => ({
      id: `lib-${w.work_id}`,
      group: "library" as const,
      title: w.title,
      sub: [workLabel(w), countLabel(w), w.uploader, w.status === "complete" ? undefined : STATE_LABEL[w.status]].filter(Boolean).join(" · "),
      cover: w.cover || undefined,
      icon: w.cover ? undefined : "library",
      run: () => {
        useUi.getState().setSearchFocus({ kind: "library", id: w.work_id });
        useUi.getState().setPage("library");
      },
    }));
  },
};

/** 按"返回快慢"排列：先到的在上，后到的追加在下方 */
export const PROVIDERS: Provider[] = [commandProvider, settingProvider, tabProvider, parseItemProvider, taskProvider, libraryProvider, favoriteProvider];

/** 输入里的链接与编号（可以是带标题的分享文案），由 core 识别 */
export async function linkResult(q: string): Promise<SearchResult | null> {
  if (!q) return null;
  const links = await parse.findLinks(q);
  if (!links.length) return null;
  return {
    id: "link",
    group: "link",
    title: links.length > 1 ? tr`解析 ${links.length} 个链接` : tr`解析 ${links[0]}`,
    sub: tr`在新标签页中解析`,
    icon: "link",
    run: () => {
      void useParse
        .getState()
        .openUrl(links.join("\n"))
        .catch((e: unknown) => console.warn("无法开始解析", e));
      useUi.getState().setPage("parse");
    },
  };
}

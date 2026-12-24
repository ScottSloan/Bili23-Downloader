/**
 * 界面状态（ADR-008：前端只持有视图状态、选中状态、表单草稿和动画状态）。
 * 纯界面偏好（主题风格、明暗、强调色、卡片样式、导航栏、动效、默认视图、列配置）持久化到 `ui.json`。
 */
import { create } from "zustand";
import { createJSONStorage, persist } from "zustand/middleware";
import type { DesktopPrefs, LinkKind } from "../core/types.gen";
import type { WorkSort } from "../core/types.gen";
import type { CardStyle, ColorMode, DirectionId } from "../theme/directions";
import { uiPrefsStorage } from "./uiPrefsStorage";

export type Page = "parse" | "downloads" | "library" | "naming" | "settings";
export type ViewMode = "cards" | "tree";
export type MotionPref = "system" | "reduce" | "full";
/** 全局搜索选中某一项后，目标页面要定位的对象（页面挂载后读取并清空） */
export type SearchFocus =
  | { kind: "setting"; section: string; label: string }
  | { kind: "library"; id: string }
  | { kind: "libraryRoots" }
  | { kind: "task"; id: string }
  | { kind: "parseItem"; sessionId: string; itemId: string };
/** auto = 跟随主题风格（晴空展开、放映厅窄栏） */
export type NavStyle = "auto" | "rail" | "expanded";

export type TreeColumnKey = "order" | "title" | "flags" | "lib" | "duration" | "time" | "up";
export interface TreeColumnPref {
  key: TreeColumnKey;
  show: boolean;
}
export const DEFAULT_TREE_COLUMNS: TreeColumnPref[] = [
  { key: "order", show: true },
  { key: "title", show: true },
  { key: "flags", show: true },
  { key: "lib", show: true },
  { key: "duration", show: true },
  { key: "time", show: true },
  { key: "up", show: false },
];
/** 桌面行为（托盘、窗口、通知）的默认值，与宿主的 `DesktopPrefs::default` 相同 */
const DEFAULT_DESKTOP: DesktopPrefs = {
  close_action: "ask",
  silent_start: false,
  remember_window: false,
  always_on_top: false,
  notify: false,
  mica: false,
};
/** 列表视图按哪一列排序；null 是原来的顺序 */
/** 一条解析记录（新标签页里列出，点一下重新解析）：只是界面上的输入历史，不是解析结果 */
export interface RecentParse {
  title: string;
  kind: LinkKind | null;
  url: string;
  time: number;
}

/** 解析记录最多保留的条数 */
const HISTORY_MAX = 300;

/** 下载列表的排序依据 */
/** 媒体库页的显示方式 */
export interface LibraryView {
  view: "wall" | "list";
  /** 不归并为作品，每个条目各成一项 */
  flat: boolean;
  sort: WorkSort;
  reverse: boolean;
}
export type DownloadSort = { key: "created" | "title" | "size" | "progress"; dir: "asc" | "desc" };

export type SortState = { key: TreeColumnKey; dir: "asc" | "desc" } | null;

interface UiState {
  page: Page;
  direction: DirectionId;
  mode: ColorMode | "system";
  motion: MotionPref;
  /** 自定义强调色（#RRGGBB）；null 表示用主题风格的默认色 */
  accent: string | null;
  /** auto = 跟随主题风格 */
  cardStyle: CardStyle | "auto";
  navStyle: NavStyle;
  /** 解析结果的默认视图（设置 → 解析）；新开的标签用它，页面上临时切换不影响默认值 */
  defaultView: ViewMode;
  /** 列表视图显示哪些列、按什么顺序（2.x 的 parse_list_column）；标题列不能隐藏 */
  treeColumns: TreeColumnPref[];
  /** 首次启动告知已经看过 */
  /** 同意过的使用条款版本（dialogs/Policies.tsx 的 TERMS_VERSION），0 表示还没有同意 */
  acceptedTerms: number;
  setAcceptedTerms: (v: number) => void;
  firstRunSeen: boolean;
  /** 解析记录（新的在前），起始页列出最近几条 */
  recentParses: RecentParse[];
  /** 是否保留解析记录（2.x 的 parse_history） */
  keepHistory: boolean;
  /** 界面缩放（2.x 的 display_scaling），1 为系统的大小 */
  zoom: number;
  downloadSort: DownloadSort;
  libraryView: LibraryView;
  /** 点"下载"时先弹出下载选项（2.x 的习惯；可以在对话框或设置里关掉） */
  askDownloadOptions: boolean;
  /** 回到窗口时识别剪贴板中的链接并解析（2.x 的 monitor_clipboard，默认关闭） */
  clipboardWatch: boolean;
  /** 剪贴板里的链接解析完，直接弹出下载选项（2.x 的 show_download_confirmation_dialog） */
  clipboardOptions: boolean;
  /** 批量解析、加载指定页之后直接加入下载（2.x 的 auto_add_to_download_list） */
  autoDownload: boolean;
  /** 未登录时，下载音视频之前先确认（2.x #544） */
  confirmAnonymous: boolean;
  /** 桌面行为：宿主启动时也直接从 `ui.json` 读（src-tauri/src/desktop），改字段名要两边一起改 */
  desktop: DesktopPrefs;
  /** 检测到旧版时不再提示卸载 */
  legacyPromptOff: boolean;
  loginOpen: boolean;
  appearanceOpen: boolean;
  /** 下载按钮的"飞入"提示计数（每次建任务 +1，导航上的下载入口会弹跳一下） */
  downloadPulse: number;
  searchFocus: SearchFocus | null;
  setSearchFocus: (f: SearchFocus | null) => void;
  setPage: (p: Page) => void;
  setDirection: (d: DirectionId) => void;
  setMode: (m: ColorMode | "system") => void;
  setMotion: (m: MotionPref) => void;
  setAccent: (a: string | null) => void;
  setCardStyle: (c: CardStyle | "auto") => void;
  setNavStyle: (n: NavStyle) => void;
  setDefaultView: (v: ViewMode) => void;
  setTreeColumns: (c: TreeColumnPref[]) => void;
  setFirstRunSeen: () => void;
  /** 记一条最近解析（同一个链接只留最新的一条） */
  addRecentParse: (r: RecentParse) => void;
  removeRecentParse: (url: string) => void;
  clearRecentParses: () => void;
  setKeepHistory: (v: boolean) => void;
  setZoom: (v: number) => void;
  setDownloadSort: (v: Partial<DownloadSort>) => void;
  setLibraryView: (v: Partial<LibraryView>) => void;
  setAskDownloadOptions: (v: boolean) => void;
  setClipboardWatch: (v: boolean) => void;
  setClipboardOptions: (v: boolean) => void;
  setAutoDownload: (v: boolean) => void;
  setConfirmAnonymous: (v: boolean) => void;
  setDesktop: (patch: Partial<DesktopPrefs>) => void;
  setLegacyPromptOff: () => void;
  setLoginOpen: (v: boolean) => void;
  setAppearanceOpen: (v: boolean) => void;
  pulseDownload: () => void;
}

export const useUi = create<UiState>()(
  persist(
    (set) => ({
      page: "parse",
      direction: "cinema",
      mode: "system",
      motion: "system",
      accent: null,
      cardStyle: "auto",
      navStyle: "auto",
      defaultView: "cards",
      treeColumns: DEFAULT_TREE_COLUMNS,
      acceptedTerms: 0,
      firstRunSeen: false,
      recentParses: [],
      keepHistory: true,
      zoom: 1,
      downloadSort: { key: "created", dir: "desc" },
      libraryView: { view: "wall", flat: false, sort: "added", reverse: false },
      askDownloadOptions: true,
      clipboardWatch: false,
      clipboardOptions: false,
      autoDownload: false,
      confirmAnonymous: true,
      desktop: DEFAULT_DESKTOP,
      legacyPromptOff: false,
      loginOpen: false,
      appearanceOpen: false,
      downloadPulse: 0,
      searchFocus: null,
      setSearchFocus: (searchFocus) => set({ searchFocus }),
      setPage: (page) => set({ page }),
      setDirection: (direction) => set({ direction }),
      setMode: (mode) => set({ mode }),
      setMotion: (motion) => set({ motion }),
      setAccent: (accent) => set({ accent }),
      setCardStyle: (cardStyle) => set({ cardStyle }),
      setNavStyle: (navStyle) => set({ navStyle }),
      setDefaultView: (defaultView) => set({ defaultView }),
      setTreeColumns: (treeColumns) => set({ treeColumns }),
      setAcceptedTerms: (acceptedTerms) => set({ acceptedTerms }),
      setFirstRunSeen: () => set({ firstRunSeen: true }),
      addRecentParse: (r) =>
        set((s) => (s.keepHistory ? { recentParses: [r, ...s.recentParses.filter((x) => x.url !== r.url)].slice(0, HISTORY_MAX) } : s)),
      removeRecentParse: (url) => set((s) => ({ recentParses: s.recentParses.filter((x) => x.url !== url) })),
      setKeepHistory: (keepHistory) => set(keepHistory ? { keepHistory } : { keepHistory, recentParses: [] }),
      setZoom: (zoom) => set({ zoom }),
      setDownloadSort: (v) => set((s) => ({ downloadSort: { ...s.downloadSort, ...v } })),
      setLibraryView: (v) => set((s) => ({ libraryView: { ...s.libraryView, ...v } })),
      clearRecentParses: () => set({ recentParses: [] }),
      setAskDownloadOptions: (askDownloadOptions) => set({ askDownloadOptions }),
      setClipboardWatch: (clipboardWatch) => set({ clipboardWatch }),
      setClipboardOptions: (clipboardOptions) => set({ clipboardOptions }),
      setAutoDownload: (autoDownload) => set({ autoDownload }),
      setConfirmAnonymous: (confirmAnonymous) => set({ confirmAnonymous }),
      setDesktop: (patch) => set((s) => ({ desktop: { ...s.desktop, ...patch } })),
      setLegacyPromptOff: () => set({ legacyPromptOff: true }),
      setLoginOpen: (loginOpen) => set({ loginOpen }),
      setAppearanceOpen: (appearanceOpen) => set({ appearanceOpen }),
      pulseDownload: () => set((s) => ({ downloadPulse: s.downloadPulse + 1 })),
    }),
    {
      name: "ui",
      version: 1,
      storage: createJSONStorage(() => uiPrefsStorage),
      partialize: (s) => ({
        direction: s.direction,
        mode: s.mode,
        motion: s.motion,
        accent: s.accent,
        cardStyle: s.cardStyle,
        navStyle: s.navStyle,
        defaultView: s.defaultView,
        treeColumns: s.treeColumns,
        acceptedTerms: s.acceptedTerms,
        firstRunSeen: s.firstRunSeen,
        recentParses: s.recentParses,
        keepHistory: s.keepHistory,
        zoom: s.zoom,
        downloadSort: s.downloadSort,
        libraryView: s.libraryView,
        askDownloadOptions: s.askDownloadOptions,
        clipboardWatch: s.clipboardWatch,
        clipboardOptions: s.clipboardOptions,
        autoDownload: s.autoDownload,
        confirmAnonymous: s.confirmAnonymous,
        desktop: s.desktop,
        legacyPromptOff: s.legacyPromptOff,
      }),
      // 默认只合并第一层：以后给 desktop 加字段时，旧文件里没有的要用默认值
      merge: (saved, current) => {
        const s = (saved ?? {}) as Partial<UiState>;
        return { ...current, ...s, desktop: { ...current.desktop, ...s.desktop } };
      },
    },
  ),
);

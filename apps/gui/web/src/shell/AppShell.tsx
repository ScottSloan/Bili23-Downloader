/**
 * 主框架：自绘标题栏（全局搜索框）+ 左侧导航 + 内容区。
 * - 搜索框放在标题栏中央：搜索媒体库、下载、收藏、设置和功能；粘贴链接回车即解析（新开标签页，不覆盖旧结果）；
 * - 导航：默认跟随主题风格——晴空、简约默认展开（带文字），放映厅默认窄栏（图标在上、文字在下，
 *   延续 2.x 的 MSFluentWindow 习惯）；可在设置中固定为其中一种；
 *   窗口窄于 1100px 时一律收成窄栏（借鉴竞品 B）。
 */
import { useEffect, useState } from "react";
import {
  Avatar,
  Button,
  CounterBadge,
  Toaster,
  Tooltip,
  makeStyles,
  mergeClasses,
  tokens,
  useRestoreFocusTarget,
} from "@fluentui/react-components";
import {
  ArrowDownload24Filled,
  ArrowDownload24Regular,
  Library24Filled,
  Library24Regular,
  Search24Filled,
  Search24Regular,
  Settings24Filled,
  Settings24Regular,
  Color20Regular,
  Desktop20Regular,
  WeatherMoon20Regular,
  WeatherSunny20Regular,
} from "@fluentui/react-icons";
import { AnimatePresence, motion } from "motion/react";
import { useApp, useDownloads, useLoggedIn, useUi, type Page } from "../store";
import { GlobalSearch } from "../search/GlobalSearch";
import { TrafficLightsSpace, WindowsButtons, dragRegion, usePlatform } from "./WindowControls";
import { layoutSpring, pageVariants, popSpring } from "../theme/motion";
import { ParsePage } from "../pages/parse/ParsePage";
import { DownloadsPage } from "../pages/downloads/DownloadsPage";
import { LibraryPage } from "../pages/library/LibraryPage";
import { NamingPage } from "../pages/naming/NamingPage";
import { SettingsPage } from "../pages/settings/SettingsPage";
import { AppearanceDrawer } from "./AppearanceDrawer";
import { StatusBanner } from "./StatusBanner";
import { NoticeCenter } from "./NoticeCenter";
import { useClipboardWatch } from "./useClipboardWatch";
import { useDesktopSync } from "./useDesktopSync";
import { CloseDialog } from "../dialogs/CloseDialog";
import { LegacyDialog } from "../dialogs/LegacyDialog";
import { LoginDialog } from "../dialogs/LoginDialog";
import { UpdateDialog } from "../dialogs/UpdateDialog";
import { FirstRunDialog } from "../dialogs/FirstRunDialog";
import { TermsDialog } from "../dialogs/Policies";
import { AppMark } from "../components/AppMark";
import { PAGE_PAD } from "../components/PageTitle";
import { TOASTER_ID } from "../components/toaster";
import { getDirection } from "../theme/directions";
import { useEffective } from "../theme/context";
import { coverUrl } from "../core/cover";
import { tr } from "../i18n";

const useStyles = makeStyles({
  root: {
    height: "100%",
    display: "grid",
    gridTemplateRows: "44px 1fr",
    gridTemplateColumns: "auto 1fr",
    gridTemplateAreas: `"title title" "nav main"`,
    color: tokens.colorNeutralForeground1,
    fontFamily: tokens.fontFamilyBase,
  },
  title: {
    gridArea: "title",
    display: "grid",
    gridTemplateColumns: "1fr minmax(280px, 560px) 1fr",
    alignItems: "center",
    paddingLeft: "14px",
    gap: "12px",
    userSelect: "none",
  },
  brand: { display: "flex", alignItems: "center", gap: "10px", fontSize: tokens.fontSizeBase300, fontWeight: tokens.fontWeightSemibold, whiteSpace: "nowrap", minWidth: 0, overflow: "hidden" },
  titleRight: { display: "flex", justifyContent: "flex-end", alignItems: "center", gap: "2px", height: "100%" },
  lightsGap: { marginRight: "8px" },
  nav: {
    gridArea: "nav",
    display: "flex",
    flexDirection: "column",
    padding: "4px 6px 10px",
    gap: "4px",
  },
  navRail: { width: "76px", alignItems: "stretch" },
  navPill: { width: "196px" },
  navItem: {
    position: "relative",
    border: "none",
    background: "transparent",
    color: tokens.colorNeutralForeground2,
    cursor: "pointer",
    borderRadius: "var(--b23-r-m)",
    fontFamily: "inherit",
    ":hover": { background: "var(--b23-inset)", color: tokens.colorNeutralForeground1 },
  },
  navItemRail: {
    display: "flex",
    flexDirection: "column",
    alignItems: "center",
    gap: "2px",
    padding: "8px 0 6px",
    fontSize: tokens.fontSizeBase100,
  },
  navItemPill: {
    display: "flex",
    alignItems: "center",
    gap: "12px",
    padding: "9px 12px",
    fontSize: tokens.fontSizeBase300,
  },
  navItemActive: { color: tokens.colorNeutralForeground1, fontWeight: tokens.fontWeightSemibold },
  navIndicator: {
    position: "absolute",
    background: "var(--b23-brand)",
    borderRadius: "3px",
  },
  navActiveBg: {
    position: "absolute",
    inset: 0,
    borderRadius: "var(--b23-r-m)",
    background: "var(--b23-inset-hover)",
    zIndex: 0,
  },
  spacer: { flex: 1 },
  main: {
    gridArea: "main",
    background: "var(--b23-canvas)",
    borderTopLeftRadius: "var(--b23-r-xl)",
    borderTop: "1px solid var(--b23-stroke)",
    borderLeft: "1px solid var(--b23-stroke)",
    overflow: "hidden",
    position: "relative",
  },
  page: { position: "absolute", inset: 0, display: "flex", flexDirection: "column" },
  // ---- 侧栏贯通布局（简约，macOS 风格）----
  rootSidebar: { gridTemplateRows: "52px 1fr", gridTemplateAreas: `"nav title" "nav main"` },
  navSidebar: { background: "var(--b23-app)", borderRight: "1px solid var(--b23-stroke)", padding: "0 10px 10px", gap: "2px" },
  sideBrand: { height: "52px", display: "flex", alignItems: "center", gap: "10px", padding: "0 6px", fontSize: tokens.fontSizeBase300, fontWeight: tokens.fontWeightSemibold, flexShrink: 0 },
  sideLink: { marginBottom: "10px" },
  titleSidebar: {
    gridTemplateColumns: "minmax(0,1fr) auto",
    background: "var(--b23-canvas)",
    borderBottom: "1px solid var(--b23-stroke)",
    paddingLeft: `${PAGE_PAD.x}px`,
  },
  pageTitle: { fontSize: tokens.fontSizeBase400, fontWeight: tokens.fontWeightSemibold, display: "flex", alignItems: "center", gap: "16px", minWidth: 0 },
  pageTitleText: { margin: 0, fontSize: "inherit", fontWeight: "inherit", whiteSpace: "nowrap", flexShrink: 0 },
  // 窗口变窄时由搜索框让出宽度，标题不折行
  pageTitleSearch: { flex: "1 1 0", minWidth: 0, maxWidth: "520px", fontWeight: tokens.fontWeightRegular },
  mainSidebar: { borderTopLeftRadius: 0, borderTop: "none", borderLeft: "none" },
});

const PAGE_TITLE: Record<Page, string> = { parse: tr`解析`, downloads: tr`下载`, library: tr`媒体库`, naming: tr`设置 › 命名规则`, settings: tr`设置` };

const NAV: { id: Page; label: string; icon: React.ReactElement; iconOn: React.ReactElement }[] = [
  { id: "parse", label: tr`解析`, icon: <Search24Regular />, iconOn: <Search24Filled /> },
  { id: "library", label: tr`媒体库`, icon: <Library24Regular />, iconOn: <Library24Filled /> },
  { id: "downloads", label: tr`下载`, icon: <ArrowDownload24Regular />, iconOn: <ArrowDownload24Filled /> },
];
// 命名规则不在导航栏：它是设置的子页面（设置 → 命名 → 命名规则），打开时导航栏高亮"设置"

function useWide() {
  const [wide, setWide] = useState(() => innerWidth >= 1100);
  useEffect(() => {
    const on = () => setWide(innerWidth >= 1100);
    addEventListener("resize", on);
    return () => removeEventListener("resize", on);
  }, []);
  return wide;
}

/** 界面偏好（ui.json）是否已经读进来：读完之前不判断“首次启动” */
function useHydrated() {
  const [hydrated, setHydrated] = useState(() => useUi.persist.hasHydrated());
  useEffect(() => useUi.persist.onFinishHydration(() => setHydrated(true)), []);
  return hydrated;
}

export function AppShell() {
  const s = useStyles();
  const hydrated = useHydrated();
  useClipboardWatch();
  useDesktopSync(hydrated);
  const page = useUi((x) => x.page);
  const setPage = useUi((x) => x.setPage);
  const navStyle = useUi((x) => x.navStyle);
  const dir = getDirection(useUi((x) => x.direction));
  const mode = useUi((x) => x.mode);
  const setMode = useUi((x) => x.setMode);
  const loggedIn = useLoggedIn();
  const auth = useApp((x) => x.auth);
  const accountName = auth?.uname ?? tr`账号`;
  const setLoginOpen = useUi((x) => x.setLoginOpen);
  const setSearchFocus = useUi((x) => x.setSearchFocus);
  const setAppearanceOpen = useUi((x) => x.setAppearanceOpen);
  const pulse = useUi((x) => x.downloadPulse);
  // 徽标只数"正在下载 / 合并中"的任务，排队的不算，避免长期显示 99+
  const active = useDownloads((x) => x.tasks.filter((t) => t.status === "downloading" || t.status === "merging").length);
  const wide = useWide();
  // 展开式导航只在窗口足够宽时生效，窄窗口一律收成窄栏（借鉴竞品 B）
  const pill = (navStyle === "auto" ? dir.nav === "expanded" : navStyle === "expanded") && wide;
  const sidebar = dir.layout === "sidebar";
  const mac = usePlatform() === "mac";

  const isDark = useEffective().mode === "dark";
  // 抽屉、对话框关闭后，焦点回到打开它的按钮
  const returnFocus = useRestoreFocusTarget();

  // 已登录：打开设置里的账号一节（退出登录在那里）；未登录：扫码登录
  const openAccount = () => {
    if (!loggedIn) return setLoginOpen(true);
    setSearchFocus({ kind: "setting", section: "account", label: tr`登录账号` });
    setPage("settings");
  };

  const navButton = (n: (typeof NAV)[number]) => {
    const on = page === n.id || (n.id === "settings" && page === "naming");
    return (
      <button
        key={n.id}
        className={mergeClasses(s.navItem, pill ? s.navItemPill : s.navItemRail, on && s.navItemActive)}
        onClick={() => setPage(n.id)}
        data-nav={n.id}
        aria-current={on ? "page" : undefined}
      >
        {on && (
          <motion.span layoutId="nav-active" className={s.navActiveBg} transition={layoutSpring}>
            {dir.navIndicator && <span className={s.navIndicator} style={{ left: 0, top: pill ? "25%" : "30%", bottom: pill ? "25%" : "30%", width: 3 }} />}
          </motion.span>
        )}
        <span style={{ position: "relative", zIndex: 1, display: "flex", flexDirection: pill ? "row" : "column", alignItems: "center", gap: pill ? 12 : 2 }}>
          <motion.span
            key={n.id === "downloads" ? pulse : 0}
            initial={n.id === "downloads" && pulse ? { scale: 1.35, y: -3 } : false}
            animate={{ scale: 1, y: 0 }}
            transition={popSpring}
            style={{ display: "grid", position: "relative" }}
          >
            {on ? n.iconOn : n.icon}
            {n.id === "downloads" && active > 0 && (
              <CounterBadge
                count={active}
                overflowCount={99}
                size="small"
                color="brand"
                style={{ position: "absolute", top: -6, right: pill ? -10 : -14 }}
              />
            )}
          </motion.span>
          <span>{n.label}</span>
        </span>
      </button>
    );
  };

  const search = <GlobalSearch className={mergeClasses(sidebar && pill && s.sideLink)} compact={sidebar && pill} />;

  const controls = (
    <div className={s.titleRight}>
      <NoticeCenter />
      <Tooltip content={tr`外观`} relationship="label">
        <Button appearance="subtle" icon={<Color20Regular />} onClick={() => setAppearanceOpen(true)} {...returnFocus} />
      </Tooltip>
      {/* 明暗：点一下在 跟随系统（默认，电脑图标）→ 浅色 → 深色 之间轮换；图标显示当前选择 */}
      <Tooltip
        content={tr`明暗：${mode === "system" ? tr`跟随系统（当前${isDark ? tr`深色` : tr`浅色`}）` : mode === "dark" ? tr`深色` : tr`浅色`}，点击切换为${mode === "system" ? tr`浅色` : mode === "light" ? tr`深色` : tr`跟随系统`}`}
        relationship="label"
      >
        <Button
          appearance="subtle"
          icon={mode === "system" ? <Desktop20Regular /> : mode === "dark" ? <WeatherMoon20Regular /> : <WeatherSunny20Regular />}
          onClick={() => setMode(mode === "system" ? "light" : mode === "light" ? "dark" : "system")}
        />
      </Tooltip>
      {/* 窗口按钮跟随平台而不是主题：Windows 在右上角，macOS 是左上角的红绿灯 */}
      {mac ? <span style={{ width: 10 }} /> : (
        <>
          <span style={{ width: 8 }} />
          <WindowsButtons />
        </>
      )}
    </div>
  );

  return (
    <div className={mergeClasses(s.root, sidebar && s.rootSidebar)}>
      {sidebar ? (
        <header className={mergeClasses(s.title, s.titleSidebar)} {...dragRegion}>
          <div className={s.pageTitle} {...dragRegion}>
            <h1 className={s.pageTitleText}>{PAGE_TITLE[page]}</h1>
            {!pill && <div className={s.pageTitleSearch}>{search}</div>}
          </div>
          {controls}
        </header>
      ) : (
        <header className={s.title} {...dragRegion}>
          <div className={s.brand} {...dragRegion}>
            {mac && <TrafficLightsSpace className={s.lightsGap} />}
            <AppMark size={22} />
            {/* 窄窗口里搜索框两侧放不下名字，只留标志 */}
            {wide && "Bili23 Downloader"}
          </div>
          {search}
          {controls}
        </header>
      )}

      <nav className={mergeClasses(s.nav, pill ? s.navPill : s.navRail, sidebar && s.navSidebar)} aria-label={tr`主导航`}>
        {sidebar && (
          <div className={s.sideBrand} style={pill ? undefined : { justifyContent: "center", padding: 0 }} {...dragRegion}>
            {/* macOS：侧栏顶部只放红绿灯，应用名由系统菜单栏显示 */}
            {mac ? <TrafficLightsSpace /> : <AppMark size={22} />}
            {!mac && pill && "Bili23 Downloader"}
          </div>
        )}
        {sidebar && pill && search}
        {NAV.map(navButton)}
        <div className={s.spacer} />
        <button
          className={mergeClasses(s.navItem, pill ? s.navItemPill : s.navItemRail)}
          onClick={openAccount}
          {...returnFocus}
          title={loggedIn && !pill ? accountName : undefined}
        >
          <Avatar
            size={pill ? 24 : 32}
            name={loggedIn ? accountName : undefined}
            image={loggedIn && auth?.face ? { src: coverUrl(auth.face, "small") } : undefined}
            color={loggedIn ? "colorful" : "neutral"}
            aria-hidden
          />
          {pill ? <span>{loggedIn ? accountName : tr`登录`}</span> : <span>{loggedIn ? tr`账号` : tr`登录`}</span>}
        </button>
        {navButton({ id: "settings", label: tr`设置`, icon: <Settings24Regular />, iconOn: <Settings24Filled /> })}
      </nav>

      <main className={mergeClasses(s.main, sidebar && s.mainSidebar)}>
        <StatusBanner />
        <AnimatePresence mode="wait" initial={false}>
          <motion.div key={page} className={s.page} variants={pageVariants} initial="initial" animate="animate" exit="exit">
            {page === "parse" && <ParsePage />}
            {page === "downloads" && <DownloadsPage />}
            {page === "library" && <LibraryPage />}
            {page === "naming" && <NamingPage />}
            {page === "settings" && <SettingsPage />}
          </motion.div>
        </AnimatePresence>
      </main>

      <Toaster toasterId={TOASTER_ID} position="bottom-end" offset={{ vertical: 72 }} />
      <AppearanceDrawer />
      <LoginDialog />
      <TermsDialog hydrated={hydrated} />
      <FirstRunDialog hydrated={hydrated} />
      <UpdateDialog />
      <LegacyDialog hydrated={hydrated} />
      <CloseDialog />
    </div>
  );
}

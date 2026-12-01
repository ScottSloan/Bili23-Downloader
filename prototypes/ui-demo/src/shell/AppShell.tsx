/**
 * 主框架：自绘标题栏（全局链接框）+ 左侧导航 + 内容区。
 * - 链接框放在标题栏中央，任何页面都能粘贴解析（借鉴命令面板），解析结果总是新开标签，不覆盖旧结果；
 * - 导航：默认跟随主题风格——晴空用带文字的展开式（取自"樱桃汽水"初稿），放映厅用"图标在上、文字在下"的窄栏
 *   （延续 2.x 的 MSFluentWindow 习惯）；可在设置中固定为其中一种；
 *   窗口窄于 1100px 时一律收成窄栏（借鉴竞品 B）。
 */
import { useEffect, useRef, useState } from "react";
import {
  Avatar,
  Button,
  CounterBadge,
  Input,
  Toaster,
  Popover,
  PopoverSurface,
  PopoverTrigger,
  Tooltip,
  makeStyles,
  mergeClasses,
  tokens,
} from "@fluentui/react-components";
import {
  ArrowDownload24Filled,
  ArrowDownload24Regular,
  Library24Filled,
  Library24Regular,
  Link20Regular,
  Rename24Filled,
  Rename24Regular,
  Search24Filled,
  Search24Regular,
  Star24Filled,
  Star24Regular,
  Settings24Filled,
  Settings24Regular,
  Color20Regular,
  WeatherMoon20Regular,
  WeatherSunny20Regular,
  Subtract16Regular,
  Square16Regular,
  Dismiss16Regular,
} from "@fluentui/react-icons";
import { AnimatePresence, motion } from "motion/react";
import { useDownloads, useParse, useUi, type Page } from "../store";
import { pageVariants } from "../theme/motion";
import { ParsePage } from "../pages/parse/ParsePage";
import { DownloadsPage } from "../pages/downloads/DownloadsPage";
import { LibraryPage } from "../pages/library/LibraryPage";
import { NamingPage } from "../pages/naming/NamingPage";
import { SettingsPage } from "../pages/settings/SettingsPage";
import { DemoPanel } from "./DemoPanel";
import { FavoritesPanel } from "./FavoritesPanel";
import { LoginDialog } from "../dialogs/LoginDialog";
import { FirstRunDialog } from "../dialogs/FirstRunDialog";
import { AppMark } from "../components/AppMark";
import { TOASTER_ID } from "../components/toaster";
import { getDirection } from "../theme/directions";
import { useEffective } from "../theme/context";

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
  brand: { display: "flex", alignItems: "center", gap: "10px", fontSize: tokens.fontSizeBase300, fontWeight: tokens.fontWeightSemibold },
  titleRight: { display: "flex", justifyContent: "flex-end", alignItems: "center", gap: "2px", height: "100%" },
  winBtn: {
    width: "46px",
    height: "100%",
    display: "grid",
    placeItems: "center",
    color: tokens.colorNeutralForeground2,
    ":hover": { background: tokens.colorSubtleBackgroundHover },
  },
  winClose: { ":hover": { background: "#C42B1C", color: "#fff" } },
  // 解析栏：比标题栏深一层的底色 + 细描边，一眼能看出是输入框
  linkBox: {
    width: "100%",
    backgroundColor: "var(--b23-inset)",
    border: "1px solid var(--b23-stroke)",
    borderRadius: "var(--b23-r-m)",
    ":hover": { backgroundColor: "var(--b23-inset-hover)" },
    ":focus-within": { backgroundColor: "var(--b23-card)" },
  },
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
    ":hover": { background: tokens.colorSubtleBackgroundHover, color: tokens.colorNeutralForeground1 },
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
    background: tokens.colorSubtleBackgroundSelected,
    zIndex: 0,
  },
  navInner: { position: "relative", zIndex: 1, display: "contents" },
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
  sideLabel: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3, padding: "4px 10px 4px", fontWeight: tokens.fontWeightSemibold },
  titleSidebar: {
    gridTemplateColumns: "minmax(0,1fr) auto",
    background: "var(--b23-canvas)",
    borderBottom: "1px solid var(--b23-stroke)",
    paddingLeft: "20px",
  },
  pageTitle: { fontSize: tokens.fontSizeBase400, fontWeight: tokens.fontWeightSemibold, display: "flex", alignItems: "center", gap: "16px", minWidth: 0 },
  mainSidebar: { borderTopLeftRadius: 0, borderTop: "none", borderLeft: "none" },
  navItemNeutral: { ":hover": { background: "rgba(127,127,127,.12)" } },
});

const PAGE_TITLE: Record<Page, string> = { parse: "解析", downloads: "下载", library: "媒体库", naming: "命名规则", settings: "设置" };

const NAV: { id: Page; label: string; icon: React.ReactElement; iconOn: React.ReactElement }[] = [
  { id: "parse", label: "解析", icon: <Search24Regular />, iconOn: <Search24Filled /> },
  { id: "downloads", label: "下载", icon: <ArrowDownload24Regular />, iconOn: <ArrowDownload24Filled /> },
  { id: "library", label: "媒体库", icon: <Library24Regular />, iconOn: <Library24Filled /> },
  { id: "naming", label: "命名规则", icon: <Rename24Regular />, iconOn: <Rename24Filled /> },
];

function useWide() {
  const [wide, setWide] = useState(() => innerWidth >= 1100);
  useEffect(() => {
    const on = () => setWide(innerWidth >= 1100);
    addEventListener("resize", on);
    return () => removeEventListener("resize", on);
  }, []);
  return wide;
}

export function AppShell() {
  const s = useStyles();
  const page = useUi((x) => x.page);
  const setPage = useUi((x) => x.setPage);
  const navStyle = useUi((x) => x.navStyle);
  const dir = getDirection(useUi((x) => x.direction));
  const setMode = useUi((x) => x.setMode);
  const loggedIn = useUi((x) => x.loggedIn);
  const setLoginOpen = useUi((x) => x.setLoginOpen);
  const setDemoPanelOpen = useUi((x) => x.setDemoPanelOpen);
  const pulse = useUi((x) => x.downloadPulse);
  const openUrl = useParse((x) => x.openUrl);
  // 徽标只数"正在下载 / 合并中"的任务，排队的不算，避免长期显示 99+
  const active = useDownloads((x) => x.tasks.filter((t) => t.status === "downloading" || t.status === "merging").length);
  const tick = useDownloads((x) => x.tick);
  const wide = useWide();
  // 展开式导航只在窗口足够宽时生效，窄窗口一律收成窄栏（借鉴竞品 B）
  const pill = (navStyle === "auto" ? dir.nav === "expanded" : navStyle === "expanded") && wide;
  const sidebar = dir.layout === "sidebar";
  const [link, setLink] = useState("");
  const [favOpen, setFavOpen] = useState(false);
  const linkRef = useRef<HTMLInputElement>(null);

  // 模拟下载进度推进
  useEffect(() => {
    const t = setInterval(tick, 600);
    return () => clearInterval(t);
  }, [tick]);

  // Ctrl+L 聚焦链接框
  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "l") {
        e.preventDefault();
        linkRef.current?.focus();
      }
    };
    addEventListener("keydown", on);
    return () => removeEventListener("keydown", on);
  }, []);

  const submit = () => {
    const v = link.trim();
    if (!v) return;
    openUrl(v);
    setLink("");
    setPage("parse");
  };

  const isDark = useEffective().mode === "dark";

  const navButton = (n: (typeof NAV)[number] | { id: Page; label: string; icon: React.ReactElement; iconOn: React.ReactElement }) => {
    const on = page === n.id;
    return (
      <button
        key={n.id}
        className={mergeClasses(s.navItem, pill ? s.navItemPill : s.navItemRail, on && s.navItemActive, !dir.navIndicator && s.navItemNeutral)}
        onClick={() => setPage(n.id)}
        data-nav={n.id}
        aria-current={on ? "page" : undefined}
      >
        {on && (
          <motion.span layoutId="nav-active" className={s.navActiveBg} transition={{ type: "spring", stiffness: 500, damping: 40 }}>
            {dir.navIndicator && (
              <span
                className={s.navIndicator}
                style={pill ? { left: 0, top: "25%", bottom: "25%", width: 3 } : { left: 0, top: "30%", bottom: "30%", width: 3 }}
              />
            )}
          </motion.span>
        )}
        <span style={{ position: "relative", zIndex: 1, display: "flex", flexDirection: pill ? "row" : "column", alignItems: "center", gap: pill ? 12 : 2 }}>
          <motion.span
            key={n.id === "downloads" ? pulse : 0}
            initial={n.id === "downloads" && pulse ? { scale: 1.35, y: -3 } : false}
            animate={{ scale: 1, y: 0 }}
            transition={{ type: "spring", stiffness: 420, damping: 14 }}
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

  // "收藏"不是页面，是弹出面板：列出账号自己的收藏夹等，点一项在新标签中解析（延续 2.x 的 Flyout）
  const favButton = (
    <Popover open={favOpen} onOpenChange={(_, d) => setFavOpen(d.open)} positioning={{ position: "after", align: "top", offset: 10 }}>
      <PopoverTrigger disableButtonEnhancement>
        <button
          className={mergeClasses(s.navItem, pill ? s.navItemPill : s.navItemRail, favOpen && s.navItemActive, !dir.navIndicator && s.navItemNeutral)}
          aria-expanded={favOpen}
          aria-haspopup="dialog"
        >
          {favOpen && <span className={s.navActiveBg} />}
          <span style={{ position: "relative", zIndex: 1, display: "flex", flexDirection: pill ? "row" : "column", alignItems: "center", gap: pill ? 12 : 2 }}>
            {favOpen ? <Star24Filled /> : <Star24Regular />}
            <span>收藏</span>
          </span>
        </button>
      </PopoverTrigger>
      <PopoverSurface style={{ padding: 12 }}>
        <FavoritesPanel onDone={() => setFavOpen(false)} />
      </PopoverSurface>
    </Popover>
  );

  const linkInput = (
    <Input
      ref={linkRef}
      className={mergeClasses(s.linkBox, sidebar && pill && s.sideLink)}
      value={link}
      onChange={(_, d) => setLink(d.value)}
      onKeyDown={(e) => e.key === "Enter" && submit()}
      contentBefore={<Link20Regular />}
      contentAfter={<span style={{ fontSize: 11, opacity: 0.6, whiteSpace: "nowrap" }}>{link ? "回车解析" : "Ctrl+L"}</span>}
      placeholder={sidebar && pill ? "粘贴链接解析" : "粘贴链接、BV 号、ep 号、收藏夹或 UP 主空间，回车在新标签解析"}
      appearance="filled-darker"
      size="medium"
    />
  );

  const controls = (
    <div className={s.titleRight}>
      <Tooltip content="外观：主题风格、强调色、卡片样式（Demo 控制台）" relationship="label">
        <Button appearance="subtle" icon={<Color20Regular />} onClick={() => setDemoPanelOpen(true)} />
      </Tooltip>
      <Tooltip content={isDark ? "切换为浅色" : "切换为深色"} relationship="label">
        <Button appearance="subtle" icon={isDark ? <WeatherSunny20Regular /> : <WeatherMoon20Regular />} onClick={() => setMode(isDark ? "light" : "dark")} />
      </Tooltip>
      <span style={{ width: 8 }} />
      {/* 窗口按钮只是示意，跟随平台而不是主题：Windows 在右上角（Tauri 自绘），macOS 用系统红绿灯（侧栏左上角） */}
      <span className={s.winBtn} title="最小化（示意）">
        <Subtract16Regular />
      </span>
      <span className={s.winBtn} title="最大化（示意）">
        <Square16Regular />
      </span>
      <span className={mergeClasses(s.winBtn, s.winClose)} title="关闭（示意）">
        <Dismiss16Regular />
      </span>
    </div>
  );

  return (
    <div className={mergeClasses(s.root, sidebar && s.rootSidebar)}>
      {sidebar ? (
        <header className={mergeClasses(s.title, s.titleSidebar)}>
          <div className={s.pageTitle}>
            {PAGE_TITLE[page]}
            {!pill && <div style={{ width: "min(520px, 100%)", fontWeight: 400 }}>{linkInput}</div>}
          </div>
          {controls}
        </header>
      ) : (
        <header className={s.title}>
          <div className={s.brand}>
            <AppMark size={22} />
            Bili23 Downloader
          </div>
          {linkInput}
          {controls}
        </header>
      )}

      <nav className={mergeClasses(s.nav, pill ? s.navPill : s.navRail, sidebar && s.navSidebar)} aria-label="主导航">
        {sidebar && (
          <div className={s.sideBrand} style={pill ? undefined : { justifyContent: "center", padding: 0 }}>
            <AppMark size={22} />
            {pill && "Bili23 Downloader"}
          </div>
        )}
        {sidebar && pill && linkInput}
        {sidebar && pill && <div className={s.sideLabel}>下载器</div>}
        {navButton(NAV[0])}
        {favButton}
        {NAV.slice(1).map(navButton)}
        <div className={s.spacer} />
        <button
          className={mergeClasses(s.navItem, pill ? s.navItemPill : s.navItemRail)}
          onClick={() => setLoginOpen(true)}
          title={loggedIn ? "账号：示例用户（已登录）" : "未登录，点击扫码登录"}
        >
          <Avatar
            size={pill ? 28 : 32}
            name={loggedIn ? "示例用户" : undefined}
            color={loggedIn ? "colorful" : "neutral"}
            badge={loggedIn ? { status: "available" } : undefined}
          />
          {pill ? <span>{loggedIn ? "示例用户" : "登录"}</span> : <span>{loggedIn ? "账号" : "登录"}</span>}
        </button>
        {navButton({ id: "settings", label: "设置", icon: <Settings24Regular />, iconOn: <Settings24Filled /> })}
      </nav>

      <main className={mergeClasses(s.main, sidebar && s.mainSidebar)}>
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
      <DemoPanel />
      <LoginDialog />
      <FirstRunDialog />
    </div>
  );
}

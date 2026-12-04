/**
 * 媒体库（主推功能）：海报墙 / 列表两种视图，文件状态（文件缺失 / 未接入）、变体、媒体库文件夹未找到时的提示与重新指定位置
 * （草案 03；L2 的海报墙与元数据刷新在 P6，demo 先把样子定下来）。
 */
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  Badge,
  Button,
  DrawerBody,
  DrawerHeader,
  DrawerHeaderTitle,
  MessageBar,
  MessageBarActions,
  MessageBarBody,
  MessageBarTitle,
  Menu,
  MenuItemRadio,
  MenuList,
  MenuPopover,
  MenuTrigger,
  OverlayDrawer,
  SearchBox,
  Text,
  Tooltip,
  makeStyles,
  mergeClasses,
  tokens,
  useRestoreFocusTarget,
} from "@fluentui/react-components";
import {
  Add20Regular,
  ArrowSync20Regular,
  Dismiss24Regular,
  DocumentDismiss16Regular,
  Filter20Regular,
  FolderOpen20Regular,
  Grid20Regular,
  Library24Regular,
  PlugDisconnected16Regular,
  Search24Regular,
  TextBulletListTree20Regular,
  ArrowRouting20Regular,
} from "@fluentui/react-icons";
import { motion } from "motion/react";
import { FILE_STATE_LABEL, ROOTS, makeLibrary, workState, type FileState, type LibraryWork } from "../../mock/library";
import { fmtBytes } from "../../mock/rand";
import { Cover } from "../../components/Cover";
import { EmptyHint } from "../../components/EmptyHint";
import { ViewSwitch } from "../../components/ViewSwitch";
import { useSurfaceMotion } from "../../theme/context";
import { enter } from "../../theme/motion";
import { PAGE_PAD, PageTitle, SCROLL_PAD_RIGHT } from "../../components/PageTitle";
import { useUi } from "../../store";

const useStyles = makeStyles({
  root: { display: "flex", flexDirection: "column", height: "100%" },
  // 标题与工具并成一行；这一行高 30px（视图切换），标题行高 28px，上内边距减去 1px，标题与其他页面同高
  head: { padding: `${PAGE_PAD.top - 1}px ${PAGE_PAD.x}px 10px`, display: "flex", alignItems: "center", gap: "8px", flexWrap: "wrap" },
  heading: { display: "flex", alignItems: "baseline", gap: "12px", whiteSpace: "nowrap" },
  tools: { marginLeft: "auto", display: "flex", alignItems: "center", gap: "8px" },
  search: { width: "clamp(120px, 16vw, 200px)" },
  iconGroup: { display: "flex", gap: "2px" },
  filterOn: {
    backgroundColor: "var(--b23-brand-soft)",
    color: "var(--b23-brand-fg)",
    ":hover": { backgroundColor: "var(--b23-brand-soft)", color: "var(--b23-brand-fg)" },
  },
  notice: { padding: `0 ${PAGE_PAD.x}px 10px` },
  scroll: { flex: 1, overflow: "auto", scrollbarGutter: "stable", padding: `4px ${SCROLL_PAD_RIGHT}px 24px ${PAGE_PAD.x}px` },
  grid: { display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(150px, 1fr))", gap: "18px 16px" },
  poster: { cursor: "pointer", display: "grid", gap: "6px", background: "transparent", border: "none", padding: 0, textAlign: "left", color: "inherit", fontFamily: "inherit" },
  posterImg: { aspectRatio: "3 / 4", borderRadius: "var(--b23-r-l)", overflow: "hidden", boxShadow: "var(--b23-shadow)", position: "relative" },
  posterTitle: { fontSize: tokens.fontSizeBase300, fontWeight: tokens.fontWeightSemibold, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  muted: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3 },
  stateDot: { position: "absolute", top: "8px", right: "8px" },
  table: { width: "100%", borderCollapse: "separate", borderSpacing: "0 4px", fontSize: tokens.fontSizeBase300 },
  tr: { background: "var(--b23-card)", cursor: "pointer", ":hover": { background: "var(--b23-card-hover)" } },
  td: { padding: "8px 10px", ":first-child": { borderRadius: "var(--b23-r-m) 0 0 var(--b23-r-m)" }, ":last-child": { borderRadius: "0 var(--b23-r-m) var(--b23-r-m) 0" } },
  rowHead: { display: "flex", alignItems: "center", gap: "10px" },
  thumb: { width: "30px", height: "40px", borderRadius: "var(--b23-r-s)", overflow: "hidden", flexShrink: 0 },
  // 整行都能点；标题是按钮，键盘从这里打开
  rowTitle: {
    padding: 0,
    border: "none",
    background: "transparent",
    color: "inherit",
    fontFamily: "inherit",
    fontSize: "inherit",
    fontWeight: tokens.fontWeightSemibold,
    textAlign: "left",
    cursor: "pointer",
    borderRadius: "var(--b23-r-s)",
    ":focus-visible": { outline: `2px solid ${tokens.colorStrokeFocus2}`, outlineOffset: "2px" },
  },
  badge: { flexShrink: 0, whiteSpace: "nowrap" },
  work: { display: "flex", gap: "16px", marginBottom: "16px" },
  workCover: { alignSelf: "flex-start", width: "120px", aspectRatio: "3 / 4", borderRadius: "var(--b23-r-l)", overflow: "hidden", flexShrink: 0 },
  workInfo: { flex: 1, minWidth: 0, display: "grid", gap: "6px", alignContent: "start", justifyItems: "start" },
  workActions: { display: "flex", gap: "6px", flexWrap: "wrap", marginTop: "6px" },
  path: { overflowWrap: "anywhere" },
  file: { flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  entry: { display: "grid", gap: "4px", padding: "10px 0", borderBottom: "1px solid var(--b23-stroke)" },
  variant: { display: "flex", alignItems: "center", gap: "8px", fontSize: tokens.fontSizeBase200 },
});

type BadState = Exclude<FileState, "present">;

// 图标与解析页的库内状态一致
const STATE_BADGE: Record<BadState, { color: "warning" | "informative" | "subtle"; icon?: React.ReactElement }> = {
  missing: { color: "warning", icon: <DocumentDismiss16Regular style={{ width: 12, height: 12 }} /> },
  unreachable: { color: "informative", icon: <PlugDisconnected16Regular style={{ width: 12, height: 12 }} /> },
  unknown: { color: "subtle" },
};

/** 文件状态徽标：只标不正常的，文件都在就不显示 */
function StateBadge({ state, text }: { state: BadState; text?: string }) {
  const s = useStyles();
  return (
    <Badge className={s.badge} appearance="filled" color={STATE_BADGE[state].color} icon={STATE_BADGE[state].icon} size="small" shape="rounded">
      {text ?? FILE_STATE_LABEL[state]}
    </Badge>
  );
}

/** 整个作品的状态：只缺其中几项时写明缺几项，免得以为整部都没了 */
function WorkBadge({ w }: { w: LibraryWork }) {
  const st = workState(w);
  if (st === "present") return null;
  const lost = w.entries.filter((e) => e.variants.some((v) => v.state === "missing")).length;
  return <StateBadge state={st} text={st === "missing" && lost < w.entries.length ? `缺 ${lost} 项` : undefined} />;
}

export function LibraryPage() {
  const s = useStyles();
  const works = useMemo(makeLibrary, []);
  const [view, setView] = useState<"wall" | "list">("wall");
  const [filter, setFilter] = useState<"all" | FileState>("all");
  const [q, setQ] = useState("");
  // 抽屉里的作品在关闭后仍保留，离场动画期间内容不会先消失
  const [work, setWork] = useState<LibraryWork | null>(null);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const surfaceMotion = useSurfaceMotion();
  // 抽屉关闭后，焦点回到打开它的作品
  const returnFocus = useRestoreFocusTarget();
  const show = useCallback((w: LibraryWork) => {
    setWork(w);
    setDrawerOpen(true);
  }, []);
  const [checking, setChecking] = useState(false);
  // 海报只在进入页面时错峰进场；之后因搜索、筛选、切换视图重新出现时直接显示
  const [entered, setEntered] = useState(false);
  useEffect(() => {
    const id = setTimeout(() => setEntered(true), 600);
    return () => clearTimeout(id);
  }, []);
  const searchFocus = useUi((x) => x.searchFocus);
  const setSearchFocus = useUi((x) => x.setSearchFocus);
  // 全局搜索选中某个作品：直接打开它的详情
  useEffect(() => {
    if (searchFocus?.kind !== "library") return;
    const w = works.find((x) => x.id === searchFocus.id);
    setSearchFocus(null);
    if (w) show(w);
  }, [searchFocus, setSearchFocus, works, show]);
  const offline = works.filter((w) => w.root === ROOTS[1].path).length;
  const ql = q.trim().toLowerCase();
  const searchBox = useRef<HTMLInputElement>(null);
  // 换了搜索词、筛选或视图就是另一份列表，从头看起
  const scroller = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (scroller.current) scroller.current.scrollTop = 0;
  }, [ql, filter, view]);
  const shown = works.filter((w) => (filter === "all" || workState(w) === filter) && w.title.toLowerCase().includes(ql));
  const totalSize = works.reduce((n, w) => n + w.entries.reduce((m, e) => m + e.variants.reduce((k, v) => k + v.size, 0), 0), 0);
  const missing = works.filter((w) => workState(w) === "missing").length;
  const workDir = work ? `${work.root}\\${work.title}` : "";

  const check = () => {
    // demo：模拟一次检查，图标旋转约 1.6 秒；P5 中旋转到 core 的文件检查结束
    if (checking) return;
    setChecking(true);
    setTimeout(() => setChecking(false), 1600);
  };
  const checkIcon = <ArrowSync20Regular className={checking ? "b23-spin" : undefined} />;
  const relocate = (
    <Button size="small" icon={<ArrowRouting20Regular />}>
      重新指定位置
    </Button>
  );

  return (
    <div className={s.root}>
      <div className={s.head}>
        <div className={s.heading}>
          <PageTitle>媒体库</PageTitle>
          <span className={s.muted}>
            {works.length} 个作品 · {works.reduce((n, w) => n + w.entries.length, 0)} 个条目 · {fmtBytes(totalSize)}
          </span>
        </div>
        <div className={s.tools}>
          <SearchBox
            ref={searchBox}
            size="small"
            className={s.search}
            value={q}
            onChange={(_, d) => setQ(d.value)}
            placeholder="搜索作品"
            aria-label="搜索作品"
            dismiss={{ "aria-label": "清空" }}
          />
          <div className={s.iconGroup}>
            {/* 按文件状态筛选：只有图标；正在筛选时按钮变为强调色，悬停提示写明当前条件 */}
            <Menu
              checkedValues={{ state: [filter] }}
              onCheckedValueChange={(_, d) => setFilter((d.checkedItems[0] ?? "all") as typeof filter)}
              positioning={{ align: "end" }}
            >
              <MenuTrigger disableButtonEnhancement>
                <Tooltip content={filter === "all" ? "筛选" : `筛选：${FILE_STATE_LABEL[filter]}`} relationship="label">
                  <Button size="small" appearance="subtle" className={filter === "all" ? undefined : s.filterOn} icon={<Filter20Regular />} />
                </Tooltip>
              </MenuTrigger>
              <MenuPopover>
                <MenuList>
                  <MenuItemRadio name="state" value="all" secondaryContent={works.length}>
                    全部
                  </MenuItemRadio>
                  <MenuItemRadio name="state" value="missing" secondaryContent={missing}>
                    {FILE_STATE_LABEL.missing}
                  </MenuItemRadio>
                  <MenuItemRadio name="state" value="unreachable" secondaryContent={offline}>
                    {FILE_STATE_LABEL.unreachable}
                  </MenuItemRadio>
                </MenuList>
              </MenuPopover>
            </Menu>
            <Tooltip content={checking ? "正在检查文件…" : "检查文件"} relationship="label">
              <Button size="small" appearance="subtle" icon={checkIcon} aria-busy={checking} onClick={check} />
            </Tooltip>
          </div>
          <ViewSwitch
            value={view}
            onChange={setView}
            options={[
              { value: "wall", label: "海报墙", icon: <Grid20Regular /> },
              { value: "list", label: "列表", icon: <TextBulletListTree20Regular /> },
            ]}
          />
          <Button size="small" appearance="primary" icon={<Add20Regular />}>
            添加文件夹
          </Button>
        </div>
      </div>
      {offline > 0 && (
        <div className={s.notice}>
          <MessageBar intent="warning">
            <MessageBarBody>
              <MessageBarTitle>{ROOTS[1].path}</MessageBarTitle>
              未找到，请检查路径是否存在或重新指定位置。
            </MessageBarBody>
            <MessageBarActions>{relocate}</MessageBarActions>
          </MessageBar>
        </div>
      )}
      <div ref={scroller} className={s.scroll}>
        {shown.length === 0 ? (
          ql || filter !== "all" ? (
            <EmptyHint
              icon={<Search24Regular />}
              text="没有找到匹配的作品"
              action={
                <Button
                  onClick={() => {
                    setQ("");
                    setFilter("all");
                    // 这个按钮随提示一起消失，焦点放到搜索框上
                    searchBox.current?.focus();
                  }}
                >
                  清除搜索和筛选
                </Button>
              }
            />
          ) : (
            <EmptyHint
              icon={<Library24Regular />}
              text="媒体库还是空的"
              action={
                <Button appearance="primary" icon={<Add20Regular />}>
                  添加文件夹
                </Button>
              }
            />
          )
        ) : view === "wall" ? (
          <div className={s.grid}>
            {shown.map((w, i) => (
              <motion.button
                key={w.id}
                className={s.poster}
                onClick={() => show(w)}
                {...returnFocus}
                initial={entered ? false : { opacity: 0, y: 10 }}
                animate={{ opacity: 1, y: 0, transition: { ...enter, delay: entered ? 0 : Math.min(i, 16) * 0.02 } }}
                whileHover={{ y: -4 }}
              >
                <div className={s.posterImg}>
                  <Cover seed={w.coverSeed} ratio="poster" dim={workState(w) === "unreachable"} />
                  <span className={s.stateDot}>
                    <WorkBadge w={w} />
                  </span>
                </div>
                <div className={s.posterTitle} title={w.title}>
                  {w.title}
                </div>
                <div className={s.muted}>{[w.kind, w.kind !== "单个视频" && `${w.entries.length} 项`, w.year].filter(Boolean).join(" · ")}</div>
              </motion.button>
            ))}
          </div>
        ) : (
          <table className={s.table}>
            <thead>
              <tr className={s.muted} style={{ textAlign: "left" }}>
                <th scope="col" className={s.td}>
                  作品
                </th>
                <th scope="col" className={s.td}>
                  类型
                </th>
                <th scope="col" className={s.td}>
                  条目
                </th>
                <th scope="col" className={s.td}>
                  位置
                </th>
              </tr>
            </thead>
            <tbody>
              {shown.map((w) => (
                <tr key={w.id} className={s.tr} onClick={() => show(w)}>
                  <td className={s.td}>
                    <span className={s.rowHead}>
                      <span className={s.thumb}>
                        <Cover seed={w.coverSeed} ratio="poster" dim={workState(w) === "unreachable"} />
                      </span>
                      <button
                        type="button"
                        className={s.rowTitle}
                        {...returnFocus}
                        onClick={(e) => {
                          e.stopPropagation();
                          show(w);
                        }}
                      >
                        {w.title}
                      </button>
                      <WorkBadge w={w} />
                    </span>
                  </td>
                  <td className={s.td}>{w.kind}</td>
                  <td className={s.td}>{w.entries.length}</td>
                  <td className={s.td}>
                    <span className={s.muted}>{w.root}</span>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      <OverlayDrawer open={drawerOpen} onOpenChange={(_, d) => setDrawerOpen(d.open)} position="end" size="medium" {...surfaceMotion}>
        {work && (
          <>
            <DrawerHeader>
              <DrawerHeaderTitle action={<Button appearance="subtle" icon={<Dismiss24Regular />} onClick={() => setDrawerOpen(false)} aria-label="关闭" />}>
                {work.title}
              </DrawerHeaderTitle>
            </DrawerHeader>
            <DrawerBody>
              <div className={s.work}>
                <div className={s.workCover}>
                  <Cover seed={work.coverSeed} ratio="poster" dim={workState(work) === "unreachable"} />
                </div>
                <div className={s.workInfo}>
                  <Text>
                    {work.kind} · {work.up} · {work.year}
                  </Text>
                  <span className={mergeClasses(s.muted, s.path)}>{workDir}</span>
                  <WorkBadge w={work} />
                  {/* 只给当前状态下用得上的操作：未接入时先重新指定位置，文件都在时不必指定 */}
                  <div className={s.workActions}>
                    {workState(work) === "unreachable" && relocate}
                    <Button size="small" icon={<FolderOpen20Regular />} disabled={workState(work) === "unreachable"}>
                      打开文件夹
                    </Button>
                    <Button size="small" icon={checkIcon} aria-busy={checking} onClick={check}>
                      检查文件
                    </Button>
                    {workState(work) === "missing" && relocate}
                  </div>
                </div>
              </div>
              {work.entries.map((e) => (
                <div key={e.id} className={s.entry}>
                  <Text>{e.title}</Text>
                  {e.variants.map((v) => (
                    <div key={v.label} className={s.variant}>
                      <Badge className={s.badge} appearance="outline" color="informative" size="small" shape="rounded">
                        {v.label}
                      </Badge>
                      {/* 未接入由上面的作品徽标说明一次，不在每个文件上重复 */}
                      {(v.state === "missing" || v.state === "unknown") && <StateBadge state={v.state} />}
                      <span className={mergeClasses(s.muted, s.badge)}>{fmtBytes(v.size)}</span>
                      <span className={mergeClasses(s.muted, s.file)} title={v.path}>
                        {v.path.startsWith(`${workDir}\\`) ? v.path.slice(workDir.length + 1) : v.path}
                      </span>
                      {v.state === "missing" && (
                        <Button size="small" appearance="subtle">
                          查找文件
                        </Button>
                      )}
                    </div>
                  ))}
                </div>
              ))}
            </DrawerBody>
          </>
        )}
      </OverlayDrawer>
    </div>
  );
}

/**
 * 媒体库（草案 03，L1）：海报墙 / 列表两种视图，条目状态（部分下载 / 文件缺失 / 未接入）、各版本与文件、
 * 媒体库文件夹未找到时的提示与重新指定位置；检查文件、查找移走的文件、收编已有下载、移除记录都交给 core。
 * L1 的条目是单个来源键，没有作品层级与封面（L2 的海报墙与元数据刷新在 P6）。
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
  Spinner,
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
  Delete20Regular,
} from "@fluentui/react-icons";
import { motion } from "motion/react";
import { ask } from "@tauri-apps/plugin-dialog";
import { library as libApi } from "../../core/api";
import { errorText } from "../../core/errors";
import type { CheckScope, FileState, ItemDetail, ItemStatus, LibraryListItem, RevealTarget, RootView, VariantView } from "../../core/types.gen";
import { VIDEO_QUALITY_LABEL } from "../../model/quality";
import { fmtBytes, fmtTime, fmtWhen } from "../../util/format";
import { pickDirectory } from "../../components/DirPicker";
import { useNotify } from "../../components/notify";
import { useLibrary } from "../../store/library";
import { RelocateDialog } from "./RelocateDialog";
import { Cover } from "../../components/Cover";
import { EmptyHint } from "../../components/EmptyHint";
import { ViewSwitch } from "../../components/ViewSwitch";
import { useSurfaceMotion } from "../../theme/context";
import { enter } from "../../theme/motion";
import { PAGE_PAD, PageTitle, SCROLL_PAD_RIGHT } from "../../components/PageTitle";
import { useUi } from "../../store";
import { tr } from "../../i18n";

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

/** 条目与文件状态在界面上的四种：完整、部分、文件缺失、磁盘未接入 */
type BadState = Exclude<ItemStatus, "complete">;

const STATE_LABEL: Record<ItemStatus, string> = {
  complete: tr`完整`,
  partial: tr`部分下载`,
  missing: tr`文件缺失`,
  unreachable: tr`未接入`,
};
const FILE_STATE_LABEL: Record<FileState, string> = {
  present: tr`存在`,
  changed: tr`已改动`,
  missing: tr`文件缺失`,
  unreachable: tr`未接入`,
  unknown: tr`未检查`,
};
const CONTENT_LABEL: Record<string, string> = { ugc: tr`视频`, pgc: tr`番剧`, cheese: tr`课程`, lesson: tr`课程`, audio: tr`音频` };

// 图标与解析页的库内状态一致
const STATE_BADGE: Record<BadState, { color: "warning" | "informative" | "subtle"; icon?: React.ReactElement }> = {
  missing: { color: "warning", icon: <DocumentDismiss16Regular style={{ width: 12, height: 12 }} /> },
  unreachable: { color: "informative", icon: <PlugDisconnected16Regular style={{ width: 12, height: 12 }} /> },
  partial: { color: "subtle" },
};

/** 状态徽标：只标不正常的，完整时不显示 */
function StateBadge({ state, text }: { state: ItemStatus; text?: string }) {
  const s = useStyles();
  if (state === "complete") return null;
  return (
    <Badge className={s.badge} appearance="filled" color={STATE_BADGE[state].color} icon={STATE_BADGE[state].icon} size="small" shape="rounded">
      {text ?? STATE_LABEL[state]}
    </Badge>
  );
}

function variantLabel(v: VariantView): string {
  const p = v.profile;
  const q = p.video_quality ? (VIDEO_QUALITY_LABEL[p.video_quality as keyof typeof VIDEO_QUALITY_LABEL] ?? p.video_quality) : undefined;
  return [q, p.video_codec, p.audio_quality, p.container?.toUpperCase(), p.kind === "attachments_only" ? tr`仅附加内容` : undefined].filter(Boolean).join(" · ") || tr`默认`;
}

export function LibraryPage() {
  const s = useStyles();
  const items = useLibrary((x) => x.items);
  const roots = useLibrary((x) => x.roots);
  const loadError = useLibrary((x) => x.loadError);
  const checking = useLibrary((x) => x.checking);
  const notify = useNotify();
  const [view, setView] = useState<"wall" | "list">("wall");
  const [filter, setFilter] = useState<"all" | BadState>("all");
  const [q, setQ] = useState("");
  // 抽屉里的条目在关闭后仍保留，离场动画期间内容不会先消失
  const [item, setItem] = useState<LibraryListItem | null>(null);
  const [detail, setDetail] = useState<ItemDetail | null>(null);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [relocating, setRelocating] = useState<RootView | null>(null);
  const surfaceMotion = useSurfaceMotion();
  // 抽屉关闭后，焦点回到打开它的条目
  const returnFocus = useRestoreFocusTarget();
  useEffect(() => useLibrary.getState().init(), []);
  const loadDetail = useCallback(
    (id: string) =>
      void libApi
        .item(id)
        .then(setDetail)
        .catch((e: unknown) => notify.error(e, tr`读取条目详情失败`)),
    [notify],
  );
  const show = useCallback(
    (w: LibraryListItem) => {
      setItem(w);
      setDetail(null);
      setDrawerOpen(true);
    },
    [],
  );
  // 列表刷新后（检查文件、查找文件等结束），打开着的详情也重读
  const openId = drawerOpen ? item?.item_id : undefined;
  useEffect(() => {
    if (openId) loadDetail(openId);
  }, [items, openId, loadDetail]);
  // 海报只在进入页面时错峰进场；之后因搜索、筛选、切换视图重新出现时直接显示
  const [entered, setEntered] = useState(false);
  useEffect(() => {
    const id = setTimeout(() => setEntered(true), 600);
    return () => clearTimeout(id);
  }, []);
  const searchFocus = useUi((x) => x.searchFocus);
  const setSearchFocus = useUi((x) => x.setSearchFocus);
  // 全局搜索选中某个条目：直接打开它的详情
  useEffect(() => {
    if (searchFocus?.kind !== "library") return;
    const w = items.find((x) => x.item_id === searchFocus.id);
    if (!w) return;
    setSearchFocus(null);
    show(w);
  }, [searchFocus, setSearchFocus, items, show]);
  const ql = q.trim().toLowerCase();
  const searchBox = useRef<HTMLInputElement>(null);
  // 换了搜索词、筛选或视图就是另一份列表，从头看起
  const scroller = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (scroller.current) scroller.current.scrollTop = 0;
  }, [ql, filter, view]);
  const shown = useMemo(() => items.filter((w) => (filter === "all" || w.status === filter) && w.title.toLowerCase().includes(ql)), [items, filter, ql]);
  const count = (st: BadState) => items.filter((w) => w.status === st).length;
  const offlineRoots = roots.filter((r) => r.reachable === false);

  const run = (p: Promise<unknown>, what: string) => void p.catch((e: unknown) => notify.error(e, what));
  const check = (scope: CheckScope = { scope: "all" }) => run(useLibrary.getState().check(scope), tr`检查文件失败`);
  const adopt = async () => {
    const dir = await pickDirectory(tr`选择已有下载所在的文件夹`);
    if (!dir) return;
    run(
      useLibrary
        .getState()
        .adopt(dir)
        .then(() => notify.info(tr`已收编文件夹里的下载`, dir, "success")),
      tr`收编文件夹失败`,
    );
  };
  const findMoved = async (w: LibraryListItem) => {
    const dir = await pickDirectory(tr`在哪个文件夹里查找移走的文件？`);
    if (dir) run(useLibrary.getState().findMoved({ scope: "items", item_ids: [w.item_id] }, dir), tr`查找文件失败`);
  };
  const reveal = (target: RevealTarget) => run(libApi.reveal(target), tr`无法打开所在文件夹`);
  const removeRecord = async (w: LibraryListItem) => {
    const ok = await ask(tr`从媒体库中移除“${w.title}”的记录？已下载的文件会保留。`, { title: tr`移除记录`, kind: "warning", okLabel: tr`移除`, cancelLabel: tr`取消` });
    if (!ok) return;
    run(
      libApi.removeRecords([w.item_id], "none").then(() => {
        setDrawerOpen(false);
        return useLibrary.getState().reload();
      }),
      tr`移除记录失败`,
    );
  };
  const checkIcon = <ArrowSync20Regular className={checking ? "b23-spin" : undefined} />;

  return (
    <div className={s.root}>
      <div className={s.head}>
        <div className={s.heading}>
          <PageTitle>{tr`媒体库`}</PageTitle>
          <span className={s.muted}>
            {tr`${items.length} 个条目 · ${roots.length} 个文件夹`}
          </span>
        </div>
        <div className={s.tools}>
          <SearchBox
            ref={searchBox}
            size="small"
            className={s.search}
            value={q}
            onChange={(_, d) => setQ(d.value)}
            placeholder={tr`搜索条目`}
            aria-label={tr`搜索条目`}
            dismiss={{ "aria-label": tr`清空` }}
          />
          <div className={s.iconGroup}>
            {/* 按状态筛选：只有图标；正在筛选时按钮变为强调色，悬停提示写明当前条件 */}
            <Menu checkedValues={{ state: [filter] }} onCheckedValueChange={(_, d) => setFilter((d.checkedItems[0] ?? "all") as typeof filter)} positioning={{ align: "end" }}>
              <MenuTrigger disableButtonEnhancement>
                <Tooltip content={filter === "all" ? tr`筛选` : tr`筛选：${STATE_LABEL[filter]}`} relationship="label">
                  <Button size="small" appearance="subtle" className={filter === "all" ? undefined : s.filterOn} icon={<Filter20Regular />} />
                </Tooltip>
              </MenuTrigger>
              <MenuPopover>
                <MenuList>
                  <MenuItemRadio name="state" value="all" secondaryContent={items.length}>
                    {tr`全部`}
                  </MenuItemRadio>
                  {(["partial", "missing", "unreachable"] as const).map((st) => (
                    <MenuItemRadio key={st} name="state" value={st} secondaryContent={count(st)}>
                      {STATE_LABEL[st]}
                    </MenuItemRadio>
                  ))}
                </MenuList>
              </MenuPopover>
            </Menu>
            <Tooltip content={checking ? tr`正在检查文件…` : tr`检查文件`} relationship="label">
              <Button size="small" appearance="subtle" icon={checkIcon} aria-busy={checking} onClick={() => check()} />
            </Tooltip>
          </div>
          <ViewSwitch
            value={view}
            onChange={setView}
            options={[
              { value: "wall", label: tr`海报墙`, icon: <Grid20Regular /> },
              { value: "list", label: tr`列表`, icon: <TextBulletListTree20Regular /> },
            ]}
          />
          <Tooltip content={tr`把一个文件夹里已有的下载收编进媒体库`} relationship="description">
            <Button size="small" appearance="primary" icon={<Add20Regular />} onClick={() => void adopt()}>
              {tr`添加文件夹`}
            </Button>
          </Tooltip>
        </div>
      </div>
      {offlineRoots.map((r) => (
        <div key={r.root_id} className={s.notice}>
          <MessageBar intent="warning">
            <MessageBarBody>
              <MessageBarTitle>{r.label ?? r.path}</MessageBarTitle>
              {tr`未找到，请检查磁盘是否接入，或重新指定位置。`}
            </MessageBarBody>
            <MessageBarActions>
              <Button size="small" icon={<ArrowRouting20Regular />} onClick={() => setRelocating(r)}>
                {tr`重新指定位置`}
              </Button>
            </MessageBarActions>
          </MessageBar>
        </div>
      ))}
      {loadError ? (
        <div className={s.notice}>
          <MessageBar intent="error">
            <MessageBarBody>{tr`读取媒体库失败：${errorText(loadError)}`}</MessageBarBody>
            <MessageBarActions>
              <Button size="small" onClick={() => void useLibrary.getState().reload()}>
                {tr`重试`}
              </Button>
            </MessageBarActions>
          </MessageBar>
        </div>
      ) : null}
      <div ref={scroller} className={s.scroll}>
        {shown.length === 0 ? (
          ql || filter !== "all" ? (
            <EmptyHint
              icon={<Search24Regular />}
              text={tr`没有找到匹配的条目`}
              action={
                <Button
                  onClick={() => {
                    setQ("");
                    setFilter("all");
                    // 这个按钮随提示一起消失，焦点放到搜索框上
                    searchBox.current?.focus();
                  }}
                >
                  {tr`清除搜索和筛选`}
                </Button>
              }
            />
          ) : (
            <EmptyHint
              icon={<Library24Regular />}
              text={tr`媒体库还是空的：下载完成的内容会登记在这里`}
              action={
                <Button appearance="primary" icon={<Add20Regular />} onClick={() => void adopt()}>
                  {tr`添加已有的下载`}
                </Button>
              }
            />
          )
        ) : view === "wall" ? (
          <div className={s.grid}>
            {shown.map((w, i) => (
              <motion.button
                key={w.item_id}
                className={s.poster}
                onClick={() => show(w)}
                {...returnFocus}
                initial={entered ? false : { opacity: 0, y: 10 }}
                animate={{ opacity: 1, y: 0, transition: { ...enter, delay: entered ? 0 : Math.min(i, 16) * 0.02 } }}
                whileHover={{ y: -4 }}
              >
                <div className={s.posterImg}>
                  {/* L1 没有封面（L2 的海报在 P6） */}
                  <Cover ratio="poster" dim={w.status === "unreachable"} />
                  <span className={s.stateDot}>
                    <StateBadge state={w.status} />
                  </span>
                </div>
                <div className={s.posterTitle} title={w.title}>
                  {w.title}
                </div>
                <div className={s.muted}>{[CONTENT_LABEL[w.content_kind], w.variant_count > 1 && tr`${w.variant_count} 个版本`, fmtWhen(w.first_added_at_ms)].filter(Boolean).join(" · ")}</div>
              </motion.button>
            ))}
          </div>
        ) : (
          <table className={s.table}>
            <thead>
              <tr className={s.muted} style={{ textAlign: "left" }}>
                <th scope="col" className={s.td}>
                  {tr`条目`}
                </th>
                <th scope="col" className={s.td}>
                  {tr`类型`}
                </th>
                <th scope="col" className={s.td}>
                  {tr`版本`}
                </th>
                <th scope="col" className={s.td}>
                  {tr`加入时间`}
                </th>
              </tr>
            </thead>
            <tbody>
              {shown.map((w) => (
                <tr key={w.item_id} className={s.tr} onClick={() => show(w)}>
                  <td className={s.td}>
                    <span className={s.rowHead}>
                      <span className={s.thumb}>
                        <Cover ratio="poster" dim={w.status === "unreachable"} />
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
                      <StateBadge state={w.status} />
                    </span>
                  </td>
                  <td className={s.td}>{CONTENT_LABEL[w.content_kind]}</td>
                  <td className={s.td}>{w.variant_count}</td>
                  <td className={s.td}>
                    <span className={s.muted}>{fmtTime(w.first_added_at_ms)}</span>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      {relocating && <RelocateDialog root={relocating} onClose={() => setRelocating(null)} onDone={() => void useLibrary.getState().reload()} />}

      <OverlayDrawer open={drawerOpen} onOpenChange={(_, d) => setDrawerOpen(d.open)} position="end" size="medium" {...surfaceMotion}>
        {item && (
          <>
            <DrawerHeader>
              <DrawerHeaderTitle action={<Button appearance="subtle" icon={<Dismiss24Regular />} onClick={() => setDrawerOpen(false)} aria-label={tr`关闭`} />}>{item.title}</DrawerHeaderTitle>
            </DrawerHeader>
            <DrawerBody>
              <div className={s.work}>
                <div className={s.workCover}>
                  <Cover ratio="poster" dim={item.status === "unreachable"} />
                </div>
                <div className={s.workInfo}>
                  <Text>
                    {tr`${CONTENT_LABEL[item.content_kind]} · ${fmtTime(item.first_added_at_ms)} 加入`}
                  </Text>
                  <span className={mergeClasses(s.muted, s.path)}>{item.source_key}</span>
                  <StateBadge state={item.status} />
                  {/* 只给当前状态下用得上的操作 */}
                  <div className={s.workActions}>
                    {item.status === "unreachable" &&
                      roots
                        .filter((r) => detail?.variants.some((v) => v.files.some((f) => f.root_id === r.root_id)))
                        .map((r) => (
                          <Button key={r.root_id} size="small" icon={<ArrowRouting20Regular />} onClick={() => setRelocating(r)}>
                            {tr`重新指定位置`}
                          </Button>
                        ))}
                    <Button size="small" icon={<FolderOpen20Regular />} disabled={item.status === "unreachable"} onClick={() => reveal({ target: "item", item_id: item.item_id })}>
                      {tr`打开文件夹`}
                    </Button>
                    <Button size="small" icon={checkIcon} aria-busy={checking} onClick={() => check({ scope: "items", item_ids: [item.item_id] })}>
                      {tr`检查文件`}
                    </Button>
                    {item.status === "missing" && (
                      <Button size="small" onClick={() => void findMoved(item)}>
                        {tr`查找文件`}
                      </Button>
                    )}
                    <Button size="small" appearance="subtle" icon={<Delete20Regular />} onClick={() => void removeRecord(item)}>
                      {tr`移除记录`}
                    </Button>
                  </div>
                </div>
              </div>
              {!detail ? (
                <Spinner size="tiny" label={tr`正在读取…`} labelPosition="after" style={{ marginTop: 12 }} />
              ) : (
                detail.variants.map((v) => (
                  <div key={v.variant_id} className={s.entry}>
                    <span className={s.variant}>
                      <Badge className={s.badge} appearance="outline" color="informative" size="small" shape="rounded">
                        {variantLabel(v)}
                      </Badge>
                      <StateBadge state={v.status} />
                      <span className={s.muted}>{tr`${fmtWhen(v.completed_at_ms)} 完成`}</span>
                    </span>
                    {v.files.map((f) => (
                      <div key={f.file_id} className={s.variant}>
                        {f.state !== "present" && (
                          <Badge className={s.badge} appearance="tint" color={f.state === "missing" ? "warning" : "subtle"} size="small" shape="rounded">
                            {FILE_STATE_LABEL[f.state]}
                          </Badge>
                        )}
                        <span className={mergeClasses(s.muted, s.badge)}>{fmtBytes(f.size)}</span>
                        <span className={mergeClasses(s.muted, s.file)} title={f.path}>
                          {f.rel_path}
                        </span>
                        {f.state === "present" && (
                          <Tooltip content={tr`在文件夹中显示`} relationship="label">
                            <Button size="small" appearance="subtle" icon={<FolderOpen20Regular />} onClick={() => reveal({ target: "file", file_id: f.file_id })} />
                          </Tooltip>
                        )}
                        {f.state === "changed" && (
                          <Button size="small" appearance="subtle" onClick={() => run(libApi.acceptChanged([f.file_id]).then(() => loadDetail(item.item_id)), tr`操作失败`)}>
                            {tr`接受改动`}
                          </Button>
                        )}
                      </div>
                    ))}
                  </div>
                ))
              )}
            </DrawerBody>
          </>
        )}
      </OverlayDrawer>
    </div>
  );
}

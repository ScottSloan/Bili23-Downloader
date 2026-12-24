/**
 * 媒体库（草案 03）：作品海报墙 / 列表、搜索、筛选、排序，作品详情在抽屉里；多选后一起检查、刷新、移除。
 * 归并、查询、检查、刷新、收编都由 core 完成，这里只显示和发起。
 */
import { useCallback, useEffect, useRef, useState } from "react";
import {
  Button,
  Menu,
  MenuDivider,
  MenuGroup,
  MenuGroupHeader,
  MenuItem,
  MenuItemRadio,
  MenuList,
  MenuPopover,
  MenuTrigger,
  MessageBar,
  MessageBarActions,
  MessageBarBody,
  ProgressBar,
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
  ArrowSortDown20Regular,
  ArrowSortUp20Regular,
  ArrowSync20Regular,
  Delete20Regular,
  Dismiss20Regular,
  DocumentSync20Regular,
  Filter20Regular,
  Folder20Regular,
  Grid20Regular,
  Library24Regular,
  MoreHorizontal20Regular,
  Search24Regular,
  SelectAllOn20Regular,
  TextBulletListTree20Regular,
} from "@fluentui/react-icons";
import { ask } from "@tauri-apps/plugin-dialog";
import { errorText } from "../../core/errors";
import type { CheckScope, ContentKind, ItemStatus, LibraryWork, MediaItemId, WorkSort } from "../../core/types.gen";
import { pickDirectory } from "../../components/DirPicker";
import { EmptyHint } from "../../components/EmptyHint";
import { useNotify } from "../../components/notify";
import { PAGE_PAD, PageTitle } from "../../components/PageTitle";
import { ViewSwitch } from "../../components/ViewSwitch";
import { useUi } from "../../store";
import { selectedCount, useLibrary, type LibraryFilter, type LibraryOpKind } from "../../store/library";
import { BAD_STATES, CONTENT_LABEL, SORT_LABEL, STATE_LABEL } from "./labels";
import { RelocateDialog } from "./RelocateDialog";
import { RemoveDialog, type RemoveTarget } from "./RemoveDialog";
import { ReportDialog, type Report } from "./ReportDialog";
import { OfflineRoot, RootsDialog, type Relocating } from "./RootsDialog";
import { WorkDrawer, type WorkActions } from "./WorkDrawer";
import { WorkGrid } from "./WorkGrid";
import { tr } from "../../i18n";

const useStyles = makeStyles({
  root: { display: "flex", flexDirection: "column", height: "100%" },
  // 标题与工具并成一行；这一行高 30px（视图切换），标题行高 28px，上内边距减去 1px，标题与其他页面同高
  head: { padding: `${PAGE_PAD.top - 1}px ${PAGE_PAD.x}px 10px`, display: "flex", alignItems: "center", gap: "8px", flexWrap: "wrap" },
  heading: { display: "flex", alignItems: "baseline", gap: "12px", whiteSpace: "nowrap" },
  tools: { marginLeft: "auto", display: "flex", alignItems: "center", gap: "8px" },
  search: { width: "clamp(120px, 16vw, 200px)" },
  iconGroup: { display: "flex", alignItems: "center", gap: "2px" },
  filterOn: {
    backgroundColor: "var(--b23-brand-soft)",
    color: "var(--b23-brand-fg)",
    ":hover": { backgroundColor: "var(--b23-brand-soft)", color: "var(--b23-brand-fg)" },
  },
  muted: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3 },
  picked: { whiteSpace: "nowrap", marginRight: "4px" },
  notice: { padding: `0 ${PAGE_PAD.x}px 10px` },
  op: { display: "flex", alignItems: "center", gap: "12px", padding: `0 ${PAGE_PAD.x}px 10px`, fontSize: tokens.fontSizeBase200, whiteSpace: "nowrap" },
  body: { flex: 1, minHeight: 0 },
});

const OP_LABEL: Record<LibraryOpKind, string> = {
  check: tr`正在检查文件`,
  refresh: tr`正在刷新信息`,
  adopt: tr`正在读取文件夹`,
  find: tr`正在查找文件`,
};
// 课堂与会员购课程都写作"课程"，用同一项筛选不了两种，分开列出
const KINDS: [ContentKind, string][] = [
  ["ugc", CONTENT_LABEL.ugc],
  ["pgc", CONTENT_LABEL.pgc],
  ["cheese", CONTENT_LABEL.cheese],
  ["lesson", tr`会员购课程`],
  ["audio", CONTENT_LABEL.audio],
];
/** 超过这么多条目时，刷新前先确认：要逐个向 B 站请求 */
const CONFIRM_REFRESH = 200;

/** 正在进行的操作：很快结束的不显示，免得闪一下 */
function OpBar() {
  const s = useStyles();
  const op = useLibrary((x) => x.op);
  const running = op !== null;
  const [shown, setShown] = useState(false);
  useEffect(() => {
    if (!running) return;
    const id = setTimeout(() => setShown(true), 400);
    return () => {
      clearTimeout(id);
      setShown(false);
    };
  }, [running]);
  if (!op || !shown) return null;
  return (
    <div className={s.op} role="status">
      <span>{op.total ? tr`${OP_LABEL[op.kind]} ${op.done} / ${op.total}` : OP_LABEL[op.kind]}</span>
      <ProgressBar value={op.total ? op.done / op.total : undefined} aria-label={OP_LABEL[op.kind]} />
      <Button size="small" disabledFocusable={!op.id || op.cancelling} onClick={() => void useLibrary.getState().cancelOp()}>
        {op.cancelling ? tr`正在取消…` : tr`取消`}
      </Button>
    </div>
  );
}

function ToolButton({ label, icon, disabled, onClick }: { label: string; icon: React.ReactElement; disabled?: boolean; onClick: () => void }) {
  return (
    <Tooltip content={label} relationship="label">
      <Button size="small" appearance="subtle" icon={icon} disabledFocusable={disabled} onClick={onClick} />
    </Tooltip>
  );
}

export function LibraryPage() {
  const s = useStyles();
  const total = useLibrary((x) => x.works.length);
  const libraryItems = useLibrary((x) => x.libraryItems);
  const counts = useLibrary((x) => x.counts);
  const roots = useLibrary((x) => x.roots);
  const query = useLibrary((x) => x.query);
  const loaded = useLibrary((x) => x.loaded);
  const loadError = useLibrary((x) => x.loadError);
  const op = useLibrary((x) => x.op);
  const selection = useLibrary((x) => x.selection);
  const { setQuery, clearSelection, selectAll } = useLibrary.getState();
  const { view } = useUi((x) => x.libraryView);
  const setLibraryView = useUi((x) => x.setLibraryView);
  const notify = useNotify();
  const [q, setQ] = useState(query.text ?? "");
  const searchBox = useRef<HTMLInputElement>(null);
  // 抽屉里的作品在关闭后仍保留，离场动画期间内容不会先消失
  const [work, setWork] = useState<{ id: string; listed: LibraryWork | null } | null>(null);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [rootsOpen, setRootsOpen] = useState(false);
  const [relocating, setRelocating] = useState<Relocating | null>(null);
  const [removing, setRemoving] = useState<RemoveTarget | null>(null);
  const [report, setReport] = useState<Report | null>(null);
  // 抽屉关闭后，焦点回到打开它的作品
  const focusTarget = useRestoreFocusTarget();
  useEffect(() => useLibrary.getState().enter(), []);

  const change = (patch: Partial<LibraryFilter>) => {
    setQuery(patch);
    const { flat = false, sort = "added", reverse = false } = useLibrary.getState().query;
    setLibraryView({ flat, sort, reverse });
  };
  const text = q.trim() || null;
  // 边输入边查：停顿一下再请 core 查
  useEffect(() => {
    if (text === (useLibrary.getState().query.text ?? null)) return;
    const id = setTimeout(() => setQuery({ text }), 200);
    return () => clearTimeout(id);
  }, [text, setQuery]);

  const open = useCallback((w: LibraryWork) => {
    setWork({ id: w.work_id, listed: w });
    setDrawerOpen(true);
  }, []);
  const closeDrawer = useCallback(() => setDrawerOpen(false), []);

  const searchFocus = useUi((x) => x.searchFocus);
  const setSearchFocus = useUi((x) => x.setSearchFocus);
  // 从全局搜索选中某部作品：打开它的详情；从设置页来：打开文件夹管理
  useEffect(() => {
    if (searchFocus?.kind === "libraryRoots") {
      setSearchFocus(null);
      setRootsOpen(true);
    }
    if (searchFocus?.kind !== "library") return;
    setSearchFocus(null);
    setWork({ id: searchFocus.id, listed: null });
    setDrawerOpen(true);
  }, [searchFocus, setSearchFocus]);

  const check = useCallback(
    (scope: CheckScope) =>
      void useLibrary
        .getState()
        .check(scope)
        .catch((e: unknown) => notify.error(e, tr`检查文件失败`)),
    [notify],
  );
  const refresh = useCallback(
    async (scope: CheckScope) => {
      const n = scope.scope === "items" ? scope.item_ids.length : useLibrary.getState().libraryItems;
      if (
        n > CONFIRM_REFRESH &&
        !(await ask(tr`将为 ${n} 个条目重新获取标题、封面、简介等信息。为了不触发风控，会间隔一段时间请求一次，可能要很久；随时可以取消，已经更新的保留。`, {
          title: tr`刷新信息`,
          okLabel: tr`开始`,
          cancelLabel: tr`取消`,
        }))
      )
        return;
      try {
        const r = await useLibrary.getState().refresh(scope);
        if (r.failed || r.stopped || r.cancelled || r.files_skipped.length || r.files_failed.length) setReport({ kind: "refresh", r });
        else notify.info(tr`已更新 ${r.refreshed} 个条目的信息`, undefined, "success");
      } catch (e) {
        notify.error(e, tr`刷新信息失败`);
      }
    },
    [notify],
  );
  const findMoved = useCallback(
    async (scope: CheckScope) => {
      const dir = await pickDirectory(tr`在哪个文件夹里查找移走的文件？`);
      if (!dir) return;
      try {
        const r = await useLibrary.getState().findMoved(scope, dir);
        notify.info(tr`找到 ${r.found.length} 个文件`, r.still_missing ? tr`还有 ${r.still_missing} 个没有找到` : undefined, r.still_missing ? "warning" : "success");
      } catch (e) {
        notify.error(e, tr`查找文件失败`);
      }
    },
    [notify],
  );
  const adopt = useCallback(async () => {
    const dir = await pickDirectory(tr`选择已有下载所在的文件夹`);
    if (!dir) return;
    setRootsOpen(false);
    try {
      setReport({ kind: "adopt", dir, r: await useLibrary.getState().adopt(dir) });
    } catch (e) {
      notify.error(e, tr`收编文件夹失败`);
    }
  }, [notify]);
  const relocate = useCallback(
    (rootIds: number[]) => {
      const found = roots.filter((r) => rootIds.includes(r.root_id));
      // 只有一个访问不了的文件夹时直接指定；有几个时到列表里选
      if (found.length === 1) setRelocating({ root: found[0] });
      else setRootsOpen(true);
    },
    [roots],
  );
  const actions: WorkActions = { check, refresh: (x) => void refresh(x), findMoved: (x) => void findMoved(x), remove: setRemoving, relocate };

  /** 对勾选的作品里的全部条目做一件事 */
  const onSelected = (act: (ids: MediaItemId[]) => void) =>
    void useLibrary
      .getState()
      .selectedItems()
      .then(act)
      .catch((e: unknown) => notify.error(e, tr`操作失败`));

  const picked = selectedCount(selection, total);
  const filters = [query.status && STATE_LABEL[query.status], query.content_kind && KINDS.find(([k]) => k === query.content_kind)?.[1]].filter(Boolean) as string[];
  const { sort = "added", reverse = false, flat = false } = query;
  // 默认方向：时间从新到旧，文字按字典序
  const ascending = (sort === "title" || sort === "uploader") !== reverse;
  const narrowed = !!text || filters.length > 0;

  return (
    <div className={s.root}>
      <div className={s.head}>
        <div className={s.heading}>
          <PageTitle>{tr`媒体库`}</PageTitle>
          {loaded && <span className={s.muted}>{flat ? tr`${libraryItems} 个条目` : tr`${total} 部作品 · 媒体库共 ${libraryItems} 个条目`}</span>}
        </div>
        <div className={s.tools}>
          {picked > 0 ? (
            <div key="picked" className={s.iconGroup}>
              <Text size={200} className={s.picked}>
                {tr`已选 ${picked} 项`}
              </Text>
              <ToolButton label={tr`全选`} icon={<SelectAllOn20Regular />} disabled={picked === total} onClick={selectAll} />
              <ToolButton label={tr`检查所选的文件`} icon={<ArrowSync20Regular />} disabled={op !== null} onClick={() => onSelected((ids) => check({ scope: "items", item_ids: ids }))} />
              <ToolButton label={tr`刷新所选的信息`} icon={<DocumentSync20Regular />} disabled={op !== null} onClick={() => onSelected((ids) => void refresh({ scope: "items", item_ids: ids }))} />
              <ToolButton label={tr`移除所选…`} icon={<Delete20Regular />} onClick={() => onSelected((ids) => setRemoving({ ids, status: flat ? null : query.status }))} />
              <ToolButton label={tr`取消选择`} icon={<Dismiss20Regular />} onClick={clearSelection} />
            </div>
          ) : null}
          <SearchBox
            ref={searchBox}
            size="small"
            className={s.search}
            value={q}
            onChange={(_, d) => setQ(d.value)}
            placeholder={tr`搜索标题、UP 主`}
            aria-label={tr`搜索媒体库`}
            dismiss={{ "aria-label": tr`清空` }}
          />
          <div className={s.iconGroup}>
            {/* 筛选：只有图标；正在筛选时按钮变为强调色，悬停提示写明当前条件 */}
            <Menu
              checkedValues={{ status: [query.status ?? "all"], kind: [query.content_kind ?? "all"] }}
              onCheckedValueChange={(_, d) => {
                const v = d.checkedItems[0];
                change(d.name === "status" ? { status: v === "all" ? null : (v as ItemStatus) } : { content_kind: v === "all" ? null : (v as ContentKind) });
              }}
              positioning={{ align: "end" }}
            >
              <MenuTrigger disableButtonEnhancement>
                <Tooltip content={filters.length ? tr`筛选：${filters.join(tr`、`)}` : tr`筛选`} relationship="label">
                  <Button size="small" appearance="subtle" className={mergeClasses(filters.length > 0 && s.filterOn)} icon={<Filter20Regular />} />
                </Tooltip>
              </MenuTrigger>
              <MenuPopover>
                <MenuList>
                  <MenuGroup>
                    <MenuGroupHeader>{tr`状态`}</MenuGroupHeader>
                    <MenuItemRadio name="status" value="all" secondaryContent={counts.all}>
                      {tr`全部`}
                    </MenuItemRadio>
                    {(["complete", ...BAD_STATES] as const).map((st) => (
                      <MenuItemRadio key={st} name="status" value={st} secondaryContent={counts[st]}>
                        {STATE_LABEL[st]}
                      </MenuItemRadio>
                    ))}
                  </MenuGroup>
                  <MenuDivider />
                  <MenuGroup>
                    <MenuGroupHeader>{tr`内容类型`}</MenuGroupHeader>
                    <MenuItemRadio name="kind" value="all">
                      {tr`全部`}
                    </MenuItemRadio>
                    {KINDS.map(([k, label]) => (
                      <MenuItemRadio key={k} name="kind" value={k}>
                        {label}
                      </MenuItemRadio>
                    ))}
                  </MenuGroup>
                </MenuList>
              </MenuPopover>
            </Menu>
            <Menu
              checkedValues={{ sort: [sort], dir: [ascending ? "asc" : "desc"], group: [flat ? "none" : "work"] }}
              onCheckedValueChange={(_, d) => {
                const v = d.checkedItems[0];
                if (d.name === "group") change({ flat: v === "none" });
                else if (d.name === "sort") change({ sort: v as WorkSort, reverse: false });
                else change({ reverse: (v === "asc") !== (sort === "title" || sort === "uploader") });
              }}
              positioning={{ align: "end" }}
            >
              <MenuTrigger disableButtonEnhancement>
                <Tooltip content={tr`排序：${SORT_LABEL[sort]}，${ascending ? tr`升序` : tr`降序`}`} relationship="label">
                  <Button size="small" appearance="subtle" icon={ascending ? <ArrowSortUp20Regular /> : <ArrowSortDown20Regular />} />
                </Tooltip>
              </MenuTrigger>
              <MenuPopover>
                <MenuList>
                  <MenuGroup>
                    <MenuGroupHeader>{tr`显示`}</MenuGroupHeader>
                    <MenuItemRadio name="group" value="work" subText={tr`番剧、合集、多P视频、课程各成一项`}>
                      {tr`按作品`}
                    </MenuItemRadio>
                    <MenuItemRadio name="group" value="none" subText={tr`每一集、每个分P各成一项`}>
                      {tr`按单个条目`}
                    </MenuItemRadio>
                  </MenuGroup>
                  <MenuDivider />
                  <MenuGroup>
                    <MenuGroupHeader>{tr`排序依据`}</MenuGroupHeader>
                    {(Object.keys(SORT_LABEL) as WorkSort[]).map((k) => (
                      <MenuItemRadio key={k} name="sort" value={k}>
                        {SORT_LABEL[k]}
                      </MenuItemRadio>
                    ))}
                  </MenuGroup>
                  <MenuDivider />
                  <MenuItemRadio name="dir" value="desc">
                    {tr`降序`}
                  </MenuItemRadio>
                  <MenuItemRadio name="dir" value="asc">
                    {tr`升序`}
                  </MenuItemRadio>
                </MenuList>
              </MenuPopover>
            </Menu>
            <Menu positioning={{ align: "end" }}>
              <MenuTrigger disableButtonEnhancement>
                <Tooltip content={tr`更多`} relationship="label">
                  <Button size="small" appearance="subtle" icon={<MoreHorizontal20Regular />} />
                </Tooltip>
              </MenuTrigger>
              <MenuPopover>
                <MenuList>
                  <MenuItem icon={<ArrowSync20Regular />} disabled={op !== null || !libraryItems} subText={tr`文件还在不在、有没有改动`} onClick={() => check({ scope: "all" })}>
                    {tr`检查全部文件`}
                  </MenuItem>
                  <MenuItem icon={<DocumentSync20Regular />} disabled={op !== null || !libraryItems} subText={tr`从 B 站重新获取标题、封面、简介`} onClick={() => void refresh({ scope: "all" })}>
                    {tr`刷新全部信息`}
                  </MenuItem>
                  <MenuItem icon={<SelectAllOn20Regular />} disabled={!total} onClick={selectAll}>
                    {tr`全选`}
                  </MenuItem>
                  <MenuDivider />
                  <MenuItem icon={<Folder20Regular />} onClick={() => setRootsOpen(true)}>
                    {tr`媒体库文件夹…`}
                  </MenuItem>
                </MenuList>
              </MenuPopover>
            </Menu>
          </div>
          <ViewSwitch
            value={view}
            onChange={(v) => setLibraryView({ view: v })}
            options={[
              { value: "wall", label: tr`海报墙`, icon: <Grid20Regular /> },
              { value: "list", label: tr`列表`, icon: <TextBulletListTree20Regular /> },
            ]}
          />
          <Tooltip content={tr`把一个文件夹里已有的下载收编进媒体库`} relationship="description">
            <Button size="small" appearance="primary" icon={<Add20Regular />} disabledFocusable={op !== null} onClick={() => void adopt()}>
              {tr`添加文件夹`}
            </Button>
          </Tooltip>
        </div>
      </div>
      <OpBar />
      {roots
        .filter((r) => r.reachable === false)
        .map((r) => (
          <div key={r.root_id} className={s.notice}>
            <OfflineRoot root={r} onRelocate={setRelocating} />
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
      <div className={s.body}>
        {total > 0 ? (
          <WorkGrid view={view} onOpen={open} focusTarget={focusTarget} />
        ) : !loaded ? null : narrowed ? (
          <EmptyHint
            icon={<Search24Regular />}
            text={tr`没有找到匹配的作品`}
            action={
              <Button
                onClick={() => {
                  setQ("");
                  change({ text: null, status: null, content_kind: null });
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
              <Button appearance="primary" icon={<Add20Regular />} disabledFocusable={op !== null} onClick={() => void adopt()}>
                {tr`添加已有的下载`}
              </Button>
            }
          />
        )}
      </div>

      <WorkDrawer
        work={work?.listed ?? null}
        workId={work?.id ?? null}
        open={drawerOpen}
        onClose={closeDrawer}
        onUploader={(name) => {
          closeDrawer();
          setQ(name);
        }}
        actions={actions}
      />
      {rootsOpen && <RootsDialog onClose={() => setRootsOpen(false)} onRelocate={setRelocating} onCheck={check} onAdopt={() => void adopt()} />}
      {relocating && (
        <RelocateDialog root={relocating.root} initial={relocating.report} onClose={() => setRelocating(null)} onDone={() => void useLibrary.getState().reload()} />
      )}
      {removing && (
        <RemoveDialog
          target={removing}
          onClose={() => setRemoving(null)}
          onDone={() => {
            clearSelection();
            void useLibrary.getState().reload();
          }}
        />
      )}
      {report && <ReportDialog report={report} onClose={() => setReport(null)} />}
    </div>
  );
}

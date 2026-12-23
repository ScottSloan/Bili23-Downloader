/**
 * 分页来源（收藏夹、UP 主空间、历史记录等）的页码条，照 B 站网页端的样式：
 * 「上一页 1 … 4 5 [6] 7 8 … 60 下一页 共 60 页，跳至 [ ] 页」，外加"加载全部"。
 *
 * 列表一次只显示当前页（`useParse.page`），翻到还没加载的页时由 core 加载（`parse.load_page`）；
 * 勾选跨页保留。"加载指定页"连续加载其中一段（`parse.load_range`），连续加载时可以取消。不知道总页数的来源（接口不给总数）只有上一页 / 下一页。
 */
import { useState, type KeyboardEvent } from "react";
import { Button, Checkbox, Input, Popover, PopoverSurface, PopoverTrigger, Spinner, Text, makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { ChevronLeft16Regular, ChevronRight16Regular } from "@fluentui/react-icons";
import { leaves, selectable, type ParseSession, type ParseSource } from "../../model/parse";
import { LOAD_ALL_CAP, useParse, useUi } from "../../store";
import { useNotify } from "../../components/notify";
import { useDownloadAfter } from "./useDownloadAfter";
import { tr } from "../../i18n";

const useStyles = makeStyles({
  bar: { display: "flex", alignItems: "center", gap: "6px", flexWrap: "wrap", rowGap: "6px" },
  num: { minWidth: "32px", paddingLeft: "6px", paddingRight: "6px" },
  current: { pointerEvents: "none" },
  gap: { color: tokens.colorNeutralForeground3, paddingLeft: "2px", paddingRight: "2px", userSelect: "none" },
  muted: { color: tokens.colorNeutralForeground3, whiteSpace: "nowrap" },
  jump: { width: "56px" },
  range: { display: "grid", gap: "10px" },
  rangeRow: { display: "flex", alignItems: "center", gap: "6px" },
});

/** 当前看的页：没有记录时取已加载的最小页码；0 = 连起来看全部已加载的页 */
export function currentPage(src: ParseSource, page: Record<string, number>): number {
  return page[src.id] ?? src.loadedPages[0] ?? 1;
}

/** 是否要显示页码条：分页来源，且不止一页（或不知道总页数、还没加载完） */
export function isPaged(src: ParseSource): boolean {
  if (!src.loadedPages.length || src.state === "failed") return false;
  if (src.pagesTotal !== undefined) return src.pagesTotal > 1;
  return src.state !== "loaded" || src.loadedPages.length > 1;
}

/** 页码按钮的排列：首页、末页总在，当前页前后各两页，中间断开处用省略号 */
export function pageSlots(cur: number, total: number): (number | "gap")[] {
  if (total <= 9) return Array.from({ length: total }, (_, i) => i + 1);
  const lo = Math.max(2, Math.min(cur - 2, total - 5));
  const hi = Math.min(total - 1, Math.max(cur + 2, 6));
  const out: (number | "gap")[] = [1];
  if (lo > 2) out.push("gap");
  for (let p = lo; p <= hi; p++) out.push(p);
  if (hi < total - 1) out.push("gap");
  out.push(total);
  return out;
}

/** 加载其中一段页码。默认从第一个没加载的页到最后一页（一次最多 LOAD_ALL_CAP 页） */
function RangeButton({ src, onLoad }: { src: ParseSource; onLoad: (from: number, to: number) => void }) {
  const s = useStyles();
  const [open, setOpen] = useState(false);
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const { autoDownload, setAutoDownload } = useUi();
  const total = src.pagesTotal;
  const a = Number(from);
  const b = Number(to);
  const problem = a < 1 || b < 1 || (total !== undefined && Math.max(a, b) > total) ? (total !== undefined ? tr`页码应在 1 到 ${total} 之间` : tr`页码从 1 开始`) : a > b ? tr`起始页不能大于结束页` : b - a >= LOAD_ALL_CAP ? tr`一次最多加载 ${LOAD_ALL_CAP} 页` : undefined;
  const submit = () => {
    if (problem) return;
    setOpen(false);
    onLoad(a, b);
  };
  const onEnter = (e: KeyboardEvent) => {
    if (e.key !== "Enter" || e.ctrlKey || e.metaKey) return;
    e.preventDefault();
    submit();
  };
  const field = (label: string, value: string, set: (v: string) => void) => (
    <Input size="small" className={s.jump} value={value} inputMode="numeric" aria-label={label} onChange={(_, d) => set(d.value.replace(/\D/g, ""))} onKeyDown={onEnter} />
  );
  return (
    <Popover
      open={open}
      onOpenChange={(_, d) => {
        if (d.open) {
          let next = 1;
          while (src.loadedPages.includes(next)) next++;
          setFrom(String(next));
          setTo(String(Math.min(total ?? next, next + LOAD_ALL_CAP - 1)));
        }
        setOpen(d.open);
      }}
      trapFocus
      withArrow
      positioning="above"
    >
      <PopoverTrigger disableButtonEnhancement>
        <Button size="small" appearance="subtle">
          {tr`加载指定页…`}
        </Button>
      </PopoverTrigger>
      <PopoverSurface aria-label={tr`加载指定页`}>
        <div className={s.range}>
          <div className={s.rangeRow}>
            <Text size={200}>{tr`第`}</Text>
            {field(tr`起始页`, from, setFrom)}
            <Text size={200}>{tr`到`}</Text>
            {field(tr`结束页`, to, setTo)}
            <Text size={200}>{tr`页（含）`}</Text>
            <Button size="small" appearance="primary" disabled={!!problem} onClick={submit}>
              {tr`加载`}
            </Button>
          </div>
          <Checkbox size="medium" checked={autoDownload} onChange={(_, d) => setAutoDownload(d.checked === true)} label={tr`加载后直接加入下载`} />
          <Text size={200} className={s.muted} role="status">
            {problem ?? tr`已加载的页会跳过`}
          </Text>
        </div>
      </PopoverSurface>
    </Popover>
  );
}

export function Pager({ src, sessionId, compact = false }: { src: ParseSource; sessionId: string; compact?: boolean }) {
  const s = useStyles();
  const notify = useNotify();
  const pageMap = useParse((x) => x.page);
  const goPage = useParse((x) => x.goPage);
  const loadAll = useParse((x) => x.loadAll);
  const loadRange = useParse((x) => x.loadRange);
  const loadOp = useParse((x) => x.loadOps[src.id]);
  const cancelOperation = useParse((x) => x.cancelOperation);
  const [jump, setJump] = useState("");
  const total = src.pagesTotal;
  const cur = currentPage(src, pageMap);
  const all = cur === 0;
  // 连续加载时，两页之间的间隔里来源不是"加载中"，同样不能翻页
  const loading = src.state === "loading" || !!loadOp;
  const downloadAfter = useDownloadAfter();
  const run = (p: Promise<unknown>) => void p.catch((e: unknown) => notify.error(e, tr`加载失败`));
  const onRange = async (from: number, to: number) => {
    const before = new Set(src.loadedPages);
    const op = await loadRange(sessionId, src.id, from, to);
    if (!useUi.getState().autoDownload) return;
    // 只加入这次新加载的页：之前加载过的可能已经挑选过了
    void downloadAfter(sessionId, op, (view) => {
      const only = view.sources.filter((x) => x.id === src.id);
      return [...leaves({ ...view, sources: only })].filter((it) => it.page !== undefined && it.page >= from && it.page <= to && !before.has(it.page) && selectable(it)).map((it) => it.id);
    });
  };
  const go = (n: number) => {
    if (loading || n < 1 || (total !== undefined && n > total)) return;
    run(goPage(sessionId, src.id, n));
  };
  const onJump = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key !== "Enter") return;
    const n = Math.trunc(Number(jump));
    if (Number.isFinite(n) && n >= 1) go(total !== undefined ? Math.min(n, total) : n);
    setJump("");
  };
  // 看全部时，"上一页 / 下一页"以已加载的首页、末页为起点
  const at = all ? (src.loadedPages[0] ?? 1) : cur;
  const atEnd = total !== undefined ? at >= total : src.state === "loaded" && at >= (src.loadedPages.at(-1) ?? 1);
  const left = total !== undefined ? total - src.loadedPages.length : undefined;

  return (
    <nav className={s.bar} aria-label={tr`${src.title} 的分页`} data-no-marquee>
      <Button size="small" icon={<ChevronLeft16Regular />} disabled={loading || at <= 1} onClick={() => go(all ? 1 : at - 1)}>
        {compact ? undefined : tr`上一页`}
      </Button>
      {total !== undefined && !compact ? (
        pageSlots(all ? 0 : cur, total).map((p, i) =>
          p === "gap" ? (
            <span key={`gap${i}`} className={s.gap}>
              …
            </span>
          ) : (
            <Button
              key={p}
              size="small"
              appearance={p === cur ? "primary" : "secondary"}
              className={mergeClasses(s.num, p === cur && s.current)}
              aria-current={p === cur ? "page" : undefined}
              disabled={loading && p !== cur}
              onClick={() => go(p)}
            >
              {p}
            </Button>
          ),
        )
      ) : (
        <Text size={200} className={s.muted}>
          {all ? tr`已加载 ${src.loadedPages.length} 页` : tr`第 ${cur}${total !== undefined ? ` / ${total}` : ""} 页`}
        </Text>
      )}
      <Button size="small" icon={<ChevronRight16Regular />} iconPosition="after" disabled={loading || atEnd} onClick={() => go(all ? (src.loadedPages.at(-1) ?? 1) + 1 : at + 1)}>
        {compact ? undefined : tr`下一页`}
      </Button>
      {total !== undefined && !compact && (
        <>
          <Text size={200} className={s.muted}>
            {tr`共 ${total} 页，跳至`}
          </Text>
          <Input size="small" className={s.jump} value={jump} inputMode="numeric" aria-label={tr`跳转到的页码`} onChange={(_, d) => setJump(d.value.replace(/\D/g, ""))} onKeyDown={onJump} />
          <Text size={200} className={s.muted}>
            {tr`页`}
          </Text>
        </>
      )}
      {loading ? (
        <>
          <Spinner size="tiny" label={loadOp ? tr`正在加载，已有 ${src.loadedPages.length} 页` : tr`正在加载…`} labelPosition="after" />
          {loadOp && (
            <Button size="small" onClick={() => void cancelOperation(loadOp).catch((e: unknown) => notify.error(e, tr`取消失败`))}>
              {tr`取消`}
            </Button>
          )}
        </>
      ) : (
        <>
          {src.loadedPages.length > 1 && (
            <Button size="small" appearance="subtle" onClick={() => run(goPage(sessionId, src.id, all ? (src.loadedPages[0] ?? 1) : 0))}>
              {all ? tr`分页查看` : tr`合并查看已加载的 ${src.loadedPages.length} 页`}
            </Button>
          )}
          {src.state === "partial" && (
            <Button size="small" appearance="subtle" onClick={() => run(loadAll(sessionId, src.id))}>
              {left !== undefined && left <= LOAD_ALL_CAP ? tr`加载全部（剩 ${left} 页）` : tr`连续加载（最多 ${LOAD_ALL_CAP} 页）`}
            </Button>
          )}
          {src.state === "partial" && <RangeButton src={src} onLoad={(from, to) => run(onRange(from, to))} />}
        </>
      )}
    </nav>
  );
}

/**
 * 只留下各分页来源当前页的条目（显示用）。勾选、建任务仍以整个会话为准，翻页不丢勾选。
 * 多P稿件按第一个分P的页码归页（同一稿件的分P总在同一页）。
 */
export function pageView(session: ParseSession, page: Record<string, number>): ParseSession {
  let changed = false;
  const sources = session.sources.map((src) => {
    const cur = currentPage(src, page);
    if (!isPaged(src) || cur === 0) return src;
    changed = true;
    const groups = src.groups.map((g) => ({ ...g, items: g.items.filter((it) => it.page === cur) })).filter((g) => g.items.length);
    return { ...src, groups };
  });
  return changed ? { ...session, sources } : session;
}

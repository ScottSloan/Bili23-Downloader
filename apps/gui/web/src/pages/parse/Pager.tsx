/**
 * 分页来源（收藏夹、UP 主空间、历史记录等）的页码条，照 B 站网页端的样式：
 * 「上一页 1 … 4 5 [6] 7 8 … 60 下一页 共 60 页，跳至 [ ] 页」，外加"加载全部"。
 *
 * 列表一次只显示当前页（`useParse.page`），翻到还没加载的页时由 core 加载（`parse.load_page`）；
 * 勾选跨页保留。不知道总页数的来源（接口不给总数）只有上一页 / 下一页。
 */
import { useState, type KeyboardEvent } from "react";
import { Button, Input, Spinner, Text, makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { ChevronLeft16Regular, ChevronRight16Regular } from "@fluentui/react-icons";
import type { ParseSession, ParseSource } from "../../model/parse";
import { LOAD_ALL_CAP, useParse } from "../../store";
import { useNotify } from "../../components/notify";

const useStyles = makeStyles({
  bar: { display: "flex", alignItems: "center", gap: "6px", flexWrap: "wrap", rowGap: "6px" },
  num: { minWidth: "32px", paddingLeft: "6px", paddingRight: "6px" },
  current: { pointerEvents: "none" },
  gap: { color: tokens.colorNeutralForeground3, paddingLeft: "2px", paddingRight: "2px", userSelect: "none" },
  muted: { color: tokens.colorNeutralForeground3, whiteSpace: "nowrap" },
  jump: { width: "56px" },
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

export function Pager({ src, sessionId, compact = false }: { src: ParseSource; sessionId: string; compact?: boolean }) {
  const s = useStyles();
  const notify = useNotify();
  const pageMap = useParse((x) => x.page);
  const goPage = useParse((x) => x.goPage);
  const loadAll = useParse((x) => x.loadAll);
  const [jump, setJump] = useState("");
  const total = src.pagesTotal;
  const cur = currentPage(src, pageMap);
  const all = cur === 0;
  const loading = src.state === "loading";
  const run = (p: Promise<void>) => void p.catch((e: unknown) => notify.error(e, "加载失败"));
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
    <nav className={s.bar} aria-label={`${src.title} 的分页`} data-no-marquee>
      <Button size="small" icon={<ChevronLeft16Regular />} disabled={loading || at <= 1} onClick={() => go(all ? 1 : at - 1)}>
        {compact ? undefined : "上一页"}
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
          {all ? `已加载 ${src.loadedPages.length} 页` : `第 ${cur}${total !== undefined ? ` / ${total}` : ""} 页`}
        </Text>
      )}
      <Button size="small" icon={<ChevronRight16Regular />} iconPosition="after" disabled={loading || atEnd} onClick={() => go(all ? (src.loadedPages.at(-1) ?? 1) + 1 : at + 1)}>
        {compact ? undefined : "下一页"}
      </Button>
      {total !== undefined && !compact && (
        <>
          <Text size={200} className={s.muted}>
            共 {total} 页，跳至
          </Text>
          <Input size="small" className={s.jump} value={jump} inputMode="numeric" aria-label="跳转到的页码" onChange={(_, d) => setJump(d.value.replace(/\D/g, ""))} onKeyDown={onJump} />
          <Text size={200} className={s.muted}>
            页
          </Text>
        </>
      )}
      {loading ? (
        <Spinner size="tiny" label="正在加载…" labelPosition="after" />
      ) : (
        <>
          {src.loadedPages.length > 1 && (
            <Button size="small" appearance="subtle" onClick={() => run(goPage(sessionId, src.id, all ? (src.loadedPages[0] ?? 1) : 0))}>
              {all ? "分页查看" : `合并查看已加载的 ${src.loadedPages.length} 页`}
            </Button>
          )}
          {src.state === "partial" && (
            <Button size="small" appearance="subtle" onClick={() => run(loadAll(sessionId, src.id))}>
              {left !== undefined && left <= LOAD_ALL_CAP ? `加载全部（剩 ${left} 页）` : `连续加载（最多 ${LOAD_ALL_CAP} 页）`}
            </Button>
          )}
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

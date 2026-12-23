/**
 * 全局搜索的结果面板（按需加载：第一次聚焦搜索框时才下载这段代码）。
 *
 * - 本地就有的结果（功能、设置、已打开的标签页）立即显示；需要查询的分组（解析结果、下载任务、收藏、媒体库）
 *   按返回先后追加在下方，未返回的分组显示一行"正在搜索…"占位，返回后原地替换，已显示的结果位置不变；
 * - 每个分组先显示前几项，"显示更多"再按批追加（列表本身也是按需渲染）；
 * - ↑↓ 移动、Enter 打开、Esc 关闭；粘贴链接时第一项是"解析 <链接>"。
 */
import { useEffect, useImperativeHandle, useMemo, useRef, useState, type Ref } from "react";
import { Spinner, makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import {
  ArrowDownload20Regular,
  ArrowRight20Regular,
  ChevronDown16Regular,
  DarkTheme20Regular,
  Library20Regular,
  Link20Regular,
  Pause20Regular,
  Person20Regular,
  Play20Regular,
  Rename20Regular,
  Search20Regular,
  Settings20Regular,
  Star20Regular,
  TabDesktop20Regular,
} from "@fluentui/react-icons";
import { motion } from "motion/react";
import { Cover } from "../components/Cover";
import { DUR, enter } from "../theme/motion";
import { PROVIDERS, linkResult, type GroupId, type SearchCtx, type SearchResult } from "./providers";
import { tr } from "../i18n";

const useStyles = makeStyles({
  panel: {
    position: "absolute",
    top: "calc(100% + 6px)",
    left: 0,
    width: "max(100%, 520px)",
    maxHeight: "min(560px, calc(100vh - 80px))",
    display: "flex",
    flexDirection: "column",
    background: tokens.colorNeutralBackground1,
    border: "1px solid var(--b23-stroke)",
    borderRadius: "var(--b23-r-l)",
    boxShadow: tokens.shadow28,
    zIndex: 1000,
    overflow: "hidden",
    color: tokens.colorNeutralForeground1,
    fontWeight: tokens.fontWeightRegular,
    fontSize: tokens.fontSizeBase300,
  },
  list: { overflowY: "auto", padding: "4px 6px 6px", flex: 1, minHeight: 0 },
  group: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3, fontWeight: tokens.fontWeightSemibold, padding: "10px 8px 4px" },
  row: {
    display: "grid",
    gridTemplateColumns: "40px minmax(0,1fr) auto",
    alignItems: "center",
    gap: "10px",
    padding: "5px 8px",
    borderRadius: "var(--b23-r-m)",
    cursor: "pointer",
    minHeight: "40px",
  },
  rowOn: { background: "var(--b23-inset-hover)" },
  icon: { width: "40px", height: "26px", display: "grid", placeItems: "center", color: tokens.colorNeutralForeground2 },
  thumb: { width: "40px", height: "23px", borderRadius: "var(--b23-r-s)", overflow: "hidden" },
  title: { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  sub: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  hint: { fontSize: "11px", color: tokens.colorNeutralForeground3, whiteSpace: "nowrap" },
  mark: { background: "transparent", color: "var(--b23-brand-fg)", fontWeight: tokens.fontWeightSemibold },
  more: { color: "var(--b23-brand-fg)", fontSize: tokens.fontSizeBase200, gridTemplateColumns: "40px 1fr", minHeight: "30px" },
  pending: { display: "flex", alignItems: "center", gap: "8px", padding: "8px 10px", color: tokens.colorNeutralForeground3, fontSize: tokens.fontSizeBase200 },
  foot: {
    display: "flex",
    alignItems: "center",
    gap: "14px",
    padding: "6px 12px",
    borderTop: "1px solid var(--b23-stroke)",
    fontSize: "11px",
    color: tokens.colorNeutralForeground3,
  },
  kbd: { border: "1px solid var(--b23-stroke)", borderRadius: "4px", padding: "0 4px", marginRight: "4px", fontFamily: "inherit" },
  empty: { padding: "18px 16px", color: tokens.colorNeutralForeground3, fontSize: tokens.fontSizeBase200, textAlign: "center", overflowWrap: "anywhere" },
  emptyTitle: { marginBottom: "4px", color: tokens.colorNeutralForeground1, fontSize: tokens.fontSizeBase300 },
});

const ICONS: Record<string, React.ReactElement> = {
  parse: <Search20Regular />,
  download: <ArrowDownload20Regular />,
  library: <Library20Regular />,
  naming: <Rename20Regular />,
  settings: <Settings20Regular />,
  tab: <TabDesktop20Regular />,
  mode: <DarkTheme20Regular />,
  pause: <Pause20Regular />,
  play: <Play20Regular />,
  person: <Person20Regular />,
  star: <Star20Regular />,
  link: <Link20Regular />,
  task: <ArrowDownload20Regular />,
};

/** 每个分组先显示几项；"显示更多"每次追加多少 */
const FIRST: Partial<Record<GroupId, number>> = { command: 5, setting: 4, tab: 3 };
const STEP = 10;
/** 只多出一两项时直接显示："显示更多"本身就占一行 */
const SLACK = 2;

export interface PanelHandle {
  move: (d: number) => void;
  run: () => boolean;
}

type Entry = { type: "item"; r: SearchResult } | { type: "more"; group: GroupId; left: number };

function Hl({ text, q }: { text: string; q: string }) {
  const s = useStyles();
  const n = q.trim();
  const i = n ? text.toLowerCase().indexOf(n.toLowerCase()) : -1;
  if (i < 0) return <>{text}</>;
  return (
    <>
      {text.slice(0, i)}
      <mark className={s.mark}>{text.slice(i, i + n.length)}</mark>
      {text.slice(i + n.length)}
    </>
  );
}

interface Props {
  q: string;
  ctx: SearchCtx;
  /** 结果列表的 id，选项的 id 是"listId-序号"；搜索框用它们指向当前高亮项 */
  listId: string;
  /** 高亮项变化时告诉搜索框它的 id，没有结果时为 undefined */
  onActive: (id: string | undefined) => void;
  onDone: () => void;
  ref?: Ref<PanelHandle>;
}

export default function SearchPanel({ q, ctx, listId, onActive, onDone, ref }: Props) {
  const s = useStyles();
  const [results, setResults] = useState<Partial<Record<GroupId, SearchResult[]>>>({});
  const [pending, setPending] = useState<Set<GroupId>>(new Set());
  const [limit, setLimit] = useState<Partial<Record<GroupId, number>>>({});
  const [active, setActive] = useState(0);
  const listRef = useRef<HTMLDivElement>(null);
  const query = q.trim();

  // 查询变化：同步分组立即算；需要查询的分组陆续返回（过期的返回直接丢弃）。输入停顿 150ms 后才发查询
  useEffect(() => {
    const sync: Partial<Record<GroupId, SearchResult[]>> = {};
    const later = PROVIDERS.filter((p) => p.async && (query || p.showWhenEmpty));
    for (const p of PROVIDERS) if (!p.async) sync[p.group] = p.search(query, ctx) as SearchResult[];
    setResults(sync);
    setPending(new Set(later.map((p) => p.group)));
    setLimit({});
    setActive(0);
    let alive = true;
    const done = (group: GroupId, r: SearchResult[]) => {
      if (!alive) return;
      setResults((x) => ({ ...x, [group]: r }));
      setPending((x) => {
        const n = new Set(x);
        n.delete(group);
        return n;
      });
    };
    const timer = setTimeout(() => {
      for (const p of later)
        void Promise.resolve(p.search(query, ctx)).then(
          (r) => done(p.group, r),
          (e: unknown) => {
            console.warn(`搜索“${p.label}”失败`, e);
            done(p.group, []);
          },
        );
    }, 150);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
    // ctx.dark 只影响"切换明暗"的文字，不需要因为它重新搜索
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [query]);

  const [link, setLink] = useState<SearchResult | null>(null);
  useEffect(() => {
    setLink(null);
    let alive = true;
    linkResult(query).then(
      (r) => alive && setLink(r),
      (e: unknown) => console.warn("识别链接失败", e),
    );
    return () => {
      alive = false;
    };
  }, [query]);

  // 展平成可用键盘移动的条目序列（分组顺序固定，后到的分组只会追加在后面）
  const sections = useMemo(() => {
    const out: { group: GroupId; label: string; entries: Entry[]; pending: boolean }[] = [];
    if (link) out.push({ group: "link", label: tr`链接`, entries: [{ type: "item", r: link }], pending: false });
    for (const p of PROVIDERS) {
      const list = results[p.group];
      const isPending = pending.has(p.group);
      if (isPending) {
        out.push({ group: p.group, label: p.label, entries: [], pending: true });
        continue;
      }
      if (!list?.length) continue;
      const n = limit[p.group] ?? FIRST[p.group] ?? 5;
      const shown = list.length - n <= SLACK ? list.length : n;
      const entries: Entry[] = list.slice(0, shown).map((r) => ({ type: "item", r }));
      if (list.length > shown) entries.push({ type: "more", group: p.group, left: list.length - shown });
      out.push({ group: p.group, label: p.label, entries, pending: false });
    }
    return out;
  }, [results, pending, limit, link]);

  const flat = useMemo(() => sections.flatMap((x) => x.entries), [sections]);
  // results 在首次搜索之前是空对象，这时还不能说"没有找到"
  const none = !!query && !!results.command && !pending.size && !flat.length;

  const activate = (e: Entry | undefined) => {
    if (!e) return false;
    if (e.type === "more") {
      setLimit((l) => ({ ...l, [e.group]: (l[e.group] ?? FIRST[e.group] ?? 5) + STEP }));
      return true;
    }
    e.r.run();
    onDone();
    return true;
  };

  useImperativeHandle(ref, () => ({
    move: (d) => setActive((i) => (flat.length ? (i + d + flat.length) % flat.length : 0)),
    run: () => activate(flat[active]),
  }));

  // 高亮项滚动到可见
  useEffect(() => {
    listRef.current?.querySelector(`[data-idx="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [active]);
  useEffect(() => onActive(flat.length ? `${listId}-${active}` : undefined), [active, flat, listId, onActive]);

  /** 选项共用的属性。只有鼠标真的移动时才接管高亮：列表在静止的鼠标下滚动、展开时，高亮留在键盘选中的那一项 */
  const option = (i: number) => ({
    id: `${listId}-${i}`,
    "data-idx": i,
    role: "option",
    "aria-selected": i === active,
    onMouseMove: (e: React.MouseEvent) => {
      if ((e.movementX || e.movementY) && i !== active) setActive(i);
    },
  });

  let idx = -1;

  return (
    <motion.div
      className={s.panel}
      initial={{ opacity: 0, y: -4 }}
      animate={{ opacity: 1, y: 0, transition: { ...enter, duration: DUR.fast } }}
      onMouseDown={(e) => e.preventDefault() /* 点击结果时不让搜索框失焦 */}
    >
      <div ref={listRef} id={listId} className={s.list} role="listbox" aria-label={tr`搜索结果`} aria-busy={pending.size > 0} hidden={none}>
        {sections.map((sec) => (
          <div key={sec.group} role="group" aria-label={sec.label} aria-hidden={sec.pending || undefined}>
            {/* 链接只有一项，标题已经说明是什么，不写组名 */}
            {sec.group !== "link" && (
              <div className={s.group} aria-hidden>
                {query ? sec.label : tr`常用功能`}
              </div>
            )}
            {sec.pending ? (
              <div className={s.pending}>
                <Spinner size="extra-tiny" />{tr` 正在搜索${sec.label}…`}
              </div>
            ) : (
              sec.entries.map((e) => {
                idx++;
                const i = idx;
                const on = i === active;
                if (e.type === "more")
                  return (
                    <div key={`more-${e.group}`} {...option(i)} className={mergeClasses(s.row, s.more, on && s.rowOn)} onClick={() => activate(e)}>
                      <span className={s.icon}>
                        <ChevronDown16Regular />
                      </span>
                      <span>{tr`显示更多（还有 ${e.left} 项）`}</span>
                    </div>
                  );
                const r = e.r;
                // 链接整条都匹配，不需要高亮
                const hl = sec.group === "link" ? "" : query;
                return (
                  <motion.div
                    key={r.id}
                    {...option(i)}
                    className={mergeClasses(s.row, on && s.rowOn)}
                    onClick={() => activate(e)}
                    initial={sec.group === "command" || sec.group === "setting" || sec.group === "link" ? false : { opacity: 0, y: 4 }}
                    animate={{ opacity: 1, y: 0, transition: { ...enter, duration: DUR.fast } }}
                  >
                    {r.cover && !r.icon ? (
                      <span className={s.thumb}>
                        <Cover url={r.cover} size="small" />
                      </span>
                    ) : (
                      <span className={s.icon}>{ICONS[r.icon ?? ""] ?? <ArrowRight20Regular />}</span>
                    )}
                    <span style={{ minWidth: 0 }}>
                      <div className={s.title}>
                        <Hl text={r.title} q={hl} />
                      </div>
                      {r.sub && (
                        <div className={s.sub}>
                          <Hl text={r.sub} q={hl} />
                        </div>
                      )}
                    </span>
                    {r.hint && <span className={s.hint}>{r.hint}</span>}
                  </motion.div>
                );
              })
            )}
          </div>
        ))}
      </div>
      <div role="status">
        {none && (
          <div className={s.empty}>
            <div className={s.emptyTitle}>{tr`没有找到“${query}”`}</div>
            {tr`可以搜索功能、设置、解析结果、下载任务、收藏和媒体库`}
          </div>
        )}
      </div>
      <div className={s.foot}>
        {!none && (
          <>
            <span>
              <kbd className={s.kbd}>↑</kbd>
              <kbd className={s.kbd}>↓</kbd>{tr`选择`}
            </span>
            <span>
              <kbd className={s.kbd}>Enter</kbd>{tr`打开`}
            </span>
          </>
        )}
        <span>
          <kbd className={s.kbd}>Esc</kbd>{tr`关闭`}
        </span>
      </div>
    </motion.div>
  );
}

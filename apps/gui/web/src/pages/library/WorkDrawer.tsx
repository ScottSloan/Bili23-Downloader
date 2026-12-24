/**
 * 作品详情：封面、简介、操作，下面是各集（各分P、各视频），点开看版本与文件。单个视频直接显示它的版本与文件。
 */
import { memo, useCallback, useEffect, useState } from "react";
import {
  Button,
  DrawerBody,
  DrawerHeader,
  DrawerHeaderTitle,
  Link,
  Menu,
  MenuItem,
  MenuList,
  MenuPopover,
  MenuTrigger,
  OverlayDrawer,
  Spinner,
  Text,
  makeStyles,
  mergeClasses,
  tokens,
} from "@fluentui/react-components";
import {
  ArrowRouting20Regular,
  ArrowSync20Regular,
  ChevronRight16Regular,
  Delete20Regular,
  Dismiss24Regular,
  DocumentSync20Regular,
  FolderOpen20Regular,
  MoreHorizontal20Regular,
  Open20Regular,
  Search20Regular,
} from "@fluentui/react-icons";
import { openUrl as openInBrowser } from "@tauri-apps/plugin-opener";
import { library as libApi } from "../../core/api";
import { CoreFailure } from "../../core/invoke";
import { errorText } from "../../core/errors";
import type { CheckScope, LibraryListItem, LibraryWork, LibraryWorkDetail, MediaItemId } from "../../core/types.gen";
import { PosterCover } from "../../components/PosterCover";
import { useNotify } from "../../components/notify";
import { useLibrary } from "../../store/library";
import { useSurfaceMotion } from "../../theme/context";
import { fmtDuration, fmtTime } from "../../util/format";
import { FileLine, ItemFiles } from "./ItemFiles";
import { countLabel, StateBadge, WorkBadge, workLabel } from "./labels";
import type { RemoveTarget } from "./RemoveDialog";
import { tr } from "../../i18n";

const useStyles = makeStyles({
  work: { display: "flex", gap: "16px", marginBottom: "16px" },
  cover: { alignSelf: "flex-start", width: "132px", aspectRatio: "3 / 4", borderRadius: "var(--b23-r-l)", overflow: "hidden", flexShrink: 0 },
  info: { flex: 1, minWidth: 0, display: "grid", gap: "6px", alignContent: "start", justifyItems: "start" },
  muted: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3 },
  desc: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground2, whiteSpace: "pre-wrap", overflowWrap: "anywhere" },
  clamp: { display: "-webkit-box", WebkitLineClamp: "4", WebkitBoxOrient: "vertical", overflow: "hidden" },
  actions: { display: "flex", gap: "6px", flexWrap: "wrap", marginTop: "4px" },
  section: { margin: "14px 0 4px", fontSize: tokens.fontSizeBase300, fontWeight: tokens.fontWeightSemibold },
  // 几百集时，看不见的行不参与布局与绘制
  item: { borderTop: "1px solid var(--b23-stroke)", contentVisibility: "auto", containIntrinsicSize: "auto 41px" },
  itemHead: { display: "flex", alignItems: "center", gap: "4px" },
  itemBtn: {
    flex: 1,
    minWidth: 0,
    display: "flex",
    alignItems: "center",
    gap: "8px",
    padding: "10px 4px",
    border: "none",
    background: "transparent",
    color: "inherit",
    fontFamily: "inherit",
    fontSize: tokens.fontSizeBase300,
    textAlign: "left",
    cursor: "pointer",
    borderRadius: "var(--b23-r-m)",
    ":hover": { background: tokens.colorSubtleBackgroundHover },
    ":focus-visible": { outline: `2px solid ${tokens.colorStrokeFocus2}`, outlineOffset: "-2px" },
  },
  chevron: { flexShrink: 0, transitionProperty: "transform", transitionDuration: "120ms" },
  chevronOpen: { transform: "rotate(90deg)" },
  no: { flexShrink: 0, minWidth: "22px", color: tokens.colorNeutralForeground3, fontVariantNumeric: "tabular-nums" },
  itemTitle: { flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  files: { padding: "0 4px 8px 28px" },
});

/** 从这里能做的操作；范围是整部作品或其中一个条目 */
export interface WorkActions {
  check: (scope: CheckScope) => void;
  refresh: (scope: CheckScope) => void;
  findMoved: (scope: CheckScope) => void;
  remove: (target: RemoveTarget) => void;
  relocate: (rootIds: number[]) => void;
}

interface RowProps {
  it: LibraryListItem;
  open: boolean;
  /** 有操作正在进行，不能再开始一项 */
  busy: boolean;
  onToggle: (id: MediaItemId) => void;
  actions: WorkActions;
}

const ItemRow = memo(function ItemRow({ it, open, busy, onToggle, actions }: RowProps) {
  const s = useStyles();
  const scope: CheckScope = { scope: "items", item_ids: [it.item_id] };
  return (
    <div className={s.item}>
      <div className={s.itemHead}>
        <button type="button" className={s.itemBtn} aria-expanded={open} onClick={() => onToggle(it.item_id)}>
          <ChevronRight16Regular className={mergeClasses(s.chevron, open && s.chevronOpen)} />
          {!!it.sort_no && <span className={s.no}>{it.sort_no}</span>}
          <span className={s.itemTitle} title={it.title}>
            {it.title}
          </span>
          <StateBadge state={it.status} />
          {it.variant_count > 1 && <span className={s.muted}>{tr`${it.variant_count} 个版本`}</span>}
          {!!it.duration && <span className={s.muted}>{fmtDuration(it.duration)}</span>}
        </button>
        <Menu>
          <MenuTrigger disableButtonEnhancement>
            <Button size="small" appearance="subtle" icon={<MoreHorizontal20Regular />} aria-label={tr`更多：${it.title}`} />
          </MenuTrigger>
          <MenuPopover>
            <MenuList>
              <MenuItem icon={<ArrowSync20Regular />} disabled={busy} onClick={() => actions.check(scope)}>{tr`检查文件`}</MenuItem>
              <MenuItem icon={<DocumentSync20Regular />} disabled={busy} onClick={() => actions.refresh(scope)}>{tr`刷新信息`}</MenuItem>
              {it.status === "missing" && <MenuItem icon={<Search20Regular />} disabled={busy} onClick={() => actions.findMoved(scope)}>{tr`查找文件…`}</MenuItem>}
              <MenuItem icon={<Delete20Regular />} onClick={() => actions.remove({ ids: [it.item_id], title: it.title })}>{tr`移除…`}</MenuItem>
            </MenuList>
          </MenuPopover>
        </Menu>
      </div>
      {open && (
        <div className={s.files}>
          <ItemFiles itemId={it.item_id} />
        </div>
      )}
    </div>
  );
});

function Description({ text }: { text: string }) {
  const s = useStyles();
  const [open, setOpen] = useState(false);
  const long = text.length > 160 || text.split("\n").length > 4;
  return (
    <>
      <div className={mergeClasses(s.desc, long && !open && s.clamp)}>{text}</div>
      {long && (
        <Link as="button" style={{ fontSize: tokens.fontSizeBase200 }} onClick={() => setOpen(!open)}>
          {open ? tr`收起` : tr`展开`}
        </Link>
      )}
    </>
  );
}

interface Props {
  /** 列表里的那一份，读到详情之前先显示它；从全局搜索打开时没有 */
  work: LibraryWork | null;
  workId: string | null;
  open: boolean;
  onClose: () => void;
  onUploader: (name: string) => void;
  actions: WorkActions;
}

export function WorkDrawer({ work: listed, workId, open, onClose, onUploader, actions }: Props) {
  const s = useStyles();
  const surfaceMotion = useSurfaceMotion();
  const notify = useNotify();
  const busy = useLibrary((x) => x.op !== null);
  const roots = useLibrary((x) => x.roots);
  const revision = useLibrary((x) => x.revision);
  const [detail, setDetail] = useState<LibraryWorkDetail | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [expanded, setExpanded] = useState<ReadonlySet<MediaItemId>>(new Set());

  // 换了一部作品：不显示上一部的内容
  const [shownId, setShownId] = useState(workId);
  if (shownId !== workId) {
    setShownId(workId);
    setDetail(null);
    setError(null);
    setExpanded(new Set());
  }

  useEffect(() => {
    if (!open || !workId) return;
    let live = true;
    void libApi
      .work(workId)
      .then((d) => {
        if (!live) return;
        setDetail(d);
        setError(null);
      })
      .catch((e: unknown) => {
        if (!live) return;
        // 作品里的条目都移除了
        if (e instanceof CoreFailure && e.error.code === "LIB_NOT_FOUND") onClose();
        else setError(e);
      });
    return () => {
      live = false;
    };
  }, [open, workId, revision, onClose]);

  const toggle = useCallback(
    (id: MediaItemId) =>
      setExpanded((x) => {
        const n = new Set(x);
        if (!n.delete(id)) n.add(id);
        return n;
      }),
    [],
  );

  const w = detail?.work ?? listed;
  const items = detail?.items ?? [];
  const scope: CheckScope = { scope: "items", item_ids: items.map((i) => i.item_id) };
  const single = w?.kind === "single" ? items[0] : undefined;
  const reachable = items.find((i) => i.status === "complete") ?? items.find((i) => i.status === "partial");
  const url = detail?.meta.url?.replace(/^http:/, "https:");
  const offline = roots.filter((r) => r.reachable === false).map((r) => r.root_id);

  const renderItems = () => {
    const out: React.ReactNode[] = [];
    // 合集里的多P稿件：各分P前面写上稿件的标题
    let archive: string | null = null;
    for (const it of items) {
      const title = w?.kind === "archive" ? null : (it.archive_title ?? null);
      if (title && title !== archive)
        out.push(
          <div key={`a-${it.item_id}`} className={s.section}>
            {title}
          </div>,
        );
      archive = title;
      out.push(<ItemRow key={it.item_id} it={it} open={expanded.has(it.item_id)} busy={busy} onToggle={toggle} actions={actions} />);
    }
    return out;
  };

  return (
    <OverlayDrawer open={open} onOpenChange={(_, d) => !d.open && onClose()} position="end" size="medium" {...surfaceMotion}>
      <DrawerHeader>
        <DrawerHeaderTitle action={<Button appearance="subtle" icon={<Dismiss24Regular />} onClick={onClose} aria-label={tr`关闭`} />}>{w?.title ?? tr`正在读取…`}</DrawerHeaderTitle>
      </DrawerHeader>
      <DrawerBody>
        {w && (
          <div className={s.work}>
            <div className={s.cover}>
              <PosterCover url={detail?.meta.cover || w.cover} dim={w.status === "unreachable"} />
            </div>
            <div className={s.info}>
              <Text>{[workLabel(w), countLabel(w)].filter(Boolean).join(" · ")}</Text>
              {w.uploader && (
                <Link as="button" title={tr`只看 ${w.uploader} 的作品`} onClick={() => onUploader(w.uploader)}>
                  {w.uploader}
                </Link>
              )}
              <span className={s.muted}>
                {[w.pubtime > 0 && tr`${fmtTime(w.pubtime * 1000).slice(0, 10)} 发布`, tr`${fmtTime(w.last_added_at_ms)} 加入`].filter(Boolean).join(" · ")}
              </span>
              <WorkBadge w={w} />
              {detail?.meta.description && <Description key={w.work_id} text={detail.meta.description} />}
              {!!detail?.meta.tags?.length && <span className={s.muted}>{detail.meta.tags.join(tr`、`)}</span>}
              {/* 只给当前状态下用得上的操作 */}
              <div className={s.actions}>
                {w.unreachable_count > 0 && offline.length > 0 && (
                  <Button size="small" icon={<ArrowRouting20Regular />} onClick={() => actions.relocate(offline)}>
                    {tr`重新指定位置`}
                  </Button>
                )}
                {reachable && (
                  <Button
                    size="small"
                    icon={<FolderOpen20Regular />}
                    onClick={() => void libApi.reveal({ target: "item", item_id: reachable.item_id }).catch((e: unknown) => notify.error(e, tr`无法打开所在文件夹`))}
                  >
                    {tr`打开文件夹`}
                  </Button>
                )}
                <Button size="small" icon={<ArrowSync20Regular />} disabledFocusable={busy || !detail} onClick={() => actions.check(scope)}>
                  {tr`检查文件`}
                </Button>
                {w.missing_count > 0 && (
                  <Button size="small" icon={<Search20Regular />} disabledFocusable={busy || !detail} onClick={() => actions.findMoved(scope)}>
                    {tr`查找文件…`}
                  </Button>
                )}
                <Button size="small" icon={<DocumentSync20Regular />} disabledFocusable={busy || !detail} onClick={() => actions.refresh(scope)}>
                  {tr`刷新信息`}
                </Button>
                {url && (
                  <Button size="small" icon={<Open20Regular />} onClick={() => void openInBrowser(url).catch((e: unknown) => notify.error(e, tr`没有打开浏览器`))}>
                    {tr`在浏览器中打开`}
                  </Button>
                )}
                <Button
                  size="small"
                  appearance="subtle"
                  icon={<Delete20Regular />}
                  disabledFocusable={!detail}
                  onClick={() => actions.remove({ ids: items.map((i) => i.item_id), title: w.title })}
                >
                  {tr`移除…`}
                </Button>
              </div>
            </div>
          </div>
        )}
        {error ? (
          <Text>{tr`读取作品失败：${errorText(error)}`}</Text>
        ) : !detail ? (
          <Spinner size="tiny" label={tr`正在读取…`} labelPosition="after" style={{ marginTop: 12, justifyContent: "start" }} />
        ) : single ? (
          <ItemFiles itemId={single.item_id} />
        ) : (
          <>
            {renderItems()}
            {detail.files.length > 0 && (
              <>
                <div className={s.section}>{tr`共用的文件`}</div>
                {detail.files.map((f) => (
                  <FileLine key={f.file_id} f={f} onChanged={() => void useLibrary.getState().reload()} />
                ))}
              </>
            )}
          </>
        )}
      </DrawerBody>
    </OverlayDrawer>
  );
}

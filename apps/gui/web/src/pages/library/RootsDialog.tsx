/**
 * 媒体库文件夹（草案 03 §5）：改名、检查、重新指定位置与撤销，移除已经没有记录的。
 * 磁盘换了盘符时 core 给出现在的位置，确认后先抽样核对再更新；不自动修改。
 */
import { useEffect, useRef, useState } from "react";
import {
  Button,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Input,
  Menu,
  MenuItem,
  MenuList,
  MenuPopover,
  MenuTrigger,
  MessageBar,
  MessageBarActions,
  MessageBarBody,
  MessageBarTitle,
  Text,
  makeStyles,
  tokens,
} from "@fluentui/react-components";
import { Add20Regular, ArrowRouting20Regular, MoreHorizontal20Regular } from "@fluentui/react-icons";
import { library as libApi } from "../../core/api";
import type { CheckScope, RelocateReport, RootView } from "../../core/types.gen";
import { useNotify } from "../../components/notify";
import { useLibrary } from "../../store/library";
import { useSurfaceMotion } from "../../theme/context";
import { tr } from "../../i18n";

const useStyles = makeStyles({
  root: {
    display: "grid",
    gridTemplateColumns: "minmax(0,1fr) auto",
    alignItems: "center",
    gap: "4px 12px",
    padding: "10px 0",
    borderTop: "1px solid var(--b23-stroke)",
    ":first-child": { borderTop: "none" },
  },
  name: { display: "grid", minWidth: 0 },
  path: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3, overflowWrap: "anywhere" },
  warn: { fontSize: tokens.fontSizeBase200, color: tokens.colorStatusWarningForeground1, overflowWrap: "anywhere" },
});

export type Relocating = { root: RootView; report?: RelocateReport };

/** 磁盘在新的盘符上：核对后改用新位置；大部分文件对不上时交给对话框，由用户决定 */
function useMoveRoot(onMismatch: (r: Relocating) => void) {
  const notify = useNotify();
  const [busy, setBusy] = useState(false);
  const move = async (root: RootView) => {
    if (!root.moved_to) return;
    setBusy(true);
    try {
      const report = await libApi.relocatePreview(root.root_id, root.moved_to);
      if (!report.passed) {
        onMismatch({ root, report });
        return;
      }
      await libApi.relocateCommit(root.root_id, report.new_path);
      notify.info(tr`已改用新位置`, tr`${report.new_path}（可以在“媒体库文件夹”中撤销）`, "success");
      await useLibrary.getState().reload();
    } catch (e) {
      notify.error(e, tr`没有改用新位置`);
    } finally {
      setBusy(false);
    }
  };
  return { busy, move };
}

/** 页面顶部的提示：访问不了的文件夹 */
export function OfflineRoot({ root, onRelocate }: { root: RootView; onRelocate: (r: Relocating) => void }) {
  const { busy, move } = useMoveRoot(onRelocate);
  return (
    <MessageBar intent="warning">
      <MessageBarBody>
        <MessageBarTitle>{root.label ?? root.path}</MessageBarTitle>
        {root.moved_to ? tr`所在的磁盘换了盘符，现在在 ${root.moved_to}。` : tr`未找到，请检查磁盘是否接入，或重新指定位置。`}
      </MessageBarBody>
      <MessageBarActions>
        {root.moved_to && (
          <Button size="small" appearance="primary" disabledFocusable={busy} onClick={() => void move(root)}>
            {tr`改用新位置`}
          </Button>
        )}
        <Button size="small" icon={<ArrowRouting20Regular />} onClick={() => onRelocate({ root })}>
          {tr`重新指定位置`}
        </Button>
      </MessageBarActions>
    </MessageBar>
  );
}

function RootRow({ root, onRelocate, onCheck }: { root: RootView; onRelocate: (r: Relocating) => void; onCheck: (scope: CheckScope) => void }) {
  const s = useStyles();
  const notify = useNotify();
  const busy = useLibrary((x) => x.op !== null);
  const { busy: moving, move } = useMoveRoot(onRelocate);
  const [name, setName] = useState<string | null>(null);
  const cancelled = useRef(false);
  const input = useRef<HTMLInputElement>(null);
  const editing = name !== null;
  // 点了"改名"就把焦点放进输入框（等菜单关闭、归还焦点之后）
  useEffect(() => {
    if (!editing) return;
    const id = setTimeout(() => input.current?.select(), 50);
    return () => clearTimeout(id);
  }, [editing]);
  const run = (p: Promise<unknown>, what: string) =>
    void p.then(() => useLibrary.getState().reload()).catch((e: unknown) => notify.error(e, what));
  const saveName = () => {
    const label = name?.trim() || null;
    setName(null);
    if (!cancelled.current && label !== (root.label ?? null)) run(libApi.renameRoot(root.root_id, label), tr`没有改名`);
    cancelled.current = false;
  };
  const previous = root.path_history.at(-1);
  return (
    <div className={s.root}>
      <div className={s.name}>
        {name === null ? (
          <Text weight="semibold" style={{ overflowWrap: "anywhere" }}>
            {root.label ?? root.path}
          </Text>
        ) : (
          <Input
            ref={input}
            size="small"
            value={name}
            placeholder={root.path}
            aria-label={tr`文件夹的名称`}
            onChange={(_, d) => setName(d.value)}
            onBlur={saveName}
            onKeyDown={(e) => {
              if (e.key === "Enter") e.currentTarget.blur();
              if (e.key === "Escape") {
                // 只取消改名，不关闭对话框
                e.stopPropagation();
                cancelled.current = true;
                e.currentTarget.blur();
              }
            }}
          />
        )}
        <span className={s.path}>
          {root.label && `${root.path} · `}
          {tr`${root.file_count} 个文件`}
        </span>
        {root.reachable === false && <span className={s.warn}>{root.moved_to ? tr`磁盘换了盘符，现在在 ${root.moved_to}` : tr`未找到`}</span>}
      </div>
      <span style={{ display: "flex", gap: 6 }}>
        {root.reachable === false && root.moved_to && (
          <Button size="small" disabledFocusable={moving} onClick={() => void move(root)}>
            {tr`改用新位置`}
          </Button>
        )}
        <Menu>
          <MenuTrigger disableButtonEnhancement>
            <Button size="small" appearance="subtle" icon={<MoreHorizontal20Regular />} aria-label={tr`更多：${root.label ?? root.path}`} />
          </MenuTrigger>
          <MenuPopover>
            <MenuList>
              <MenuItem onClick={() => setName(root.label ?? "")}>{tr`改名`}</MenuItem>
              <MenuItem disabled={busy} onClick={() => onCheck({ scope: "root", root_id: root.root_id })}>
                {tr`检查文件`}
              </MenuItem>
              <MenuItem subText={tr`文件夹移动过、改过名时用`} onClick={() => onRelocate({ root })}>
                {tr`重新指定位置…`}
              </MenuItem>
              {previous && (
                <MenuItem subText={previous} onClick={() => run(libApi.undoRelocate(root.root_id), tr`没有改回原来的位置`)}>
                  {tr`改回原来的位置`}
                </MenuItem>
              )}
              <MenuItem
                disabled={root.file_count > 0}
                subText={root.file_count > 0 ? tr`还有文件记录，不能移除` : tr`不删除磁盘上的文件夹`}
                onClick={() => run(libApi.removeRoot(root.root_id), tr`没有移除`)}
              >
                {tr`从列表中移除`}
              </MenuItem>
            </MenuList>
          </MenuPopover>
        </Menu>
      </span>
    </div>
  );
}

interface Props {
  onClose: () => void;
  onRelocate: (r: Relocating) => void;
  onCheck: (scope: CheckScope) => void;
  onAdopt: () => void;
}

export function RootsDialog({ onClose, onRelocate, onCheck, onAdopt }: Props) {
  const surfaceMotion = useSurfaceMotion();
  const roots = useLibrary((x) => x.roots);
  const busy = useLibrary((x) => x.op !== null);
  return (
    <Dialog open onOpenChange={(_, d) => !d.open && onClose()} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 600 }}>
        <DialogBody style={{ maxHeight: "calc(100vh - 88px)" }}>
          <DialogTitle>{tr`媒体库文件夹`}</DialogTitle>
          <DialogContent>
            {roots.length === 0 && <Text>{tr`还没有文件夹：下载的保存位置会自动加入`}</Text>}
            {roots.map((r) => (
              <RootRow key={r.root_id} root={r} onRelocate={onRelocate} onCheck={onCheck} />
            ))}
          </DialogContent>
          <DialogActions>
            <Button icon={<Add20Regular />} disabledFocusable={busy} onClick={onAdopt}>
              {tr`添加文件夹…`}
            </Button>
            <Button appearance="primary" onClick={onClose}>{tr`完成`}</Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

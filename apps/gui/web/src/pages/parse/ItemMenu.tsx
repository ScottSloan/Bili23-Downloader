/**
 * 条目的右键菜单（卡片与列表视图共用）。键盘：焦点在条目上时按 Shift+F10 或菜单键。
 * 菜单只有一份，按打开的位置定位；关掉菜单或从菜单打开的对话框后，焦点回到原来的条目。
 */
import { useMemo, useState } from "react";
import { Menu, MenuDivider, MenuItem, MenuList, MenuPopover } from "@fluentui/react-components";
import { ArrowDownload20Regular, Copy20Regular, DocumentSearch20Regular, Image20Regular, Info20Regular, Open20Regular } from "@fluentui/react-icons";
import { openUrl as openInBrowser } from "@tauri-apps/plugin-opener";
import type { ParseItem, ParseSession } from "../../model/parse";
import { selectable } from "../../model/parse";
import { useParse } from "../../store";
import { useNotify } from "../../components/notify";
import { CoverDialog, DetailDialog } from "./ItemDialogs";
import { locate } from "./rows";
import { tr } from "../../i18n";

export interface MenuTarget {
  it: ParseItem;
  /** 打开菜单的条目元素：定位、还原焦点用 */
  el: HTMLElement;
  /** 鼠标位置；用键盘打开时没有，菜单贴着条目 */
  at?: { x: number; y: number };
}

export type OpenMenu = (target: MenuTarget) => void;

/** 条目元素上的属性：右键、菜单键（浏览器同样发出 contextmenu）打开菜单 */
export function menuProps(it: ParseItem, open: OpenMenu) {
  return {
    "aria-haspopup": "menu" as const,
    "aria-keyshortcuts": "Shift+F10",
    onContextMenu: (e: React.MouseEvent<HTMLElement>) => {
      e.preventDefault();
      const el = e.currentTarget;
      const r = el.getBoundingClientRect();
      const inside = e.clientX > r.left && e.clientX < r.right && e.clientY > r.top && e.clientY < r.bottom;
      open({ it, el, at: inside ? { x: e.clientX, y: e.clientY } : undefined });
    },
  };
}

/** Shift+F10 打开菜单（macOS 的 WebView 不会为它发出 contextmenu）；处理了返回 true */
export function menuKey(e: React.KeyboardEvent<HTMLElement>, it: ParseItem, open: OpenMenu): boolean {
  if (e.key !== "F10" || !e.shiftKey) return false;
  e.preventDefault();
  open({ it, el: e.currentTarget });
  return true;
}

export function ItemMenu({ session, target, onClose, onDownloadSingle }: { session: ParseSession; target: MenuTarget | null; onClose: () => void; onDownloadSingle: (it: ParseItem) => void }) {
  const openUrl = useParse((x) => x.openUrl);
  const notify = useNotify();
  const [dialog, setDialog] = useState<{ kind: "cover" | "detail"; target: MenuTarget } | null>(null);
  // 虚拟列表滚动、切换视图后原来的元素可能已经不在
  const refocus = (t: MenuTarget | null) => setTimeout(() => t?.el.isConnected && t.el.focus(), 0);
  const positioning = useMemo(
    () => ({
      position: "below" as const,
      align: "start" as const,
      target: target && {
        contextElement: target.el,
        getBoundingClientRect: () => (target.at ? new DOMRect(target.at.x, target.at.y, 0, 0) : target.el.getBoundingClientRect()),
      },
    }),
    [target],
  );
  const it = target?.it;
  const url = it?.url;
  const interactive = !!it && !!locate(session, it.id)?.src.interactive;

  return (
    <>
      <Menu
        open={!!target}
        positioning={positioning}
        onOpenChange={(e, d) => {
          if (d.open) return;
          onClose();
          if (e.type === "keydown") refocus(target);
        }}
      >
        <MenuPopover onContextMenu={(e) => e.preventDefault()}>
          <MenuList>
            <MenuItem icon={<Open20Regular />} disabled={!url} onClick={() => url && void openInBrowser(url).catch((e: unknown) => notify.error(e, tr`没有打开浏览器`))}>
              {tr`在浏览器中打开`}
            </MenuItem>
            <MenuItem
              icon={<Copy20Regular />}
              disabled={!url}
              onClick={() =>
                url &&
                void navigator.clipboard.writeText(url).then(
                  () => notify.info(tr`链接已复制`, undefined, "success"),
                  (e: unknown) => notify.error(e, tr`链接没有复制`),
                )
              }
            >
              {tr`复制链接`}
            </MenuItem>
            <MenuDivider />
            {/* 剧情节点的链接就是整个互动视频，单独解析没有意义 */}
            <MenuItem icon={<DocumentSearch20Regular />} disabled={!url || interactive} subText={tr`在新标签页里打开，不展开所在的合集`} onClick={() => url && void openUrl(url, "target_only").catch((e: unknown) => notify.error(e, tr`解析失败`))}>
              {tr`只解析此项`}
            </MenuItem>
            {it && !it.parts && (
              <MenuItem icon={<ArrowDownload20Regular />} disabled={!selectable(it)} subText={tr`立即下载，只用标题命名，不分目录`} onClick={() => onDownloadSingle(it)}>
                {tr`作为单个视频下载`}
              </MenuItem>
            )}
            <MenuDivider />
            <MenuItem icon={<Image20Regular />} disabled={!it?.cover} onClick={() => target && setDialog({ kind: "cover", target })}>
              {tr`查看封面`}
            </MenuItem>
            <MenuItem icon={<Info20Regular />} onClick={() => target && setDialog({ kind: "detail", target })}>
              {tr`查看详细信息`}
            </MenuItem>
          </MenuList>
        </MenuPopover>
      </Menu>
      {dialog?.kind === "cover" && (
        <CoverDialog
          it={dialog.target.it}
          onClose={() => {
            setDialog(null);
            refocus(dialog.target);
          }}
        />
      )}
      {dialog?.kind === "detail" && (
        <DetailDialog
          it={dialog.target.it}
          sessionId={session.id}
          onClose={() => {
            setDialog(null);
            refocus(dialog.target);
          }}
        />
      )}
    </>
  );
}

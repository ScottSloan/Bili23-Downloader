/**
 * 标题栏的窗口按钮：
 * - Windows / Linux：右上角"最小化 / 最大化 / 关闭"（Tauri 无边框窗口自绘，调用窗口 API）；
 * - macOS：系统自带的红绿灯（`titleBarStyle: "Overlay"`，见 tauri.macos.conf.json），这里只留出同样大小的位置。
 *
 * 标题栏的空白处带 `data-tauri-drag-region`，可以拖动窗口、双击最大化。
 */
import { useEffect, useState } from "react";
import { makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { Dismiss16Regular, Square16Regular, SquareMultiple16Regular, Subtract16Regular } from "@fluentui/react-icons";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { inTauri } from "../core/invoke";
import { tr } from "../i18n";

export type Platform = "windows" | "mac";

function detect(): Platform {
  const nav = navigator as Navigator & { userAgentData?: { platform?: string } };
  const p = nav.userAgentData?.platform ?? navigator.platform ?? "";
  return /mac/i.test(p) ? "mac" : "windows";
}
const DETECTED = detect();

export function usePlatform(): Platform {
  return DETECTED;
}

/** 标题栏可拖动区域的属性 */
export const dragRegion = { "data-tauri-drag-region": true } as const;

const useStyles = makeStyles({
  win: { display: "flex", height: "100%" },
  winBtn: {
    width: "46px",
    height: "100%",
    display: "grid",
    placeItems: "center",
    color: tokens.colorNeutralForeground2,
    border: "none",
    background: "transparent",
    padding: 0,
    cursor: "default",
    ":hover": { background: tokens.colorSubtleBackgroundHover },
  },
  winClose: { ":hover": { background: "#C42B1C", color: "#fff" } },
});

/** Windows 式：最小化 / 最大化 / 关闭 */
export function WindowsButtons() {
  const s = useStyles();
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    if (!inTauri) return;
    const win = getCurrentWindow();
    void win.isMaximized().then(setMaximized);
    const off = win.onResized(() => void win.isMaximized().then(setMaximized));
    return () => void off.then((f) => f());
  }, []);
  const act = (fn: (w: ReturnType<typeof getCurrentWindow>) => Promise<void>) => () => {
    if (inTauri) void fn(getCurrentWindow());
  };
  return (
    <div className={s.win}>
      <button type="button" className={s.winBtn} title={tr`最小化`} aria-label={tr`最小化`} onClick={act((w) => w.minimize())}>
        <Subtract16Regular />
      </button>
      <button type="button" className={s.winBtn} title={maximized ? tr`向下还原` : tr`最大化`} aria-label={maximized ? tr`向下还原` : tr`最大化`} onClick={act((w) => w.toggleMaximize())}>
        {maximized ? <SquareMultiple16Regular /> : <Square16Regular />}
      </button>
      <button type="button" className={mergeClasses(s.winBtn, s.winClose)} title={tr`关闭`} aria-label={tr`关闭`} onClick={act((w) => w.close())}>
        <Dismiss16Regular />
      </button>
    </div>
  );
}

/** macOS：系统红绿灯占的位置（三个灯约 52px 宽，左边距 20px） */
export function TrafficLightsSpace({ className }: { className?: string }) {
  return <span className={className} style={{ display: "inline-block", width: 58, flexShrink: 0 }} aria-hidden />;
}

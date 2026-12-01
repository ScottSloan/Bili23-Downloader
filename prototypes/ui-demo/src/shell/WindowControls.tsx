/**
 * 标题栏的窗口按钮，两种样式：
 * - Windows：右上角"最小化 / 最大化 / 关闭"（Tauri 无边框窗口自绘）；
 * - macOS：左上角红绿灯（P5 中用系统自带的红绿灯，`titleBarStyle: "Overlay"`，这里只是同样大小、位置的示意）。
 *
 * 选择规则：设置为 auto 时按系统判断（P5 由 Tauri 的 `platform()` 提供；demo 用浏览器的 UA 推断），
 * demo 控制台可以强制切换，便于对照两种布局。
 */
import { makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { Dismiss16Regular, Square16Regular, Subtract16Regular } from "@fluentui/react-icons";
import { useUi } from "../store";

export type Platform = "windows" | "mac";

function detect(): Platform {
  const nav = navigator as Navigator & { userAgentData?: { platform?: string } };
  const p = nav.userAgentData?.platform ?? navigator.platform ?? "";
  return /mac/i.test(p) ? "mac" : "windows";
}
const DETECTED = detect();

export function usePlatform(): Platform {
  const pref = useUi((x) => x.windowControls);
  return pref === "auto" ? DETECTED : pref;
}

const useStyles = makeStyles({
  win: { display: "flex", height: "100%" },
  winBtn: {
    width: "46px",
    height: "100%",
    display: "grid",
    placeItems: "center",
    color: tokens.colorNeutralForeground2,
    ":hover": { background: tokens.colorSubtleBackgroundHover },
  },
  winClose: { ":hover": { background: "#C42B1C", color: "#fff" } },
  lights: {
    display: "flex",
    alignItems: "center",
    gap: "8px",
    flexShrink: 0,
    // 悬停整组时三个灯都显示符号（与 macOS 一致）
    ":hover .b23-glyph": { opacity: 1 },
  },
  light: {
    width: "12px",
    height: "12px",
    borderRadius: "50%",
    display: "grid",
    placeItems: "center",
    boxShadow: "inset 0 0 0 0.5px rgba(0,0,0,.25)",
    color: "rgba(0,0,0,.6)",
    fontSize: "10px",
    lineHeight: 1,
    fontWeight: 700,
    cursor: "default",
  },
  glyph: { opacity: 0, transitionProperty: "opacity", transitionDuration: tokens.durationFaster },
});

/** Windows 式：最小化 / 最大化 / 关闭 */
export function WindowsButtons() {
  const s = useStyles();
  return (
    <div className={s.win}>
      <span className={s.winBtn} title="最小化（示意）">
        <Subtract16Regular />
      </span>
      <span className={s.winBtn} title="最大化（示意）">
        <Square16Regular />
      </span>
      <span className={mergeClasses(s.winBtn, s.winClose)} title="关闭（示意）">
        <Dismiss16Regular />
      </span>
    </div>
  );
}

/** macOS 式：红绿灯（关闭 / 最小化 / 全屏） */
export function TrafficLights({ className }: { className?: string }) {
  const s = useStyles();
  const lights = [
    { c: "#FF5F57", g: "×", t: "关闭（示意）" },
    { c: "#FEBC2E", g: "−", t: "最小化（示意）" },
    { c: "#28C840", g: "+", t: "全屏（示意）" },
  ];
  return (
    <div className={mergeClasses(s.lights, className)} aria-hidden>
      {lights.map((l) => (
        <span key={l.c} className={s.light} style={{ background: l.c }} title={l.t}>
          <span className={mergeClasses("b23-glyph", s.glyph)}>{l.g}</span>
        </span>
      ))}
    </div>
  );
}

import { useEffect, useMemo, useState } from "react";
import { FluentProvider } from "@fluentui/react-components";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { MotionConfig } from "motion/react";
import { buildTheme, extraVars, getDirection, type ColorMode } from "./theme/directions";
import { useApp, useConfig, useDownloads, useMicaSupported, useNotices, useParse, useUi } from "./store";
import { AppShell } from "./shell/AppShell";
import { EffectiveCtx } from "./theme/context";

function useMedia(query: string) {
  const [match, setMatch] = useState(() => matchMedia(query).matches);
  useEffect(() => {
    const m = matchMedia(query);
    const on = () => setMatch(m.matches);
    m.addEventListener("change", on);
    return () => m.removeEventListener("change", on);
  }, [query]);
  return match;
}

export function App() {
  const directionId = useUi((s) => s.direction);
  const modePref = useUi((s) => s.mode);
  const motionPref = useUi((s) => s.motion);
  const accent = useUi((s) => s.accent);
  // 启动时取宿主状态、登录状态与版本，读出任务与恢复的解析会话，并开始监听 core 事件
  useEffect(() => {
    void useApp
      .getState()
      .init()
      .then(() => {
        if (useApp.getState().status?.start_error) return;
        void useConfig
          .getState()
          .load()
          .catch((e: unknown) => console.warn("读取配置失败", e));
        void useNotices
          .getState()
          .init()
          .catch((e: unknown) => console.warn("读取通知失败", e));
        useDownloads.getState().init();
        useParse.getState().init();
      });
  }, []);
  const zoom = useUi((s) => s.zoom);
  useEffect(() => {
    if (isTauri()) void getCurrentWebview().setZoom(zoom).catch((e: unknown) => console.warn("界面缩放没有生效", e));
  }, [zoom]);
  const sysDark = useMedia("(prefers-color-scheme: dark)");
  const sysReduce = useMedia("(prefers-reduced-motion: reduce)");
  const mode: ColorMode = modePref === "system" ? (sysDark ? "dark" : "light") : modePref;
  const reduce = motionPref === "system" ? sysReduce : motionPref === "reduce";
  const dir = getDirection(directionId);
  const theme = useMemo(() => buildTheme(dir, mode, accent), [dir, mode, accent]);
  // 启用云母效果时窗口底色透明，露出系统的窗口材质；内容区与卡片仍是实色
  const micaOn = useUi((s) => s.desktop.mica);
  const mica = useMicaSupported() && micaOn;
  const vars = useMemo(() => ({ ...extraVars(dir, mode, accent), ...(mica && { "--b23-app": "transparent" }) }), [dir, mode, accent, mica]);
  // 对话框、抽屉、弹出层渲染在 Fluent 的 portal 里，不在下面这个 FluentProvider 的 DOM 子树中，
  // 所以扩展变量（--b23-*）、明暗与"减少动态效果"的标记都写到 <html> 上，portal 里也生效
  useEffect(() => {
    const root = document.documentElement;
    Object.entries(vars).forEach(([k, v]) => root.style.setProperty(k, v));
  }, [vars]);
  useEffect(() => {
    document.documentElement.dataset.mode = mode;
    document.documentElement.classList.toggle("b23-reduce-motion", reduce);
  }, [mode, reduce]);

  return (
    <FluentProvider
      theme={theme}
      style={{ height: "100%", background: "var(--b23-app)", ...(vars as React.CSSProperties) }}
    >
      <EffectiveCtx.Provider value={{ mode, reduceMotion: reduce }}>
        <MotionConfig reducedMotion={reduce ? "always" : "never"}>
          <AppShell />
        </MotionConfig>
      </EffectiveCtx.Provider>
    </FluentProvider>
  );
}

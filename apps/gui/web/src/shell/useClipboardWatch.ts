/**
 * 识别剪贴板中的链接（设置 → 解析，默认关闭）：启动后和窗口获得焦点时各查一次，有新链接就在新标签页中解析。
 * 哪些内容算链接由 core 判断；失去焦点时把当前内容记为已看过，在本程序里复制的内容不会被识别。
 */
import { useEffect } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useNotify } from "../components/notify";
import { clipboard } from "../core/api";
import { inTauri } from "../core/invoke";
import { useApp, useParse, useUi } from "../store";

const warn = (e: unknown) => console.warn("识别剪贴板失败", e);

export function useClipboardWatch() {
  const enabled = useUi((x) => x.clipboardWatch);
  // core 启动成功后才能解析
  const ready = useApp((x) => !!x.status && !x.status.start_error);
  const notify = useNotify();

  useEffect(() => {
    if (!inTauri || !enabled || !ready) return;
    let alive = true;

    const check = async (startup: boolean) => {
      // 正在填对话框（下载选项、登录……）时不打断，这份内容就不识别了（2.x 也是如此）
      if (document.querySelector('[role="dialog"],[role="alertdialog"]')) return;
      const link = await clipboard.takeLink();
      if (!link || !alive) return;
      const opened = useParse.getState().sessions.some((s) => s.sources.some((x) => x.input === link));
      // 启动时剪贴板里可能还是上次解析过的链接
      const parsed = startup && useUi.getState().recentParses.some((r) => r.url === link);
      if (opened || parsed) return;
      useUi.getState().setPage("parse");
      const r = await useParse.getState().openUrl(link);
      notify.info("已解析剪贴板中的链接", link);
      if (!r || !useUi.getState().clipboardOptions) return;
      await useParse.getState().settle(r.sessionId, r.op);
      useParse.getState().setOptionsFor(r.sessionId);
    };

    check(true).catch(warn);
    const unlisten = getCurrentWindow().onFocusChanged(({ payload: focused }) => {
      (focused ? check(false) : clipboard.markSeen()).catch(warn);
    });
    return () => {
      alive = false;
      void unlisten.then((off) => off());
    };
  }, [enabled, ready, notify.info]); // eslint-disable-line react-hooks/exhaustive-deps
}

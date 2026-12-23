/**
 * 关闭窗口时的询问（设置 › 窗口与通知 › 关闭窗口时，默认"每次询问"）：宿主拦下关闭操作后发来事件，这里问完再告诉它。
 * 没有托盘时宿主直接退出，不会走到这里。
 */
import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Button, Checkbox, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle } from "@fluentui/react-components";
import { useNotify } from "../components/notify";
import { desktop } from "../core/api";
import { inTauri } from "../core/invoke";
import { useDownloads, useUi } from "../store";
import { flushUiPrefs } from "../store/uiPrefsStorage";
import { useSurfaceMotion } from "../theme/context";
import { tr } from "../i18n";

export function CloseDialog() {
  const [open, setOpen] = useState(false);
  const [remember, setRemember] = useState(false);
  const active = useDownloads((x) => x.tasks.filter((t) => t.status === "downloading" || t.status === "merging").length);
  const surfaceMotion = useSurfaceMotion();
  const notify = useNotify();

  useEffect(() => {
    if (!inTauri) return;
    const off = listen("desktop://close-requested", () => {
      setRemember(false);
      setOpen(true);
    });
    return () => void off.then((f) => f());
  }, []);

  const choose = async (action: "tray" | "exit") => {
    setOpen(false);
    if (remember) {
      useUi.getState().setDesktop({ close_action: action });
      // 程序马上要退出，等不到延迟写盘
      await flushUiPrefs();
    }
    await desktop.close(action).catch((e: unknown) => notify.error(e, tr`窗口没有关闭`));
  };

  return (
    <Dialog open={open} modalType="alert" onOpenChange={(_, d) => !d.open && setOpen(false)} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 460 }}>
        <DialogBody>
          <DialogTitle>{tr`要退出程序吗？`}</DialogTitle>
          <DialogContent>
            <p style={{ margin: "0 0 12px" }}>
              {active > 0
                ? tr`有 ${active} 个任务正在下载。退出后会暂停，下次打开程序时自动接着下载；最小化到托盘会继续下载。`
                : tr`也可以最小化到托盘，需要时点托盘图标打开。`}
            </p>
            <Checkbox label={tr`记住选择，以后不再询问`} checked={remember} onChange={(_, d) => setRemember(!!d.checked)} />
          </DialogContent>
          <DialogActions fluid>
            <Button onClick={() => setOpen(false)}>{tr`取消`}</Button>
            <Button onClick={() => void choose("exit")}>{tr`退出程序`}</Button>
            <Button appearance="primary" onClick={() => void choose("tray")}>
              {tr`最小化到托盘`}
            </Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

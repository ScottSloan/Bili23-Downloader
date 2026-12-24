/** 新版本提示（`system.check_update`）：启动后自动检查一次，设置里也可以手动检查；只给出下载页，不自动安装。 */
import { useEffect } from "react";
import { Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, Text, tokens } from "@fluentui/react-components";
import { openUrl } from "@tauri-apps/plugin-opener";
import { create } from "zustand";
import { useNotify } from "../components/notify";
import { system } from "../core/api";
import type { UpdateInfo } from "../core/types.gen";
import { useConfig } from "../store/config";
import { useSurfaceMotion } from "../theme/context";
import { tr } from "../i18n";

/** 启动后过一会儿再检查，不和启动时的工作抢资源 */
const AUTO_CHECK_DELAY_MS = 10_000;

const useUpdate = create<{ info: UpdateInfo | null; open: boolean }>(() => ({ info: null, open: false }));

/** 检查更新，有新版本时弹出说明；自动检查时不提示用户选择跳过的版本 */
export async function checkUpdate(manual: boolean): Promise<UpdateInfo> {
  const info = await system.checkUpdate(manual);
  if (info.should_update && !info.skipped) useUpdate.setState({ info, open: true });
  return info;
}

export function UpdateDialog() {
  const { info, open } = useUpdate();
  const setConfig = useConfig((s) => s.set);
  const notify = useNotify();
  const surfaceMotion = useSurfaceMotion();

  useEffect(() => {
    const t = setTimeout(() => void checkUpdate(false).catch((e: unknown) => console.warn("自动检查更新失败", e)), AUTO_CHECK_DELAY_MS);
    return () => clearTimeout(t);
  }, []);

  const close = () => useUpdate.setState({ open: false });
  const skip = () => {
    close();
    if (info) void setConfig("update.skipped_version", info.version).catch((e) => notify.error(e, tr`设置没有保存`));
  };
  const download = () => {
    close();
    if (info) void openUrl(info.url).catch((e) => notify.error(e, tr`打不开下载页`));
  };

  return (
    <Dialog open={open} onOpenChange={(_, d) => !d.open && close()} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 560 }}>
        <DialogBody>
          <DialogTitle>{tr`有新版本 `}{info?.version}</DialogTitle>
          <DialogContent>
            <div style={{ display: "grid", gap: 8 }}>
              <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
                {tr`当前版本 `}{info?.current_version}
                {info?.prerelease ? tr` · 新版本是预发布版本` : ""}
              </Text>
              {info?.title && <Text weight="semibold">{info.title}</Text>}
              <Text style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>{info?.notes || tr`这个版本没有更新说明`}</Text>
            </div>
          </DialogContent>
          <DialogActions>
            {!info?.required && <Button onClick={skip}>{tr`跳过这个版本`}</Button>}
            <Button onClick={close}>{tr`以后再说`}</Button>
            <Button appearance="primary" onClick={download}>
              {tr`前往下载`}
            </Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

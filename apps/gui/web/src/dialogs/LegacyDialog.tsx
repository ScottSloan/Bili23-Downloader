/**
 * 检测到旧版（1.x / 2.x）时提示可以卸载（ADR-002 第 4 节）：macOS、Linux 启动时检测，Windows 由安装程序提示。
 * 在首次启动说明之后出现；勾选"不再提示"之前每次启动都会提示。
 */
import { useEffect, useState } from "react";
import { Button, Checkbox, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, Input, Text } from "@fluentui/react-components";
import { useNotify } from "../components/notify";
import { system } from "../core/api";
import { inTauri } from "../core/invoke";
import type { LegacyInstall } from "../core/types.gen";
import { useApp, useUi } from "../store";
import { useSurfaceMotion } from "../theme/context";
import { TERMS_VERSION } from "./Policies";
import { tr } from "../i18n";

export function LegacyDialog({ hydrated }: { hydrated: boolean }) {
  const wanted = useUi((x) => hydrated && x.acceptedTerms >= TERMS_VERSION && x.firstRunSeen && !x.legacyPromptOff);
  const loginOpen = useUi((x) => x.loginOpen);
  const ready = useApp((x) => !!x.status && !x.status.start_error);
  const [found, setFound] = useState<LegacyInstall | null>(null);
  const [never, setNever] = useState(false);
  const [copied, setCopied] = useState(false);
  const surfaceMotion = useSurfaceMotion();
  const notify = useNotify();

  useEffect(() => {
    if (!inTauri || !wanted || !ready) return;
    let alive = true;
    system
      .legacyInstall()
      .then((l) => alive && setFound(l))
      .catch((e: unknown) => console.warn("检测旧版失败", e));
    return () => {
      alive = false;
    };
  }, [wanted, ready]);

  const close = () => {
    if (never) useUi.getState().setLegacyPromptOff();
    setFound(null);
  };
  const moveToTrash = async () => {
    close();
    try {
      await system.legacyTrash();
      notify.info(tr`旧版已移到废纸篓`, undefined, "success");
    } catch (e) {
      notify.error(e, tr`旧版没有移到废纸篓`);
    }
  };
  const command = found?.uninstall_command;
  const copy = () =>
    navigator.clipboard
      .writeText(command ?? "")
      .then(() => setCopied(true))
      .catch((e: unknown) => notify.error(e, tr`没有复制成功`));

  return (
    <Dialog open={!!found && !loginOpen} onOpenChange={(_, d) => !d.open && close()} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 480 }}>
        <DialogBody>
          <DialogTitle>{tr`检测到旧版 Bili23 Downloader${found?.version ? tr`（版本 ${found.version}）` : ""}`}</DialogTitle>
          <DialogContent>
            <div style={{ display: "grid", gap: 10 }}>
              <Text>{tr`新版不沿用旧版的设置、下载记录和登录状态。不再需要旧版时可以卸载，它的数据会保留；不卸载也没关系，两个版本互不影响。`}</Text>
              {found?.path && <Text>{tr`旧版的位置：${found.path}`}</Text>}
              {command && (
                <>
                  <Text>{tr`在终端中运行下面的命令卸载：`}</Text>
                  <div style={{ display: "flex", gap: 8 }}>
                    <Input readOnly value={command} aria-label={tr`卸载命令`} style={{ flex: 1 }} />
                    <Button onClick={() => void copy()}>{copied ? tr`已复制` : tr`复制`}</Button>
                  </div>
                </>
              )}
              <Checkbox label={tr`不再提示`} checked={never} onChange={(_, d) => setNever(!!d.checked)} />
            </div>
          </DialogContent>
          <DialogActions>
            {found?.can_trash && <Button onClick={() => void moveToTrash()}>{tr`移到废纸篓`}</Button>}
            <Button appearance="primary" onClick={close}>
              {found?.can_trash ? tr`保留旧版` : tr`知道了`}
            </Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

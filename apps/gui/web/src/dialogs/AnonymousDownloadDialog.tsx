/**
 * 未登录时下载的确认（2.x #544，P5-30）：未登录只能取到较低的画质，建任务之前先问一次。
 * 选"登录"会打开登录对话框，登录成功后由调用方继续下载。可以勾选不再提示（设置 › 解析里能重新打开）。
 */
import { useEffect, useState } from "react";
import { Button, Checkbox, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle } from "@fluentui/react-components";
import { useSurfaceMotion } from "../theme/context";
import { useUi } from "../store";
import { tr } from "../i18n";

interface Props {
  open: boolean;
  onLogin: () => void;
  onContinue: () => void;
  onCancel: () => void;
}

export function AnonymousDownloadDialog({ open, onLogin, onContinue, onCancel }: Props) {
  const setConfirm = useUi((x) => x.setConfirmAnonymous);
  const surfaceMotion = useSurfaceMotion();
  const [never, setNever] = useState(false);
  useEffect(() => {
    if (open) setNever(false);
  }, [open]);

  return (
    <Dialog open={open} modalType="alert" onOpenChange={(_, d) => !d.open && onCancel()} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 440 }}>
        <DialogBody>
          <DialogTitle>{tr`还没有登录`}</DialogTitle>
          <DialogContent>
            <p style={{ margin: "0 0 12px" }}>{tr`未登录时只能下载较低的画质，部分内容不能下载。登录后会接着下载。`}</p>
            <Checkbox label={tr`以后不再提示，直接下载`} checked={never} onChange={(_, d) => setNever(!!d.checked)} />
          </DialogContent>
          <DialogActions fluid>
            <Button onClick={onCancel}>{tr`取消`}</Button>
            <Button
              onClick={() => {
                if (never) setConfirm(false);
                onContinue();
              }}
            >
              {tr`仍然下载`}
            </Button>
            <Button appearance="primary" onClick={onLogin}>
              {tr`登录`}
            </Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

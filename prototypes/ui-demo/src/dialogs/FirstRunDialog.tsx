/** 首次启动告知：3.x 不继承 2.x 的数据（ADR-002），可以与 2.x 同时安装 */
import {
  Button,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Text,
} from "@fluentui/react-components";
import { useUi } from "../store";
import { useSurfaceMotion } from "../theme/context";
import { AppMark } from "../components/AppMark";

export function FirstRunDialog() {
  const open = useUi((s) => s.firstRunOpen);
  const setOpen = useUi((s) => s.setFirstRunOpen);
  const setLoginOpen = useUi((s) => s.setLoginOpen);
  const surfaceMotion = useSurfaceMotion();
  return (
    <Dialog open={open} onOpenChange={(_, d) => setOpen(d.open)} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 480 }}>
        <DialogBody>
          <DialogTitle>
            <span style={{ display: "flex", alignItems: "center", gap: 10 }}>
              <AppMark size={28} /> 欢迎使用 Bili23 Downloader
            </span>
          </DialogTitle>
          <DialogContent>
            <div style={{ display: "grid", gap: 8 }}>
              <Text>这是全新的版本，可以和旧版（2.x）同时使用，互不影响。</Text>
              <Text>旧版的设置、下载记录和登录状态不会带过来，需要重新登录。以前下载的文件，在媒体库中添加所在的文件夹就能继续管理。</Text>
            </div>
          </DialogContent>
          <DialogActions>
            <Button appearance="secondary" onClick={() => setOpen(false)}>稍后登录</Button>
            <Button appearance="primary" onClick={() => { setOpen(false); setLoginOpen(true); }}>扫码登录</Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

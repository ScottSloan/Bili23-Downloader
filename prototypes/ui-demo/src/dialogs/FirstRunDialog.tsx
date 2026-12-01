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
  tokens,
} from "@fluentui/react-components";
import { Info24Regular } from "@fluentui/react-icons";
import { useUi } from "../store";
import { AppMark } from "../components/AppMark";

export function FirstRunDialog() {
  const open = useUi((s) => s.firstRunOpen);
  const setOpen = useUi((s) => s.setFirstRunOpen);
  const setLoginOpen = useUi((s) => s.setLoginOpen);
  return (
    <Dialog open={open} onOpenChange={(_, d) => setOpen(d.open)}>
      <DialogSurface style={{ maxWidth: 480 }}>
        <DialogBody>
          <DialogTitle>
            <span style={{ display: "flex", alignItems: "center", gap: 10 }}>
              <AppMark size={28} /> 欢迎使用 Bili23 Downloader
            </span>
          </DialogTitle>
          <DialogContent>
            <div style={{ display: "grid", gap: 12 }}>
              <Text>这是全新的版本，和旧版（2.x）互不影响，可以同时安装。</Text>
              <div style={{ display: "flex", gap: 10, padding: 12, borderRadius: 8, background: tokens.colorNeutralBackground3 }}>
                <Info24Regular style={{ flexShrink: 0, color: tokens.colorBrandForeground1 }} />
                <Text size={300}>
                  新版不会读取旧版的设置、下载记录和登录状态，需要重新登录一次。旧版下载的文件可以在"媒体库"中添加所在文件夹后接管。
                </Text>
              </div>
            </div>
          </DialogContent>
          <DialogActions>
            <Button appearance="secondary" onClick={() => setOpen(false)}>稍后</Button>
            <Button appearance="primary" onClick={() => { setOpen(false); setLoginOpen(true); }}>扫码登录</Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

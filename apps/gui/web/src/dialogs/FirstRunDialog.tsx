/** 首次启动告知：3.x 不继承 2.x 的数据（ADR-002），可以与 2.x 同时安装。只在第一次启动（`ui.json` 里没有记录）时出现。 */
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
import { useLoggedIn, useUi } from "../store";
import { useSurfaceMotion } from "../theme/context";
import { TERMS_VERSION } from "./Policies";
import { AppMark } from "../components/AppMark";
import { tr } from "../i18n";

export function FirstRunDialog({ hydrated }: { hydrated: boolean }) {
  const seen = useUi((s) => s.firstRunSeen);
  const setSeen = useUi((s) => s.setFirstRunSeen);
  const setLoginOpen = useUi((s) => s.setLoginOpen);
  const loggedIn = useLoggedIn();
  const surfaceMotion = useSurfaceMotion();
  const accepted = useUi((s) => s.acceptedTerms >= TERMS_VERSION);
  const open = hydrated && accepted && !seen;
  return (
    <Dialog open={open} onOpenChange={(_, d) => !d.open && setSeen()} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 480 }}>
        <DialogBody>
          <DialogTitle>
            <span style={{ display: "flex", alignItems: "center", gap: 10 }}>
              <AppMark size={28} />{tr` 欢迎使用 Bili23 Downloader`}
            </span>
          </DialogTitle>
          <DialogContent>
            <div style={{ display: "grid", gap: 8 }}>
              <Text>{tr`这是全新的版本，不沿用旧版（2.x）的设置、下载记录和登录状态，需要重新登录。`}</Text>
              <Text>{tr`旧版的数据都原样保留，不会被删除；两个版本可以同时安装和使用。`}</Text>
              <Text>{tr`以前下载的文件，在媒体库中添加所在的文件夹就能继续管理。`}</Text>
            </div>
          </DialogContent>
          <DialogActions>
            <Button appearance="secondary" onClick={setSeen}>{loggedIn ? tr`开始使用` : tr`稍后登录`}</Button>
            {!loggedIn && (
              <Button
                appearance="primary"
                onClick={() => {
                  setSeen();
                  setLoginOpen(true);
                }}
              >
                {tr`扫码登录`}
              </Button>
            )}
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

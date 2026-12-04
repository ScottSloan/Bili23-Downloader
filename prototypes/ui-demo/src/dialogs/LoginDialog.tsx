/**
 * 登录：默认扫码；短信登录在 P5 中打开 WebView 窗口完成极验与登录（P5-03），这里点"打开登录窗口"直接算登录成功。
 * 不提供 Cookie 粘贴入口（避免引导用户手动处理凭据；如需要在 P5 再议）。
 */
import { useEffect, useRef, useState } from "react";
import {
  Button,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Spinner,
  Tab,
  TabList,
  Text,
  tokens,
} from "@fluentui/react-components";
import { CheckmarkCircle48Filled, Phone24Regular, QrCode24Regular } from "@fluentui/react-icons";
import { AnimatePresence, motion } from "motion/react";
import { useUi } from "../store";
import { useSurfaceMotion } from "../theme/context";
import { enter } from "../theme/motion";
import { rng } from "../mock/rand";

/** 二维码占位图案：只是看起来像二维码的随机方块，不能扫描 */
function FakeQr({ faded }: { faded?: boolean }) {
  const r = rng(42);
  const n = 25;
  const cells: React.ReactElement[] = [];
  const finder = (x: number, y: number) => x < 7 && y < 7;
  for (let y = 0; y < n; y++)
    for (let x = 0; x < n; x++) {
      if (finder(x, y) || finder(n - 1 - x, y) || finder(x, n - 1 - y)) continue;
      if (r() < 0.48) cells.push(<rect key={`${x}-${y}`} x={x} y={y} width="1" height="1" />);
    }
  const F = ({ x, y }: { x: number; y: number }) => (
    <g transform={`translate(${x} ${y})`}>
      <rect width="7" height="7" />
      <rect x="1" y="1" width="5" height="5" fill="#fff" />
      <rect x="2" y="2" width="3" height="3" />
    </g>
  );
  return (
    <svg viewBox={`-2 -2 ${n + 4} ${n + 4}`} width="196" height="196" style={{ background: "#fff", borderRadius: 12, opacity: faded ? 0.15 : 1 }}>
      <g fill="#111">
        {cells}
        <F x={0} y={0} />
        <F x={n - 7} y={0} />
        <F x={0} y={n - 7} />
      </g>
    </svg>
  );
}

type QrState = "waiting" | "scanned" | "done";

/** 两种登录方式的内容一样高，切换时对话框不会跳 */
const PANE: React.CSSProperties = { minHeight: 256, display: "grid", justifyItems: "center", alignContent: "center", gap: 14 };

export function LoginDialog() {
  const open = useUi((s) => s.loginOpen);
  const setOpen = useUi((s) => s.setLoginOpen);
  const setLoggedIn = useUi((s) => s.setLoggedIn);
  const surfaceMotion = useSurfaceMotion();
  const [tab, setTab] = useState("qr");
  const [state, setState] = useState<QrState>("waiting");
  const closeBtn = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (open) setTab("qr");
  }, [open]);

  // 只在看着二维码时等待扫码；切到短信登录再切回来，重新开始等
  useEffect(() => {
    if (!open || tab !== "qr") return;
    setState("waiting");
    // 模拟：3 秒后"已扫码"，再 2 秒后"登录成功"
    const a = setTimeout(() => setState("scanned"), 3000);
    const b = setTimeout(() => setState("done"), 5000);
    return () => {
      clearTimeout(a);
      clearTimeout(b);
    };
  }, [open, tab]);

  useEffect(() => {
    if (state === "done") {
      setLoggedIn(true);
      // 标签被禁用、"打开登录窗口"消失后，焦点会掉出对话框，关闭时就回不到打开它的按钮；先移到仍可用的按钮上
      closeBtn.current?.focus();
      const t = setTimeout(() => setOpen(false), 1200);
      return () => clearTimeout(t);
    }
  }, [state, setLoggedIn, setOpen]);

  const caption: Record<QrState, string> = {
    waiting: "请使用哔哩哔哩手机客户端扫码登录",
    scanned: "已扫码，请在手机上确认登录",
    done: "登录成功",
  };

  return (
    <Dialog open={open} onOpenChange={(_, d) => setOpen(d.open)} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 420 }}>
        <DialogBody>
          <DialogTitle>登录</DialogTitle>
          <DialogContent>
            <TabList selectedValue={tab} disabled={state === "done"} onTabSelect={(_, d) => setTab(d.value as string)} style={{ margin: "0 0 12px -12px" }}>
              <Tab value="qr" icon={<QrCode24Regular />}>扫码登录</Tab>
              <Tab value="sms" icon={<Phone24Regular />}>短信登录</Tab>
            </TabList>
            {tab === "qr" ? (
              <div style={PANE}>
                <div style={{ position: "relative", width: 196, height: 196 }}>
                  <FakeQr faded={state !== "waiting"} />
                  <AnimatePresence>
                    {state !== "waiting" && (
                      <motion.div
                        initial={{ opacity: 0, scale: 0.8 }}
                        animate={{ opacity: 1, scale: 1, transition: enter }}
                        style={{ position: "absolute", inset: 0, display: "grid", placeItems: "center" }}
                      >
                        {state === "scanned" ? <Spinner size="large" /> : <CheckmarkCircle48Filled color={tokens.colorPaletteGreenForeground1} />}
                      </motion.div>
                    )}
                  </AnimatePresence>
                </div>
                <Text weight="semibold">{caption[state]}</Text>
              </div>
            ) : (
              <div style={PANE}>
                {state === "done" ? (
                  <>
                    <CheckmarkCircle48Filled color={tokens.colorPaletteGreenForeground1} />
                    <Text weight="semibold">{caption.done}</Text>
                  </>
                ) : (
                  <>
                    <Text>短信登录需要先完成人机验证</Text>
                    <Button appearance="primary" onClick={() => setState("done")}>打开登录窗口</Button>
                  </>
                )}
              </div>
            )}
          </DialogContent>
          <DialogActions>
            <Button ref={closeBtn} appearance="secondary" onClick={() => setOpen(false)}>{state === "done" ? "关闭" : "取消"}</Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

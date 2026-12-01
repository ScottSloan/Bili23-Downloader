/**
 * 登录：默认扫码；短信登录在 P5 中通过 WebView 完成极验（P5-03），这里只做占位。
 * 不提供 Cookie 粘贴入口（避免引导用户手动处理凭据；如需要在 P5 再议）。
 */
import { useEffect, useState } from "react";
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

export function LoginDialog() {
  const open = useUi((s) => s.loginOpen);
  const setOpen = useUi((s) => s.setLoginOpen);
  const setLoggedIn = useUi((s) => s.setLoggedIn);
  const [tab, setTab] = useState("qr");
  const [state, setState] = useState<QrState>("waiting");

  useEffect(() => {
    if (!open) return;
    setState("waiting");
    // 模拟：3 秒后"已扫码"，再 2 秒后"登录成功"
    const a = setTimeout(() => setState("scanned"), 3000);
    const b = setTimeout(() => setState("done"), 5000);
    return () => {
      clearTimeout(a);
      clearTimeout(b);
    };
  }, [open]);

  useEffect(() => {
    if (state === "done") {
      setLoggedIn(true);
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
    <Dialog open={open} onOpenChange={(_, d) => setOpen(d.open)}>
      <DialogSurface style={{ maxWidth: 420 }}>
        <DialogBody>
          <DialogTitle>登录</DialogTitle>
          <DialogContent>
            <TabList selectedValue={tab} onTabSelect={(_, d) => setTab(d.value as string)} style={{ marginBottom: 12 }}>
              <Tab value="qr" icon={<QrCode24Regular />}>扫码登录</Tab>
              <Tab value="sms" icon={<Phone24Regular />}>短信登录</Tab>
            </TabList>
            {tab === "qr" ? (
              <div style={{ display: "grid", justifyItems: "center", gap: 14, padding: "8px 0 4px" }}>
                <div style={{ position: "relative", width: 196, height: 196 }}>
                  <FakeQr faded={state !== "waiting"} />
                  <AnimatePresence>
                    {state !== "waiting" && (
                      <motion.div
                        initial={{ opacity: 0, scale: 0.8 }}
                        animate={{ opacity: 1, scale: 1 }}
                        style={{ position: "absolute", inset: 0, display: "grid", placeItems: "center" }}
                      >
                        {state === "scanned" ? <Spinner size="large" /> : <CheckmarkCircle48Filled color={tokens.colorPaletteGreenForeground1} />}
                      </motion.div>
                    )}
                  </AnimatePresence>
                </div>
                <Text weight="semibold">{caption[state]}</Text>
                <Text size={200} style={{ color: tokens.colorNeutralForeground3, textAlign: "center" }}>
                  demo 中的二维码是占位图案，不能扫描；3 秒后会模拟"已扫码"。
                  <br />
                  登录信息只保存在本机的系统凭据库中。
                </Text>
              </div>
            ) : (
              <div style={{ display: "grid", gap: 10, padding: "24px 8px", textAlign: "center" }}>
                <Text>短信登录需要完成人机验证，将在应用内的网页窗口中进行。</Text>
                <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>（P5 中实现，demo 不演示）</Text>
              </div>
            )}
          </DialogContent>
          <DialogActions>
            <Button appearance="secondary" onClick={() => setOpen(false)}>取消</Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

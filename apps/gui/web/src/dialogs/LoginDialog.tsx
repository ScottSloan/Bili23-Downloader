/**
 * 登录：
 * - 扫码（默认）：`login.qr_start` 给出二维码内容，宿主画成 SVG；状态经 `login.qr_state_changed` 事件推送；
 *   二维码过期后可以刷新；关闭对话框时取消本次扫码。
 * - 短信：`login.captcha_start` 取极验参数 → WebView 中完成极验 → `login.sms_send` → 输入验证码 → `login.sms_verify`。
 * - Cookie（备用，2.x 也有）：前两种都用不了时，粘贴浏览器里的 Cookie（`login.cookie_import`）。内容只交给 core，界面不保存。
 */
import { useCallback, useEffect, useRef, useState } from "react";
import {
  Button,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Field,
  Input,
  Spinner,
  Tab,
  TabList,
  Textarea,
  Text,
  tokens,
} from "@fluentui/react-components";
import { ArrowClockwise20Regular, Cookies24Regular, CheckmarkCircle48Filled, Phone24Regular, QrCode24Regular } from "@fluentui/react-icons";
import { AnimatePresence, motion } from "motion/react";
import { login, system } from "../core/api";
import { onEvent, type QrState } from "../core/events";
import { errorText } from "../core/errors";
import { useApp, useUi } from "../store";
import { useSurfaceMotion } from "../theme/context";
import { enter } from "../theme/motion";
import { runGeetest } from "./geetest";
import { tr } from "../i18n";

/** 两种登录方式的内容一样高，切换时对话框不会跳 */
const PANE: React.CSSProperties = { minHeight: 256, display: "grid", justifyItems: "center", alignContent: "center", gap: 14 };

type QrPhase = { kind: "loading" } | { kind: "shown"; loginId: string; svg: string; state: QrState } | { kind: "error"; message: string };

const QR_CAPTION: Record<QrState, string> = {
  waiting_scan: tr`请使用哔哩哔哩手机客户端扫码登录`,
  waiting_confirm: tr`已扫码，请在手机上确认登录`,
  succeeded: tr`登录成功`,
  expired: tr`二维码已过期`,
  failed: tr`登录失败`,
  cancelled: tr`已取消`,
};

function QrPane({ active, onDone }: { active: boolean; onDone: () => void }) {
  const [phase, setPhase] = useState<QrPhase>({ kind: "loading" });
  const [round, setRound] = useState(0);

  useEffect(() => {
    if (!active) return;
    let cancelled = false;
    let loginId: string | null = null;
    let finished = false;
    setPhase({ kind: "loading" });
    const off = onEvent("login.qr_state_changed", ({ login_id, state }) => {
      if (login_id !== loginId) return;
      if (state === "succeeded" || state === "expired" || state === "failed" || state === "cancelled") finished = true;
      setPhase((p) => (p.kind === "shown" ? { ...p, state } : p));
      if (state === "succeeded") onDone();
    });
    (async () => {
      try {
        const qr = await login.qrStart();
        loginId = qr.login_id;
        const svg = await system.qrSvg(qr.url);
        if (!cancelled) setPhase({ kind: "shown", loginId: qr.login_id, svg, state: "waiting_scan" });
      } catch (e) {
        if (!cancelled) setPhase({ kind: "error", message: errorText(e) });
      }
    })();
    return () => {
      cancelled = true;
      off();
      if (loginId && !finished) void login.qrCancel(loginId).catch(() => undefined);
    };
  }, [active, round, onDone]);

  const refresh = <Button icon={<ArrowClockwise20Regular />} onClick={() => setRound((r) => r + 1)}>{tr`刷新二维码`}</Button>;
  if (phase.kind === "loading") return <div style={PANE}><Spinner label={tr`正在获取二维码…`} /></div>;
  if (phase.kind === "error") {
    return (
      <div style={PANE}>
        <Text>{phase.message}</Text>
        {refresh}
      </div>
    );
  }
  const faded = phase.state !== "waiting_scan";
  return (
    <div style={PANE}>
      <div style={{ position: "relative", width: 196, height: 196 }}>
        <div
          style={{ width: 196, height: 196, background: "#fff", borderRadius: 12, padding: 6, boxSizing: "border-box", opacity: faded ? 0.15 : 1 }}
          // 宿主用 qrcode 生成的 SVG，只含矩形，不含脚本
          dangerouslySetInnerHTML={{ __html: phase.svg.replace(/<svg /, '<svg style="width:100%;height:100%" ') }}
        />
        <AnimatePresence>
          {(phase.state === "waiting_confirm" || phase.state === "succeeded") && (
            <motion.div
              initial={{ opacity: 0, scale: 0.8 }}
              animate={{ opacity: 1, scale: 1, transition: enter }}
              style={{ position: "absolute", inset: 0, display: "grid", placeItems: "center" }}
            >
              {phase.state === "waiting_confirm" ? <Spinner size="large" /> : <CheckmarkCircle48Filled color={tokens.colorPaletteGreenForeground1} />}
            </motion.div>
          )}
        </AnimatePresence>
      </div>
      <Text weight="semibold">{QR_CAPTION[phase.state]}</Text>
      {(phase.state === "expired" || phase.state === "failed") && refresh}
    </div>
  );
}

function SmsPane({ onDone }: { onDone: () => void }) {
  const [cid, setCid] = useState("86");
  const [tel, setTel] = useState("");
  const [code, setCode] = useState("");
  const [sent, setSent] = useState<{ loginId: string; ticket: string } | null>(null);
  const [cooldown, setCooldown] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (cooldown <= 0) return;
    const t = setTimeout(() => setCooldown((c) => c - 1), 1000);
    return () => clearTimeout(t);
  }, [cooldown]);

  const send = async () => {
    setBusy(true);
    setError(null);
    try {
      const { login_id, captcha } = await login.captchaStart();
      const geetest = await runGeetest(captcha);
      const r = await login.smsSend(login_id, Number(cid), tel.trim(), geetest);
      setSent({ loginId: login_id, ticket: r.sms_ticket });
      setCooldown(r.resend_after_secs);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const verify = async () => {
    if (!sent) return;
    setBusy(true);
    setError(null);
    try {
      const status = await login.smsVerify(sent.loginId, Number(cid), tel.trim(), code.trim(), sent.ticket);
      if (status.logged_in) onDone();
      else setError(tr`登录没有成功，请重试`);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div style={{ ...PANE, justifyItems: "stretch", alignContent: "start", paddingTop: 8 }}>
      <div style={{ display: "grid", gridTemplateColumns: "88px 1fr", gap: 8 }}>
        <Field label={tr`区号`}>
          <Input value={cid} onChange={(_, d) => setCid(d.value.replace(/\D/g, ""))} contentBefore="+" />
        </Field>
        <Field label={tr`手机号`}>
          <Input value={tel} onChange={(_, d) => setTel(d.value.replace(/\D/g, ""))} inputMode="numeric" />
        </Field>
      </div>
      <div style={{ display: "grid", gridTemplateColumns: "1fr auto", gap: 8, alignItems: "end" }}>
        <Field label={tr`验证码`}>
          <Input value={code} onChange={(_, d) => setCode(d.value.replace(/\D/g, ""))} inputMode="numeric" disabled={!sent} />
        </Field>
        <Button disabled={busy || !tel || !cid || cooldown > 0} onClick={() => void send()}>
          {cooldown > 0 ? tr`${cooldown} 秒后重发` : sent ? tr`重新发送` : tr`获取验证码`}
        </Button>
      </div>
      {error && <Text style={{ color: tokens.colorPaletteRedForeground1 }}>{error}</Text>}
      <Button appearance="primary" disabled={busy || !sent || !code} onClick={() => void verify()}>
        {tr`登录`}
      </Button>
    </div>
  );
}

function CookiePane({ onDone }: { onDone: () => void }) {
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async () => {
    setBusy(true);
    setError(null);
    try {
      const status = await login.cookieImport(text);
      if (status.logged_in) onDone();
      else setError(tr`登录没有成功：Cookie 可能已经过期`);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div style={{ ...PANE, justifyItems: "stretch", alignContent: "start", paddingTop: 8 }}>
      <Field
        label="Cookie"
        hint={tr`扫码和短信都用不了时，从已登录 B 站的浏览器里复制 Cookie（要包含 SESSDATA）。Cookie 等同于登录凭据，不要发给别人。`}
      >
        <Textarea value={text} rows={5} spellCheck={false} autoComplete="off" placeholder="SESSDATA=…; bili_jct=…" onChange={(_, d) => setText(d.value)} />
      </Field>
      {error && <Text style={{ color: tokens.colorPaletteRedForeground1 }}>{error}</Text>}
      <Button appearance="primary" disabled={busy || !text.trim()} onClick={() => void submit()}>
        {tr`登录`}
      </Button>
    </div>
  );
}

export function LoginDialog() {
  const open = useUi((s) => s.loginOpen);
  const setOpen = useUi((s) => s.setLoginOpen);
  const refreshAuth = useApp((s) => s.refreshAuth);
  const surfaceMotion = useSurfaceMotion();
  const [tab, setTab] = useState("qr");
  const [done, setDone] = useState(false);
  const closeBtn = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (open) {
      setTab("qr");
      setDone(false);
    }
  }, [open]);

  const onDone = useCallback(() => {
    setDone(true);
    void refreshAuth();
  }, [refreshAuth]);

  useEffect(() => {
    if (!done) return;
    // 标签被禁用后焦点会掉出对话框，先移到仍可用的按钮上
    closeBtn.current?.focus();
    const t = setTimeout(() => setOpen(false), 1200);
    return () => clearTimeout(t);
  }, [done, setOpen]);

  return (
    <Dialog open={open} onOpenChange={(_, d) => setOpen(d.open)} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 420 }}>
        <DialogBody>
          <DialogTitle>{tr`登录`}</DialogTitle>
          <DialogContent>
            <TabList selectedValue={tab} disabled={done} onTabSelect={(_, d) => setTab(d.value as string)} style={{ margin: "0 0 12px -12px" }}>
              <Tab value="qr" icon={<QrCode24Regular />}>{tr`扫码登录`}</Tab>
              <Tab value="sms" icon={<Phone24Regular />}>{tr`短信登录`}</Tab>
              <Tab value="cookie" icon={<Cookies24Regular />}>Cookie</Tab>
            </TabList>
            {done ? (
              <div style={PANE}>
                <CheckmarkCircle48Filled color={tokens.colorPaletteGreenForeground1} />
                <Text weight="semibold">{tr`登录成功`}</Text>
              </div>
            ) : tab === "qr" ? (
              <QrPane active={open && tab === "qr"} onDone={onDone} />
            ) : tab === "sms" ? (
              <SmsPane onDone={onDone} />
            ) : (
              <CookiePane onDone={onDone} />
            )}
          </DialogContent>
          <DialogActions>
            <Button ref={closeBtn} appearance="secondary" onClick={() => setOpen(false)}>{done ? tr`关闭` : tr`取消`}</Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

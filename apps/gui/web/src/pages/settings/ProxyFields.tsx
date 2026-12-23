/** 自定义代理的地址、用户名与密码。密码只写进系统凭据库（core），界面上只知道有没有保存过。 */
import { useEffect, useState } from "react";
import { Button, Input } from "@fluentui/react-components";
import { OptionRow } from "../../components/OptionList";
import { useNotify } from "../../components/notify";
import { config } from "../../core/api";
import { useConfig, useConfigOptional } from "../../store/config";
import { tr } from "../../i18n";

interface Draft {
  url: string;
  user: string;
  /** 空串表示不改 */
  password: string;
}

export function ProxyFields({ onSaved }: { onSaved?: () => void }) {
  const url = useConfigOptional<string>("network.proxy.url") ?? "";
  const user = useConfigOptional<string>("network.proxy.username") ?? "";
  const set = useConfig((s) => s.set);
  const setPassword = useConfig((s) => s.setProxyPassword);
  const notify = useNotify();
  const [draft, setDraft] = useState<Draft | null>(null);
  const [saved, setSaved] = useState(false);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    config.proxyPasswordSaved().then(setSaved).catch((e: unknown) => console.warn("读取代理密码状态失败", e));
  }, []);

  const now = draft ?? { url, user, password: "" };
  const edit = (patch: Partial<Draft>) => setDraft({ ...now, ...patch });
  const run = async (f: () => Promise<void>) => {
    setBusy(true);
    try {
      await f();
    } catch (e) {
      notify.error(e, tr`代理设置没有保存`);
    } finally {
      setBusy(false);
    }
  };
  const save = () =>
    run(async () => {
      // 逐项写入：同时写会互相覆盖
      const next = now.url.trim();
      if (next !== url) await set("network.proxy.url", next || null);
      // 填好地址才能切换到自定义代理（core 会校验）
      if (next) await set("network.proxy.mode", "manual");
      if (now.user.trim() !== user) await set("network.proxy.username", now.user.trim() || null);
      if (now.password) {
        await setPassword(now.password);
        setSaved(true);
      }
      setDraft(null);
      if (next) onSaved?.();
    });
  const clear = () =>
    run(async () => {
      await setPassword(null);
      setSaved(false);
    });

  return (
    <>
      <OptionRow
        label={tr`代理服务器`}
        desc={tr`HTTP 代理，例如 http://127.0.0.1:7890`}
        anchor={tr`代理服务器`}
        control={<Input placeholder={tr`http://主机:端口`} value={now.url} onChange={(_, d) => edit({ url: d.value })} style={{ width: 220 }} />}
      />
      <OptionRow
        label={tr`代理用户名`}
        desc={tr`代理需要验证时填写`}
        control={<Input placeholder={tr`可选`} autoComplete="off" value={now.user} onChange={(_, d) => edit({ user: d.value })} style={{ width: 220 }} />}
      />
      <OptionRow
        label={tr`代理密码`}
        desc={tr`保存在系统凭据库中，不写进配置文件`}
        anchor={tr`代理密码`}
        control={
          <div style={{ display: "flex", gap: 6 }}>
            <Input
              type="password"
              placeholder={saved ? tr`已保存` : tr`可选`}
              autoComplete="new-password"
              value={now.password}
              onChange={(_, d) => edit({ password: d.value })}
              style={{ width: 120 }}
            />
            {saved && (
              <Button disabled={busy} onClick={() => void clear()}>
                {tr`清除密码`}
              </Button>
            )}
            <Button appearance="primary" disabled={!draft || busy} onClick={() => void save()}>
              {tr`保存`}
            </Button>
          </div>
        }
      />
    </>
  );
}

/** 导出与导入设置（`config.export / import`）：文件不含凭据；导入由 core 迁移、校验，并先备份现有的配置。 */
import { useRef } from "react";
import { Button } from "@fluentui/react-components";
import { ask, save } from "@tauri-apps/plugin-dialog";
import { OptionRow } from "../../components/OptionList";
import { useNotify } from "../../components/notify";
import { config, system } from "../../core/api";
import { useConfig } from "../../store/config";
import { tr } from "../../i18n";

/** 配置文件只有几 KB；选错了大文件时不读 */
const MAX_BYTES = 1024 * 1024;

export function ConfigTransfer() {
  const importConfig = useConfig((s) => s.import);
  const resetConfig = useConfig((s) => s.reset);
  const notify = useNotify();
  const input = useRef<HTMLInputElement>(null);

  const onExport = async () => {
    try {
      const path = await save({ title: tr`导出设置`, defaultPath: "bili23-config.toml", filters: [{ name: "TOML", extensions: ["toml"] }] });
      if (!path) return;
      await config.export(path);
      notify.info(tr`设置已导出`, path, "success");
    } catch (e) {
      notify.error(e, tr`设置没有导出`);
    }
  };

  const onImport = async (file: File) => {
    try {
      if (file.size > MAX_BYTES) {
        notify.info(tr`设置没有导入`, tr`这个文件太大，不像是导出的设置`, "error");
        return;
      }
      const text = await file.text();
      const ok = await ask(tr`现有的设置会被替换（会先备份）。登录信息、代理密码和自定义命名规则不受影响。`, {
        title: tr`导入设置`,
        kind: "warning",
        okLabel: tr`导入`,
        cancelLabel: tr`取消`,
      });
      if (!ok) return;
      const r = await importConfig(text);
      const notes = [
        r.unknown_keys.length ? tr`${r.unknown_keys.length} 个不认识的设置项没有导入` : "",
        r.dropped_bindings.length ? tr`${r.dropped_bindings.length} 处命名规则在本机不存在，已改回内置规则` : "",
        r.restart_required ? tr`部分设置重新打开程序后生效` : "",
      ].filter(Boolean);
      notify.info(tr`设置已导入`, notes.join(tr`；`) || undefined, "success");
    } catch (e) {
      notify.error(e, tr`设置没有导入`);
    }
  };

  const onReset = async () => {
    try {
      const ok = await ask(tr`下载、附加内容、网络等设置都会改回默认值。登录信息、代理密码、自定义命名规则和外观不受影响。`, {
        title: tr`恢复默认设置`,
        kind: "warning",
        okLabel: tr`恢复默认`,
        cancelLabel: tr`取消`,
      });
      if (!ok) return;
      await resetConfig();
      notify.info(tr`已恢复默认设置`, undefined, "success");
    } catch (e) {
      notify.error(e, tr`设置没有恢复`);
    }
  };
  const onOpenDir = () => void system.openFolder("config").catch((e: unknown) => notify.error(e, tr`打不开配置文件夹`));

  return (
    <OptionRow
      label={tr`配置文件`}
      desc={tr`导出的文件不含登录信息和密码`}
      anchor={tr`配置文件`}
      control={
        <>
          <Button onClick={() => void onExport()}>{tr`导出`}</Button>
          <Button onClick={() => input.current?.click()}>{tr`导入`}</Button>
          <Button onClick={() => void onReset()}>{tr`恢复默认`}</Button>
          <Button onClick={onOpenDir}>{tr`打开文件夹`}</Button>
          <input
            ref={input}
            type="file"
            accept=".toml"
            hidden
            onChange={(e) => {
              const f = e.target.files?.[0];
              e.target.value = "";
              if (f) void onImport(f);
            }}
          />
        </>
      }
    />
  );
}

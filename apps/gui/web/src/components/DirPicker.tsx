/** 选择文件夹：只读的路径框 + “选择…”按钮（系统的文件夹对话框，Tauri dialog 插件）。 */
import { Button, Input } from "@fluentui/react-components";
import { Dismiss16Regular, FolderOpen20Regular } from "@fluentui/react-icons";
import { open } from "@tauri-apps/plugin-dialog";
import { CONTROL_WIDTH_WIDE } from "./OptionList";
import { tr } from "../i18n";

/** 弹出系统的选择文件夹对话框；取消时为 null。 */
export async function pickDirectory(title: string, defaultPath?: string | null): Promise<string | null> {
  const r = await open({ directory: true, multiple: false, title, defaultPath: defaultPath ?? undefined });
  return typeof r === "string" ? r : null;
}

export function DirPicker({
  value,
  placeholder,
  onChange,
  clearable,
  title = tr`选择文件夹`,
  width = CONTROL_WIDTH_WIDE,
}: {
  value: string | null;
  placeholder?: string;
  onChange: (path: string | null) => void;
  clearable?: boolean;
  title?: string;
  width?: number;
}) {
  const choose = async () => {
    const p = await pickDirectory(title, value);
    if (p) onChange(p);
  };
  return (
    <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
      <Input
        readOnly
        value={value ?? ""}
        placeholder={placeholder}
        title={value ?? placeholder}
        style={{ width }}
        contentAfter={
          clearable && value ? (
            <Button appearance="transparent" size="small" icon={<Dismiss16Regular />} aria-label={tr`恢复默认`} onClick={() => onChange(null)} />
          ) : undefined
        }
        onClick={() => void choose()}
      />
      <Button icon={<FolderOpen20Regular />} onClick={() => void choose()}>
        {tr`选择…`}
      </Button>
    </div>
  );
}

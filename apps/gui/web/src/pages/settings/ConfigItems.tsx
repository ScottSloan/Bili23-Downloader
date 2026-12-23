/** 设置里直接绑定一个配置键的输入项：离开输入框或按回车时保存，取值由 core 校验。 */
import { useState } from "react";
import { Input, SpinButton } from "@fluentui/react-components";
import { CONTROL_WIDTH_WIDE, OptionRow } from "../../components/OptionList";
import { useNotify } from "../../components/notify";
import { useConfig, useConfigValue } from "../../store/config";
import { tr } from "../../i18n";

export type SaveConfig = (key: string, value: unknown) => void;

interface ItemProps {
  configKey: string;
  label: string;
  desc?: string;
  onSave: SaveConfig;
}

/** 文字：清空时写入空串；`resetWhenEmpty` 时恢复默认值 */
export function TextItem({ configKey, label, desc, onSave, placeholder, resetWhenEmpty }: ItemProps & { placeholder?: string; resetWhenEmpty?: boolean }) {
  const saved = useConfigValue(configKey, "");
  const reset = useConfig((s) => s.reset);
  const notify = useNotify();
  const [draft, setDraft] = useState<string | null>(null);
  const commit = () => {
    const next = draft?.trim();
    if (next === "" && resetWhenEmpty) reset(configKey).catch((e) => notify.error(e, tr`设置没有保存`));
    else if (next !== undefined && next !== saved) onSave(configKey, next);
    setDraft(null);
  };
  return <TextRow label={label} desc={desc} placeholder={placeholder} value={draft ?? saved} onChange={setDraft} onCommit={commit} />;
}

/** 多个值，用逗号或空白分隔 */
export function ListItem({ configKey, label, desc, onSave, placeholder, empty = [] }: ItemProps & { placeholder?: string; empty?: string[] | null }) {
  const saved = useConfigValue<string[]>(configKey, []);
  const [draft, setDraft] = useState<string | null>(null);
  const commit = () => {
    if (draft !== null) {
      const next = [...new Set(draft.split(/[,，、\s]+/).filter(Boolean))];
      if (next.join() !== saved.join()) onSave(configKey, next.length ? next : empty);
    }
    setDraft(null);
  };
  return <TextRow label={label} desc={desc} placeholder={placeholder} value={draft ?? saved.join(", ")} onChange={setDraft} onCommit={commit} />;
}

function TextRow({ label, desc, placeholder, value, onChange, onCommit }: { label: string; desc?: string; placeholder?: string; value: string; onChange: (v: string) => void; onCommit: () => void }) {
  return (
    <OptionRow
      label={label}
      anchor={label}
      desc={desc}
      control={
        <Input
          placeholder={placeholder}
          title={value || undefined}
          value={value}
          onChange={(_, d) => onChange(d.value)}
          onBlur={onCommit}
          onKeyDown={(e) => e.key === "Enter" && onCommit()}
          style={{ width: CONTROL_WIDTH_WIDE }}
        />
      }
    />
  );
}

/** 数字输入框：键入的内容在离开时取整到范围内；清空或不是数字时恢复原值 */
export function NumberBox({ value, min, max, step = 1, onChange, disabled, label }: { value: number; min: number; max: number; step?: number; onChange: (v: number) => void; disabled?: boolean; label?: string }) {
  const [rev, setRev] = useState(0);
  return (
    <SpinButton
      key={rev}
      aria-label={label}
      disabled={disabled}
      value={value}
      min={min}
      max={max}
      step={step}
      style={{ width: 100 }}
      onChange={(_, d) => {
        const v = d.value ?? (d.displayValue?.trim() ? Number(d.displayValue) : NaN);
        const next = Number.isFinite(v) ? Math.min(max, Math.max(min, step < 1 ? v : Math.round(v))) : value;
        // 值没有变时控件里仍是键入的内容，换一个 key 让它回到原值
        if (next === value) setRev((r) => r + 1);
        else onChange(next);
      }}
    />
  );
}

export function NumberItem({ configKey, fallback, label, desc, onSave, min, max }: ItemProps & { fallback: number; min: number; max: number }) {
  const value = useConfigValue(configKey, fallback);
  return <OptionRow label={label} anchor={label} desc={desc} control={<NumberBox value={value} min={min} max={max} onChange={(v) => onSave(configKey, v)} />} />;
}

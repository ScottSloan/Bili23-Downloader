/** 设置里的字幕语言：语言代码，用逗号分隔；离开输入框或按回车时保存。 */
import { useState } from "react";
import { Input } from "@fluentui/react-components";
import { CONTROL_WIDTH, OptionRow } from "../../components/OptionList";
import { useConfigValue } from "../../store/config";

export function SubtitleLanguagesItem({ onSave }: { onSave: (v: string[]) => void }) {
  const saved = useConfigValue<string[]>("extras.subtitle_languages", []);
  const [draft, setDraft] = useState<string | null>(null);
  const commit = () => {
    if (draft === null) return;
    const next = [...new Set(draft.split(/[,，、\s]+/).filter(Boolean))];
    if (next.join() !== saved.join()) onSave(next);
    setDraft(null);
  };
  return (
    <OptionRow
      label="语言"
      anchor="字幕语言"
      desc="语言代码，用逗号分隔，例如 zh-CN, ai-zh；留空保存全部语言"
      control={
        <Input
          placeholder="全部"
          value={draft ?? saved.join(", ")}
          onChange={(_, d) => setDraft(d.value)}
          onBlur={commit}
          onKeyDown={(e) => e.key === "Enter" && commit()}
          style={{ width: CONTROL_WIDTH }}
        />
      }
    />
  );
}

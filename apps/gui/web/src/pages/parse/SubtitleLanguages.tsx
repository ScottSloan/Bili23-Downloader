/** 下载选项里的字幕语言：列出预览条目有的字幕，可以多选；不选即全部。 */
import { useEffect, useState } from "react";
import { Dropdown, Option } from "@fluentui/react-components";
import { CONTROL_WIDTH, OptionRow, fitListbox } from "../../components/OptionList";
import { media } from "../../core/api";
import { errorText } from "../../core/errors";
import type { SubtitleOption } from "../../core/types.gen";
import { tr } from "../../i18n";

const ALL = "";

export function SubtitleLanguages({ sessionId, nodeId, value, onChange }: { sessionId: string; nodeId: string | null; value: string[]; onChange: (v: string[]) => void }) {
  const [state, setState] = useState<{ node: string; tracks?: SubtitleOption[]; error?: string } | null>(null);
  useEffect(() => {
    if (!nodeId) return;
    let alive = true;
    media
      .subtitleOptions(sessionId, nodeId)
      .then((tracks) => alive && setState({ node: nodeId, tracks }))
      .catch((e: unknown) => alive && setState({ node: nodeId, error: errorText(e) }));
    return () => {
      alive = false;
    };
  }, [sessionId, nodeId]);

  const now = state?.node === nodeId ? state : null;
  const tracks = now?.tracks ?? [];
  const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
  // 设置里选过、但这一项没有的语言也列出来，否则没法取消
  const extra = value.filter((v) => !tracks.some((t) => same(t.language, v))).map((language) => ({ language, name: tr`${language}（这一项没有）` }));
  const options = [...tracks, ...extra];
  const selected = options.filter((o) => value.some((v) => same(v, o.language)));
  const desc = now?.error ?? (!now ? tr`正在读取这一项的字幕…` : tracks.length ? tr`可以多选；其他条目没有所选语言时不保存字幕` : tr`这一项没有字幕，或者要登录后才能看到`);

  return (
    <OptionRow
      label={tr`语言`}
      desc={desc}
      control={
        <Dropdown
          {...fitListbox}
          multiselect
          value={selected.length ? selected.map((o) => o.name).join(tr`、`) : tr`全部`}
          selectedOptions={selected.length ? selected.map((o) => o.language) : [ALL]}
          onOptionSelect={(_, x) => onChange(x.optionValue === ALL ? [] : x.selectedOptions.filter((v) => v !== ALL))}
          style={{ minWidth: 0, width: CONTROL_WIDTH }}
        >
          <Option value={ALL}>{tr`全部`}</Option>
          {options.map((o) => (
            <Option key={o.language} value={o.language} text={o.name}>
              {o.name}
            </Option>
          ))}
        </Dropdown>
      }
    />
  );
}

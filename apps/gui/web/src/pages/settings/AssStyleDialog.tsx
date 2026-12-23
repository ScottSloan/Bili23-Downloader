/** 弹幕与字幕的 ASS 样式（`extras.danmaku_style`、`extras.subtitle_style`）：改好后整体保存，取值由 core 校验。 */
import { useState } from "react";
import { Button, Checkbox, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, DialogTrigger, Dropdown, Input, Option } from "@fluentui/react-components";
import { CONTROL_WIDTH, OptionGroup, OptionRow, fitListbox } from "../../components/OptionList";
import { useNotify } from "../../components/notify";
import { useConfig, useConfigOptional } from "../../store/config";
import { NumberBox } from "./ConfigItems";
import { tr } from "../../i18n";

type Kind = "danmaku" | "subtitle";
type Style = Record<string, string | number | boolean>;
/** 数字项：键、标题、最小值、最大值、步长 */
type NumberField = readonly [key: string, label: string, min: number, max: number, step?: number];

const FONT_FLAGS = [
  ["bold", tr`粗体`],
  ["italic", tr`斜体`],
  ["underline", tr`下划线`],
  ["strike", tr`删除线`],
] as const;
const OUTLINE: NumberField[] = [
  ["border", tr`描边（像素）`, 0, 100, 0.5],
  ["shadow", tr`阴影（像素）`, 0, 100, 0.5],
];
const SCREEN: NumberField[] = [
  ["width", tr`画面宽度（像素）`, 1, 10000],
  ["height", tr`画面高度（像素）`, 1, 10000],
];
const DANMAKU: NumberField[] = [
  ["display_area", tr`显示区域（占画面高度的 %）`, 10, 100],
  ["opacity", tr`不透明度（%）`, 10, 100],
  ["scroll_duration", tr`滚动弹幕停留时间（秒）`, 3, 15],
  ["static_duration", tr`固定弹幕停留时间（秒）`, 3, 15],
  ["min_gap", tr`同一行弹幕的最小间距（像素）`, 0, 300],
];
const COLORS = [
  ["primary", tr`文字颜色`],
  ["border_color", tr`描边颜色`],
  ["shadow_color", tr`阴影颜色`],
  ["secondary", tr`次要颜色`],
] as const;
const MARGINS: NumberField[] = [
  ["margin_left", tr`左边距（像素）`, 0, 1000],
  ["margin_right", tr`右边距（像素）`, 0, 1000],
  ["margin_vertical", tr`垂直边距（像素）`, 0, 1000],
];
/** ASS 的对齐方式：数字小键盘上的位置 */
const ALIGNMENT = [tr`左下`, tr`底部居中`, tr`右下`, tr`左侧居中`, tr`正中`, tr`右侧居中`, tr`左上`, tr`顶部居中`, tr`右上`];

/** ASS 颜色 `&HAABBGGRR`（AA 为透明度）与网页颜色 `#rrggbb` 互换；透明度原样保留 */
const toHex = (ass: string) => `#${ass.slice(8, 10)}${ass.slice(6, 8)}${ass.slice(4, 6)}`.toLowerCase();
const fromHex = (hex: string, ass: string) => `&H${ass.slice(2, 4)}${hex.slice(5, 7)}${hex.slice(3, 5)}${hex.slice(1, 3)}`.toUpperCase();
const opacityOf = (ass: string) => Math.round((1 - parseInt(ass.slice(2, 4), 16) / 255) * 100);
const withOpacity = (ass: string, percent: number) =>
  `&H${Math.round((1 - percent / 100) * 255)
    .toString(16)
    .padStart(2, "0")
    .toUpperCase()}${ass.slice(4)}`;

export function AssStyleButton({ kind }: { kind: Kind }) {
  const key = `extras.${kind}_style`;
  const saved = useConfigOptional<Style>(key);
  const set = useConfig((s) => s.set);
  const reset = useConfig((s) => s.reset);
  const notify = useNotify();
  const [draft, setDraft] = useState<Style | null>(null);
  const [busy, setBusy] = useState(false);
  const patch = (k: string, v: Style[string]) => setDraft((d) => d && { ...d, [k]: v });
  const run = async (f: () => Promise<void>) => {
    setBusy(true);
    try {
      await f();
      setDraft(null);
    } catch (e) {
      notify.error(e, tr`样式没有保存`);
    } finally {
      setBusy(false);
    }
  };

  const numbers = (d: Style, fields: NumberField[]) =>
    fields.map(([k, label, min, max, step]) => <OptionRow key={k} label={label} control={<NumberBox value={Number(d[k])} min={min} max={max} step={step} onChange={(v) => patch(k, v)} />} />);

  return (
    <Dialog open={draft !== null} onOpenChange={(_, x) => setDraft(x.open ? saved : null)}>
      <DialogTrigger disableButtonEnhancement>
        <Button disabled={!saved}>{tr`设置样式`}</Button>
      </DialogTrigger>
      <DialogSurface style={{ maxWidth: 560 }}>
        <DialogBody>
          <DialogTitle>{kind === "danmaku" ? tr`弹幕样式` : tr`字幕样式`}</DialogTitle>
          <DialogContent>
            {draft && (
              <div style={{ display: "grid", gap: 16 }}>
                <OptionGroup title={tr`字体`}>
                  <OptionRow label={tr`字体`} desc={tr`播放的设备上要装有这种字体`} control={<Input value={String(draft.font)} onChange={(_, x) => patch("font", x.value)} style={{ width: CONTROL_WIDTH }} />} />
                  <OptionRow label={tr`字号`} control={<NumberBox value={Number(draft.font_size)} min={1} max={1000} onChange={(v) => patch("font_size", v)} />} />
                  <OptionRow
                    label={tr`字形`}
                    stacked
                    control={FONT_FLAGS.map(([k, label]) => (
                      <Checkbox key={k} label={label} checked={draft[k] === true} onChange={(_, x) => patch(k, x.checked === true)} />
                    ))}
                  />
                  {numbers(draft, OUTLINE)}
                </OptionGroup>
                {kind === "danmaku" ? (
                  <OptionGroup title={tr`显示`}>{numbers(draft, DANMAKU)}</OptionGroup>
                ) : (
                  <>
                    <OptionGroup title={tr`颜色与不透明度（%）`}>
                      {COLORS.map(([k, label]) => {
                        const c = String(draft[k]);
                        return (
                          <OptionRow
                            key={k}
                            label={label}
                            control={
                              <>
                                <input type="color" aria-label={label} value={toHex(c)} onChange={(e) => patch(k, fromHex(e.target.value, c))} />
                                <NumberBox label={tr`${label}的不透明度`} value={opacityOf(c)} min={0} max={100} onChange={(v) => patch(k, withOpacity(c, v))} />
                              </>
                            }
                          />
                        );
                      })}
                    </OptionGroup>
                    <OptionGroup title={tr`位置`}>
                      <OptionRow
                        label={tr`对齐方式`}
                        control={
                          <Dropdown
                            {...fitListbox}
                            value={ALIGNMENT[Number(draft.alignment) - 1]}
                            selectedOptions={[String(draft.alignment)]}
                            onOptionSelect={(_, x) => x.optionValue && patch("alignment", Number(x.optionValue))}
                            style={{ minWidth: 0, width: CONTROL_WIDTH }}
                          >
                            {ALIGNMENT.map((t, i) => (
                              <Option key={t} value={String(i + 1)}>
                                {t}
                              </Option>
                            ))}
                          </Dropdown>
                        }
                      />
                      {numbers(draft, MARGINS)}
                    </OptionGroup>
                  </>
                )}
                <OptionGroup title={tr`画面`}>{numbers(draft, SCREEN)}</OptionGroup>
              </div>
            )}
          </DialogContent>
          <DialogActions>
            <Button disabled={busy} onClick={() => void run(() => reset(key))}>
              {tr`恢复默认`}
            </Button>
            <Button disabled={busy} onClick={() => setDraft(null)}>
              {tr`取消`}
            </Button>
            <Button appearance="primary" disabled={busy || !draft} onClick={() => draft && void run(() => set(key, draft))}>
              {tr`保存`}
            </Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

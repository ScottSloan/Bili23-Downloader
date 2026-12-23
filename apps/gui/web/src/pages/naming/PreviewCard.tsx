/** 命名规则的预览：用变量目录里的示例值渲染（`naming.preview`），并列出校验结果。 */
import { Dropdown, Option, Text, makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { ErrorCircle16Filled, Info16Regular, Warning16Filled } from "@fluentui/react-icons";
import type { NamingContext, NamingPreview } from "../../core/types.gen";
import { fitListbox } from "../../components/OptionList";
import { CONTEXTS, contextLabel, highlight, localizePlaceholders, sampleHints, templateHints, type HintText } from "./rules";
import { tr } from "../../i18n";

const useStyles = makeStyles({
  card: { display: "grid", gap: "10px", padding: "14px", borderRadius: "var(--b23-r-l)", background: "var(--b23-card)", border: "1px solid var(--b23-stroke)" },
  head: { display: "flex", alignItems: "center", justifyContent: "space-between", gap: "8px" },
  // 一条路径和它的提示
  sample: { display: "grid", gap: "2px" },
  path: { fontFamily: tokens.fontFamilyMonospace, fontSize: "13px", lineHeight: "22px", wordBreak: "break-all" },
  pVar: { color: "var(--b23-brand-fg)", fontWeight: tokens.fontWeightSemibold },
  sep: { color: tokens.colorNeutralForeground4, padding: "0 3px" },
  hint: {
    display: "flex",
    alignItems: "flex-start",
    gap: "6px",
    paddingLeft: "2px",
    fontSize: tokens.fontSizeBase200,
    lineHeight: tokens.lineHeightBase200,
    color: tokens.colorNeutralForeground3,
  },
  warn: { color: tokens.colorStatusWarningForeground1 },
  error: { color: tokens.colorStatusDangerForeground1 },
});

export function Hint({ level, text }: HintText) {
  const s = useStyles();
  const Icon = level === "error" ? ErrorCircle16Filled : level === "warn" ? Warning16Filled : Info16Regular;
  return (
    <div className={mergeClasses(s.hint, level === "warn" && s.warn, level === "error" && s.error)}>
      <Icon style={{ flexShrink: 0 }} />
      {text}
    </div>
  );
}

export function PreviewCard({ preview, layers, context, onContext }: { preview: NamingPreview | null; layers: number; context: NamingContext; onContext: (c: NamingContext) => void }) {
  const s = useStyles();
  const hints = preview ? templateHints(preview.diagnostics, layers, context) : [];
  // 没有诊断却不能保存，只有一种情况：文件名一行是空的
  if (preview && !preview.valid && !hints.some((h) => h.level === "error")) hints.push({ level: "error", text: tr`文件名不能为空` });
  return (
    <div className={s.card}>
      <div className={s.head}>
        <Text weight="semibold">{tr`预览`}</Text>
        <Dropdown
          {...fitListbox}
          size="small"
          aria-label={tr`按哪种内容预览`}
          value={contextLabel(context)}
          selectedOptions={[context]}
          onOptionSelect={(_, d) => d.optionValue && onContext(d.optionValue as NamingContext)}
          style={{ minWidth: 0, width: 130 }}
        >
          {CONTEXTS.map(([c, label]) => (
            <Option key={c} value={c}>
              {label}
            </Option>
          ))}
        </Dropdown>
      </div>
      {preview?.samples.map((sample) => (
        <div key={String(sample.minimal)} className={s.sample}>
          <div className={s.path}>
            {highlight(sample).map((pieces, i) => (
              <span key={i}>
                {i > 0 && <span className={s.sep}>/</span>}
                {pieces.map((p, j) => (
                  <span key={j} className={p.isVar ? s.pVar : undefined}>
                    {localizePlaceholders(p.text)}
                  </span>
                ))}
              </span>
            ))}
          </div>
          {sampleHints(sample, layers).map((h) => (
            <Hint key={h.text} {...h} />
          ))}
        </div>
      ))}
      {hints.map((h) => (
        <Hint key={h.text} {...h} />
      ))}
    </div>
  );
}

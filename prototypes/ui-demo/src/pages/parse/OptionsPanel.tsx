/**
 * 下载选项面板：宽窗口时与解析结果左右并排（借鉴竞品 B），窄窗口时收起为抽屉。
 * 选项只作用于这一次建任务；"记住为默认"写回设置。画质只列出当前账号实际可播放的档位（ADR-000 R4）。
 */
import { useState } from "react";
import {
  Button,
  Checkbox,
  Dropdown,
  Field,
  Input,
  Option,
  Switch,
  Text,
  makeStyles,
  tokens,
} from "@fluentui/react-components";
import { Folder20Regular, Info16Regular } from "@fluentui/react-icons";
import { useNaming } from "../../store";
import { SAMPLES } from "../../mock/naming";
import { fakePath } from "../naming/fakeRender";

const useStyles = makeStyles({
  root: { display: "grid", gap: "16px", padding: "16px", alignContent: "start" },
  sectionTitle: { fontSize: tokens.fontSizeBase200, fontWeight: tokens.fontWeightSemibold, color: tokens.colorNeutralForeground3, letterSpacing: ".02em" },
  box: { display: "grid", gap: "10px", padding: "12px", borderRadius: "var(--b23-r-l)", background: "var(--b23-card)", border: "1px solid var(--b23-stroke)" },
  hint: { display: "flex", gap: "6px", alignItems: "flex-start", color: tokens.colorNeutralForeground3, fontSize: tokens.fontSizeBase200 },
  path: {
    fontFamily: tokens.fontFamilyMonospace,
    fontSize: "12px",
    padding: "8px 10px",
    borderRadius: "var(--b23-r-m)",
    background: tokens.colorNeutralBackground3,
    wordBreak: "break-all",
    lineHeight: "18px",
  },
});

export interface DownloadOptions {
  quality: string;
  codec: string;
  ruleId: string;
}

export function OptionsPanel({ kind }: { kind: string }) {
  const s = useStyles();
  const rules = useNaming((x) => x.rules);
  const [quality, setQuality] = useState("最高可用（1080P 高码率）");
  const [codec, setCodec] = useState("自动（优先 AVC，兼容性最好）");
  const [ruleId, setRuleId] = useState((rules.find((r) => r.appliesTo === kind) ?? rules[rules.length - 1]).id);
  const rule = rules.find((r) => r.id === ruleId) ?? rules[0];

  return (
    <div className={s.root}>
      <div className={s.sectionTitle}>画质与编码</div>
      <div className={s.box}>
        <Field label="画质">
          <Dropdown value={quality} selectedOptions={[quality]} onOptionSelect={(_, d) => setQuality(d.optionValue ?? quality)}>
            {["最高可用（1080P 高码率）", "1080P 高码率", "1080P", "720P", "480P"].map((q) => (
              <Option key={q} value={q}>{q}</Option>
            ))}
          </Dropdown>
        </Field>
        <Field label="编码">
          <Dropdown value={codec} selectedOptions={[codec]} onOptionSelect={(_, d) => setCodec(d.optionValue ?? codec)}>
            {["自动（优先 AVC，兼容性最好）", "HEVC（体积更小）", "AV1（体积最小，老设备可能无法播放）"].map((q) => (
              <Option key={q} value={q}>{q}</Option>
            ))}
          </Dropdown>
        </Field>
        <div className={s.hint}>
          <Info16Regular style={{ flexShrink: 0, marginTop: 2 }} />
          只列出当前账号能播放的清晰度；某一集没有所选档位时，自动使用最接近的较低档位。
        </div>
      </div>

      <div className={s.sectionTitle}>附加内容</div>
      <div className={s.box}>
        <Switch defaultChecked label="弹幕（ASS 字幕文件）" />
        <Switch defaultChecked label="字幕" />
        <Switch label="封面图片" />
        <Switch defaultChecked label="媒体服务器元数据（NFO，Jellyfin / Kodi 可识别）" />
      </div>

      <div className={s.sectionTitle}>保存</div>
      <div className={s.box}>
        <Field label="命名规则">
          <Dropdown value={rule.name} selectedOptions={[rule.id]} onOptionSelect={(_, d) => setRuleId(d.optionValue ?? rule.id)}>
            {rules.map((r) => (
              <Option key={r.id} value={r.id} text={r.name}>
                {r.name}
                <span style={{ marginLeft: 6, fontSize: 12, opacity: 0.6 }}>{r.appliesTo}</span>
              </Option>
            ))}
          </Dropdown>
        </Field>
        <div>
          <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
            预览（第一个选中的条目）
          </Text>
          <div className={s.path}>D:\Videos\Bili23\{fakePath(rule, SAMPLES[0]).replace(/\//g, "\\")}</div>
        </div>
        <Field label="保存到">
          <Input defaultValue="D:\Videos\Bili23" contentAfter={<Button appearance="transparent" size="small" icon={<Folder20Regular />} aria-label="选择文件夹" />} />
        </Field>
        <Checkbox label="记住为默认选项" />
      </div>
    </div>
  );
}

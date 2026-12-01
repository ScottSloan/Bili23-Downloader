/**
 * 命名规则的"假渲染"：只为 demo 预览服务。
 * P5 中一律调用 core 的 `naming.preview`（清洗、平台限制、诊断都在 core，草案 02 §5、§8.2）。
 */
import { VARIABLES, type Formatter, type NamingRule, type Segment } from "../../mock/naming";

export interface Piece {
  text: string;
  kind: "var" | "text" | "dropped" | "sanitized";
  note?: string;
}

const ILLEGAL = /[\\/:*?"<>|]/g;

function applyFormatters(v: string, fs: Formatter[]): string {
  let out = v;
  for (const f of fs) {
    if (f.kind === "pad" && /^\d+$/.test(out)) out = out.padStart(+f.arg, "0");
    if (f.kind === "truncate" && out.length > +f.arg) out = out.slice(0, +f.arg) + "…";
    if (f.kind === "default" && !out) out = f.arg;
  }
  return out;
}

function renderSegs(segs: Segment[], sample: Record<string, string>): { pieces: Piece[]; empty: boolean } {
  const pieces: Piece[] = [];
  let anyVarEmpty = false;
  let anyVar = false;
  for (const seg of segs) {
    if (seg.type === "text") pieces.push({ text: seg.value, kind: "text" });
    else if (seg.type === "var") {
      anyVar = true;
      const raw = applyFormatters(sample[seg.name] ?? "", seg.formatters);
      if (!raw) {
        anyVarEmpty = true;
        pieces.push({ text: "", kind: "dropped", note: `"${VARIABLES.find((x) => x.name === seg.name)?.label ?? seg.name}"为空` });
        continue;
      }
      // 把非法字符标出来（真正的清洗规则以 core 为准）
      let last = 0;
      raw.replace(ILLEGAL, (m, idx: number) => {
        if (idx > last) pieces.push({ text: raw.slice(last, idx), kind: "var" });
        pieces.push({ text: "_", kind: "sanitized", note: `"${m}" 不能用在文件名中，已替换` });
        last = idx + 1;
        return m;
      });
      if (last < raw.length) pieces.push({ text: raw.slice(last), kind: "var" });
    } else {
      const inner = renderSegs(seg.children, sample);
      if (inner.empty) pieces.push({ text: "", kind: "dropped", note: "可选段内的变量为空，整段省略" });
      else pieces.push(...inner.pieces);
    }
  }
  return { pieces, empty: anyVar && anyVarEmpty };
}

export interface RenderedRow {
  pieces: Piece[];
  omitted: boolean;
}

export function fakeRender(rule: NamingRule, sample: Record<string, string>): RenderedRow[] {
  return rule.rows.map((row, i) => {
    const r = renderSegs(row.segments, sample);
    const isFile = i === rule.rows.length - 1;
    const text = r.pieces.map((p) => p.text).join("");
    if (row.optional && (r.empty || !text.trim())) return { pieces: [], omitted: true };
    return { pieces: isFile ? [...r.pieces, { text: ".mp4", kind: "text" }] : r.pieces, omitted: false };
  });
}

export function fakePath(rule: NamingRule, sample: Record<string, string>): string {
  return fakeRender(rule, sample)
    .filter((r) => !r.omitted)
    .map((r) => r.pieces.map((p) => p.text).join(""))
    .join("/");
}

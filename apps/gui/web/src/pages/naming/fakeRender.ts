/**
 * 命名规则的"假渲染"：只为 demo 预览服务。
 * P5 中一律调用 core 的 `naming.preview`（清洗、平台限制、诊断都在 core，草案 02 §5、§8.2）。
 */
import { VARIABLES, type Formatter, type NamingRule, type Segment } from "../../mock/naming";

export interface Piece {
  text: string;
  kind: "var" | "text" | "dropped" | "sanitized";
  /** 悬停时的说明 */
  note?: string;
  /** 被替换掉的原字符（kind 为 sanitized 时） */
  from?: string;
  /** 为空的变量名（kind 为 dropped 且不是整个可选段时） */
  emptyVar?: string;
}

const ILLEGAL = /[\\/:*?"<>|]/g;

function applyFormatters(v: string, fs: Formatter[]): string {
  let out = v;
  for (const f of fs) {
    if (f.kind === "pad" && /^\d+$/.test(out)) out = out.padStart(+f.arg, "0");
    // 参数还没填（0）时不截断
    if (f.kind === "truncate" && +f.arg > 0 && out.length > +f.arg) out = out.slice(0, +f.arg) + "…";
    const ymd = f.kind === "date" && f.arg ? /^(\d{4})-(\d{2})-(\d{2})$/.exec(out) : null;
    if (ymd) out = f.arg.replace("YYYY", ymd[1]).replace("MM", ymd[2]).replace("DD", ymd[3]);
    if (f.kind === "default" && !out) out = f.arg;
  }
  return out;
}

/** 把不能用在文件名中的字符换成"_"并标出来（真正的清洗规则以 core 为准） */
function sanitize(raw: string, kind: "var" | "text"): Piece[] {
  const out: Piece[] = [];
  let last = 0;
  for (const m of raw.matchAll(ILLEGAL)) {
    if (m.index > last) out.push({ text: raw.slice(last, m.index), kind });
    out.push({ text: "_", kind: "sanitized", from: m[0], note: `“${m[0]}”不能用在文件名中，已替换` });
    last = m.index + 1;
  }
  if (last < raw.length) out.push({ text: raw.slice(last), kind });
  return out;
}

function renderSegs(segs: Segment[], sample: Record<string, string>): { pieces: Piece[]; empty: boolean } {
  const pieces: Piece[] = [];
  let anyVarEmpty = false;
  let anyVar = false;
  for (const seg of segs) {
    if (seg.type === "text") pieces.push(...sanitize(seg.value, "text"));
    else if (seg.type === "var") {
      anyVar = true;
      const raw = applyFormatters(sample[seg.name] ?? "", seg.formatters);
      if (!raw) {
        anyVarEmpty = true;
        pieces.push({ text: "", kind: "dropped", emptyVar: seg.name, note: `“${VARIABLES.find((x) => x.name === seg.name)?.label ?? seg.name}”为空` });
        continue;
      }
      pieces.push(...sanitize(raw, "var"));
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
  /** 这一层目录不创建：内容为空，或者设为可选且有变量为空 */
  omitted: boolean;
}

export function fakeRender(rule: NamingRule, sample: Record<string, string>): RenderedRow[] {
  return rule.rows.map((row, i) => {
    const r = renderSegs(row.segments, sample);
    const isFile = i === rule.rows.length - 1;
    const text = r.pieces.map((p) => p.text).join("");
    if (isFile) return { pieces: [...r.pieces, { text: ".mp4", kind: "text" }], omitted: false };
    return { pieces: r.pieces, omitted: !text.trim() || (row.optional && r.empty) };
  });
}

export function fakePath(rule: NamingRule, sample: Record<string, string>): string {
  return fakeRender(rule, sample)
    .filter((r) => !r.omitted)
    .map((r) => r.pieces.map((p) => p.text).join(""))
    .join("/");
}

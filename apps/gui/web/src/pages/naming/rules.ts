/**
 * 命名规则编辑器的视图模型。规则的数据结构是 core 的 AST（草案 02 §2），这里只做两件事：
 *
 * 1. AST 与编辑器里的"行 / 片段"互相转换：片段要有稳定的 id 供拖放使用。转换是无损的，
 *    可视化编辑器还不能编辑的片段（FirstOf）原样保留（`type: "raw"`），可以在文本视图里改；
 * 2. 稳定代码 → 界面文案（ADR-006 §6：core 不出文案）。
 *
 * 校验、渲染、清洗都在 core（`naming.preview`，ADR-008）。
 */
import type {
  Diagnostic,
  Formatter,
  Fragment,
  ImportIssue,
  NamingContext,
  NumberAlias,
  RuleOptions,
  RuleView,
  SamplePreview,
  Template,
  VarGroup,
  VarType,
  VariableView,
} from "../../core/types.gen";
import { currentLang } from "../../i18n";
import { tr } from "../../i18n";

// ---------- 视图模型 ----------

export type Segment =
  | { id: string; type: "var"; name: string; formatters: Formatter[] }
  | { id: string; type: "text"; value: string }
  | { id: string; type: "optional"; children: Segment[] }
  | { id: string; type: "raw"; fragment: Fragment };

export interface RuleRow {
  id: string;
  /** 整行可选：这一行里任意一个变量为空时，不创建这一层目录 */
  optional: boolean;
  segments: Segment[];
}

/** 正在编辑的规则 */
export interface EditorRule {
  id: string;
  name: string;
  /** 内置规则只读 */
  builtin: boolean;
  /** 还没有保存过 */
  isNew: boolean;
  options: RuleOptions;
  rows: RuleRow[];
}

let sid = 0;
export const segId = () => `seg${++sid}`;

function toSegment(f: Fragment): Segment {
  switch (f.type) {
    case "literal":
      return { id: segId(), type: "text", value: f.text };
    case "var":
      return { id: segId(), type: "var", name: f.name, formatters: f.formatters ?? [] };
    case "optional":
      return { id: segId(), type: "optional", children: f.fragments.map(toSegment) };
    default:
      return { id: segId(), type: "raw", fragment: f };
  }
}

function toFragment(s: Segment): Fragment {
  switch (s.type) {
    case "text":
      return { type: "literal", text: s.value };
    case "var":
      return { type: "var", name: s.name, formatters: s.formatters };
    case "optional":
      return { type: "optional", fragments: s.children.map(toFragment) };
    case "raw":
      return s.fragment;
  }
}

export const toRows = (t: Template): RuleRow[] => t.segments.map((s) => ({ id: segId(), optional: s.optional ?? false, segments: s.fragments.map(toSegment) }));

export const toTemplate = (rows: RuleRow[]): Template => ({ segments: rows.map((r) => ({ optional: r.optional, fragments: r.segments.map(toFragment) })) });

export const toEditor = (v: RuleView): EditorRule => ({
  id: v.rule.id,
  name: v.rule.name,
  builtin: v.builtin,
  isNew: false,
  options: v.rule.options ?? {},
  rows: toRows(v.rule.template),
});

// ---------- 文案 ----------

export const CONTEXTS: [NamingContext, string][] = [
  ["normal", tr`单个视频`],
  ["part", tr`多P视频`],
  ["collection", tr`合集`],
  ["interactive", tr`互动视频`],
  ["bangumi", tr`番剧影视`],
  ["course", tr`课程`],
  ["favorite", tr`收藏夹`],
  ["space", tr`个人空间`],
  ["history", tr`历史记录`],
  ["watch_later", tr`稍后再看`],
  ["weekly", tr`每周必看`],
  ["audio", tr`音频`],
];

export const contextLabel = (c: NamingContext) => CONTEXTS.find(([v]) => v === c)?.[1] ?? c;

export const SINGLE_VIDEO_RULE = "builtin.single_video";
export const MEDIA_SERVER_RULE = "builtin.media_server";
/** 不属于某个内容类型、要用户自己选用的内置规则 */
export const OPTIONAL_RULES = [MEDIA_SERVER_RULE, SINGLE_VIDEO_RULE];

/** 内置规则对应的命名上下文；自定义规则与 OPTIONAL_RULES 没有 */
export const builtinContext = (id: string): NamingContext | undefined => CONTEXTS.find(([c]) => id === `builtin.${c}`)?.[0];

/** 规则在界面上的名字 */
export function ruleName(id: string, name: string): string {
  if (id === SINGLE_VIDEO_RULE) return tr`只用标题`;
  if (id === MEDIA_SERVER_RULE) return tr`媒体服务器（S01E01）`;
  const c = builtinContext(id);
  return c ? tr`默认 · ${contextLabel(c)}` : name.trim() || tr`未命名`;
}

export const GROUP_LABEL: Record<VarGroup, string> = {
  common: tr`常用`,
  title: tr`标题`,
  index: tr`序号`,
  time: tr`时间`,
  id: "ID",
  source: tr`来源`,
  media: tr`媒体参数`,
};

const VAR_LABEL: Record<string, string> = {
  leaf_title: tr`标题`,
  parent_title: tr`稿件标题`,
  source_title: tr`来源标题`,
  collection_title: tr`合集名`,
  section_title: tr`章节名`,
  series_title: tr`课程名`,
  season_title: tr`番剧名`,
  episode_title: tr`单集标题`,
  number: tr`编号`,
  order: tr`列表序号`,
  index_in_group: tr`组内序号`,
  batch_index: tr`本次下载序号`,
  p: tr`分P序号`,
  episode_number: tr`集数`,
  season_number: tr`季序号`,
  section_index: tr`章节序号`,
  index_in_section: tr`章节内序号`,
  section_count: tr`章节总数`,
  pub_time: tr`发布时间`,
  pub_ts: tr`发布时间戳`,
  create_time: tr`下载时间`,
  create_ts: tr`下载时间戳`,
  fav_time: tr`收藏时间`,
  fav_ts: tr`收藏时间戳`,
  last_watched_time: tr`观看时间`,
  last_watched_ts: tr`观看时间戳`,
  aid: tr`AV 号`,
  bvid: tr`BV 号`,
  cid: "cid",
  ep_id: tr`ep 号`,
  season_id: tr`ss 号`,
  course_id: tr`课程 ID`,
  lesson_id: tr`课时 ID`,
  item_id: tr`商品 ID`,
  lesson_section_id: tr`课程章节 ID`,
  content_kind: tr`内容类型`,
  uploader: tr`UP 主`,
  uploader_uid: tr`UP 主 UID`,
  favorites_name: tr`收藏夹名`,
  favorites_id: tr`收藏夹 ID`,
  favorites_owner: tr`收藏夹主人`,
  favorites_owner_id: tr`收藏夹主人 UID`,
  space_owner: tr`空间主人`,
  space_owner_id: tr`空间主人 UID`,
  video_quality: tr`画质`,
  video_codec: tr`视频编码`,
  audio_quality: tr`音质`,
};

export const varLabel = (name: string) => VAR_LABEL[name] ?? name;

/** 把路径里"选定码流后才有值"的占位符 `{video_quality}` 换成中文名 */
export const localizePlaceholders = (s: string) => s.replace(/\{(video_quality|video_codec|audio_quality)\}/g, (_, name: string) => `{${varLabel(name)}}`);

export const NUMBER_ALIASES: [NumberAlias, string][] = [
  ["order", tr`列表序号`],
  ["index_in_group", tr`组内序号`],
  ["episode_number", tr`集数`],
  ["batch_index", tr`本次下载序号`],
];

/** 示例值的显示文字 */
export function sampleText(v: VariableView): string {
  return v.sample.type === "time" ? new Date(v.sample.value).toLocaleDateString(currentLang()) : String(v.sample.value);
}

/** 变量在某个上下文里不可用的原因；可用时返回 undefined */
export function unavailableReason(v: VariableView | undefined, ctx: NamingContext): string | undefined {
  return v?.availability[ctx] === "never" ? tr`${contextLabel(ctx)}没有“${varLabel(v.name)}”` : undefined;
}

const FORMATTER_LABEL: Record<Formatter["type"], string> = {
  pad: tr`补零`,
  truncate: tr`截断`,
  date: tr`日期格式`,
  default: tr`为空时`,
  tz: tr`时区`,
  offset: tr`加减`,
  replace: tr`替换`,
  upper: tr`转大写`,
  lower: tr`转小写`,
};
export const formatterLabel = (k: Formatter["type"]) => FORMATTER_LABEL[k];

/** 格式的参数，显示在片段上 */
export function formatterArg(f: Formatter): string {
  switch (f.type) {
    case "pad":
      return `${f.width}${f.fill === "0" ? "" : tr`（${f.fill}）`}`;
    case "truncate":
      return String(f.max);
    case "date":
      return f.pattern;
    case "default":
      return f.text;
    case "offset":
      return f.delta >= 0 ? `+${f.delta}` : String(f.delta);
    case "replace":
      return tr`“${f.from}”为“${f.to}”`;
    case "tz":
      return f.tz.type === "local" ? tr`本地` : `UTC${f.tz.seconds < 0 ? "−" : "+"}${Math.abs(f.tz.seconds) / 3600}`;
    default:
      return "";
  }
}

/** 可视化编辑器里能加、能改参数的格式；其余格式可以看、可以移除，参数在文本视图里写 */
export type EditableKind = "pad" | "truncate" | "date" | "default";

export const formattersFor = (t: VarType | undefined): EditableKind[] => [t === "int" ? "pad" : t === "time" ? "date" : "truncate", "default"];

export function newFormatter(k: EditableKind): Formatter {
  switch (k) {
    case "pad":
      return { type: "pad", width: 2, fill: "0" };
    case "truncate":
      return { type: "truncate", max: 40, ellipsis: "…" };
    case "date":
      return { type: "date", pattern: "YYYY-MM-DD" };
    case "default":
      return { type: "default", text: tr`未知` };
  }
}

/** 片段的简短说明（FirstOf 等不能展开编辑的片段） */
export function rawLabel(f: Fragment): string {
  const brief = (x: Fragment): string =>
    x.type === "literal" ? x.text : x.type === "var" ? varLabel(x.name) : x.type === "optional" ? x.fragments.map(brief).join("") : x.alternatives.map((a) => a.map(brief).join("")).join(" / ");
  return f.type === "first_of" ? tr`取第一个有值的：${brief(f)}` : brief(f);
}

export interface HintText {
  level: "error" | "warn" | "info";
  text: string;
}

const where = (d: Diagnostic, layers: number) => {
  const i = d.path?.[0];
  return i == null ? "" : i === layers - 1 ? tr`文件名：` : tr`第 ${i + 1} 层目录：`;
};

function diagnosticText(d: Diagnostic, ctx: NamingContext): string | undefined {
  switch (d.code) {
    case "unknown_variable":
      return tr`没有“${d.name}”这个变量`;
    case "formatter":
      return {
        type_mismatch: tr`有一种格式不适用于这个变量`,
        time_without_date: tr`时间变量必须设置日期格式`,
        illegal_char_in_pattern: tr`日期格式里有不能用在文件名中的字符`,
        tz_after_date: tr`时区要写在日期格式之前`,
      }[d.kind];
    case "literal_separator":
      return tr`文字里不能有“/”，要分文件夹请添加目录层`;
    case "first_of_arity":
      return tr`“取第一个有值的”至少要有两个选项，而且都不能为空`;
    case "too_deep":
      return tr`可选段嵌套得太深`;
    case "optional_without_variable":
      return tr`可选的部分里没有变量，永远不会被省略`;
    case "unavailable_variable":
      return tr`${contextLabel(ctx)}没有“${varLabel(d.name)}”，用到它的地方总是空的`;
    case "empty_variable":
      return tr`“${varLabel(d.name)}”为空，对应位置留空；放进可选段可以一起省略`;
    case "empty_result":
      return tr`内容为空，用“_”代替`;
    case "sanitized":
      return tr`有 ${d.count} 个不能用在文件名中的字符，已替换`;
    case "reserved_name":
      return tr`是 Windows 的保留名，已改写`;
    case "truncated":
      return tr`太长，已从 ${d.from_chars} 字截断到 ${d.kept_chars} 字`;
    case "root_too_long":
      return tr`保存位置本身的路径太长，完整路径可能超过 Windows 的 260 字符限制`;
    default:
      return undefined;
  }
}

/** 一条诊断的说明；不需要告诉用户的返回 undefined */
export function diagnosticHint(d: Diagnostic, layers: number, ctx: NamingContext): HintText | undefined {
  const text = diagnosticText(d, ctx);
  return text ? { level: d.severity === "warning" ? "warn" : d.severity, text: `${where(d, layers)}${text}` } : undefined;
}

/** 渲染样本时才会出现的诊断；其余的来自模板本身，只在预览下方提示一次 */
const SAMPLE_CODES: Diagnostic["code"][] = ["empty_variable", "empty_result", "sanitized", "reserved_name", "truncated", "root_too_long"];

const unique = (hints: (HintText | undefined)[]): HintText[] => {
  const seen = new Map<string, HintText>();
  for (const h of hints) if (h && !seen.has(h.text)) seen.set(h.text, h);
  return [...seen.values()];
};

export function sampleHints(s: SamplePreview, layers: number): HintText[] {
  return unique([
    ...s.diagnostics.filter((d) => SAMPLE_CODES.includes(d.code)).map((d) => diagnosticHint(d, layers, s.context)),
    // 只提示省略的目录层；段内的可选部分省略后，从结果就能看出来
    ...s.dropped
      .filter((d) => d.path.length === 1)
      .map((d): HintText => ({ level: "info", text: tr`${d.because.map((n) => tr`“${varLabel(n)}”`).join("")}为空，已省略第 ${d.path[0] + 1} 层目录` })),
  ]);
}

export const templateHints = (ds: Diagnostic[], layers: number, ctx: NamingContext): HintText[] => unique(ds.map((d) => diagnosticHint(d, layers, ctx)));

/** 把结果里来自变量的部分标出来：按出现顺序逐个找变量的输出（只影响显示） */
export function highlight(s: SamplePreview): { text: string; isVar: boolean }[][] {
  const outputs = s.vars.map((v) => v.output).filter((o): o is string => !!o);
  let next = 0;
  return s.segments.map((seg) => {
    const pieces: { text: string; isVar: boolean }[] = [];
    let at = 0;
    while (next < outputs.length) {
      const i = seg.indexOf(outputs[next], at);
      if (i < 0) break;
      if (i > at) pieces.push({ text: seg.slice(at, i), isVar: false });
      pieces.push({ text: outputs[next], isVar: true });
      at = i + outputs[next].length;
      next++;
    }
    if (at < seg.length) pieces.push({ text: seg.slice(at), isVar: false });
    return pieces;
  });
}

/** 2.x 规则转换中发现的问题 */
export function importIssueText(i: ImportIssue): HintText {
  switch (i.code) {
    case "unknown_variable":
      return { level: "error", text: tr`没有“${i.name}”这个变量` };
    case "unsupported": {
      const why = {
        bad_braces: tr`花括号没有成对出现`,
        conversion: tr`不支持“!r”这类转换符`,
        nested_spec: tr`不支持嵌套的格式`,
        format_spec: tr`不支持这种格式`,
        strftime: tr`不支持这种日期格式`,
        cross_layer_optional: tr`可选段不能跨越多层文件夹`,
        too_deep: tr`可选段嵌套得太深`,
      }[i.reason];
      return { level: "error", text: tr`“${i.text}”要手动改写：${why}` };
    }
    case "renamed":
      return { level: "info", text: tr`变量 ${i.from} 已改名为 ${i.to}` };
    case "timestamp_unit":
      return { level: "warn", text: tr`“${varLabel(i.name)}”的单位从毫秒改成了秒` };
    case "dropped_delimiter":
      return { level: "info", text: tr`第 ${i.offset + 1} 个字符是多余的尖括号，已去掉` };
    case "pattern_sanitized":
      return { level: "info", text: tr`“${varLabel(i.name)}”的日期格式里有不能用在文件名中的字符，已换成“_”` };
  }
}

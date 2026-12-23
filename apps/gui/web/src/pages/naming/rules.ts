/**
 * 命名规则编辑器的本地数据，结构对照设计草案 02：规则 = 若干目录层 + 文件名；
 * 片段 = 变量（带格式化器链）/ 字面量 / 可选段（Optional，内含片段）。
 *
 * 【未接入】变量表、渲染预览、清洗与诊断应调用 core 的 `naming.variables` / `naming.preview` /
 * `naming.validate`（ADR-008 职责边界），core 还没有这些用例（P5-04、P5-22，见 docs/phases/P5-backend-gaps.md），
 * 这里先保留 UI demo 的本地实现，规则也不传给 core。
 */

export interface Formatter {
  kind: "pad" | "truncate" | "date" | "default";
  arg: string;
}

export type Segment =
  | { id: string; type: "var"; name: string; formatters: Formatter[] }
  | { id: string; type: "text"; value: string }
  | { id: string; type: "optional"; children: Segment[] };

export interface RuleRow {
  id: string;
  /** 整行可选：这一行里任意一个变量为空时，不创建这一层目录 */
  optional: boolean;
  segments: Segment[];
}

export interface NamingRule {
  id: string;
  name: string;
  appliesTo: string;
  isDefault: boolean;
  rows: RuleRow[];
}

export interface VarDef {
  name: string;
  label: string;
  group: string;
  example: string;
  /** 取值类型，决定能加哪些格式（草案 02 §3）；缺省是文本 */
  type?: "int" | "time";
  /** 只有这些内容类型才有这个变量；用在别的类型里仍可插入，但显示为灰色并说明原因（见 unavailableReason） */
  only?: string[];
  recommended?: boolean;
}

export const VARIABLES: VarDef[] = [
  { name: "leaf_title", label: "标题", group: "基本", example: "第 7 话 重逢", recommended: true },
  { name: "parent_title", label: "稿件标题", group: "基本", example: "城市漫步 4K 合辑" },
  { name: "p", label: "分P序号", group: "基本", example: "3", type: "int" },
  { name: "order", label: "序号", group: "基本", example: "7", type: "int" },
  { name: "season_title", label: "番剧名", group: "番剧", example: "星海旅人", only: ["番剧"], recommended: true },
  { name: "season_number", label: "季序号", group: "番剧", example: "1", type: "int", only: ["番剧"], recommended: true },
  { name: "episode_number", label: "集数", group: "番剧", example: "7", type: "int", only: ["番剧"], recommended: true },
  { name: "episode_title", label: "单集标题", group: "番剧", example: "重逢", only: ["番剧"] },
  { name: "section_title", label: "章节名", group: "合集", example: "第一章 · 准备环境" },
  { name: "collection_title", label: "合集名", group: "合集", example: "Rust 入门", only: ["合集"] },
  { name: "uploader", label: "UP 主", group: "UP 主", example: "代码与咖啡" },
  { name: "pub_time", label: "发布时间", group: "时间", example: "2026-04-05", type: "time" },
  { name: "video_quality", label: "画质", group: "媒体", example: "1080P" },
  { name: "video_codec", label: "编码", group: "媒体", example: "AVC" },
  { name: "bvid", label: "BV 号", group: "ID", example: "BV1xx0000007" },
  { name: "ep_id", label: "ep 号", group: "ID", example: "000007" },
];

/** 规则可以用于哪些内容类型（与解析来源的类型名一致） */
export const RULE_TYPES = ["全部类型", "番剧", "合集", "多P视频", "收藏夹"];

/** 规则在界面上的名字 */
export const ruleName = (r: NamingRule) => r.name.trim() || "未命名";

/** 下载某个类型的内容时用哪条规则：手动选过的 → 这个类型的默认规则 → 用于全部类型的 */
export function pickRule(rules: NamingRule[], kind: string, ruleByKind: Record<string, string>): NamingRule {
  const type = kind === "订阅合集" ? "合集" : kind;
  return (
    rules.find((r) => r.id === ruleByKind[kind]) ??
    rules.find((r) => r.isDefault && r.appliesTo === type) ??
    rules.find((r) => r.appliesTo === "全部类型") ??
    rules[0]
  );
}

/** 变量在某个类型的规则里不可用的原因；可用时返回 undefined */
export function unavailableReason(v: VarDef | undefined, type: string): string | undefined {
  return v?.only && type !== "全部类型" && !v.only.includes(type) ? `${type}没有“${v.label}”` : undefined;
}

export const FORMATTER_LABEL: Record<Formatter["kind"], string> = {
  pad: "补零",
  truncate: "截断",
  date: "日期格式",
  default: "为空时",
};

/** 某个变量能加的格式：补零只用于整数，日期格式只用于时间，截断只用于文本 */
export function formattersFor(v: VarDef | undefined): Formatter["kind"][] {
  return [v?.type === "int" ? "pad" : v?.type === "time" ? "date" : "truncate", "default"];
}

let sid = 0;
export const segId = () => `seg${++sid}`;
const v = (name: string, formatters: Formatter[] = []): Segment => ({ id: segId(), type: "var", name, formatters });
const t = (value: string): Segment => ({ id: segId(), type: "text", value });

export function initialRules(): NamingRule[] {
  return [
    {
      id: "r-bangumi",
      name: "媒体服务器友好",
      appliesTo: "番剧",
      isDefault: true,
      rows: [
        { id: "row1", optional: false, segments: [v("season_title")] },
        { id: "row2", optional: false, segments: [t("Season "), v("season_number", [{ kind: "pad", arg: "2" }])] },
        {
          id: "row3",
          optional: false,
          segments: [
            v("season_title"),
            t(" - S"),
            v("season_number", [{ kind: "pad", arg: "2" }]),
            t("E"),
            v("episode_number", [{ kind: "pad", arg: "2" }]),
            { id: segId(), type: "optional", children: [t(" - "), v("episode_title", [{ kind: "truncate", arg: "40" }])] },
          ],
        },
      ],
    },
    {
      id: "r-collection",
      name: "按章节分文件夹",
      appliesTo: "合集",
      isDefault: true,
      rows: [
        { id: "rowc1", optional: false, segments: [v("uploader"), t(" - "), v("collection_title")] },
        { id: "rowc2", optional: true, segments: [v("section_title")] },
        { id: "rowc3", optional: false, segments: [v("order", [{ kind: "pad", arg: "3" }]), t(". "), v("leaf_title")] },
      ],
    },
    {
      id: "r-simple",
      name: "只用标题",
      appliesTo: "全部类型",
      isDefault: false,
      rows: [{ id: "rows1", optional: false, segments: [v("leaf_title")] }],
    },
  ];
}

/** 预览用的样本条目：键是变量名，没有的变量留空 */
export type Sample = Record<string, string>;

/** 番剧样本（取自"星海旅人"会话） */
const BANGUMI_SAMPLES: Sample[] = [
  { leaf_title: "第 7 话 重逢", episode_title: "重逢", order: "7", season_title: "星海旅人", season_number: "1", episode_number: "7", section_title: "正片", uploader: "示例动画工作室", pub_time: "2026-04-05", video_quality: "1080P", video_codec: "AVC", bvid: "BV1xx0000007", ep_id: "000007", p: "", parent_title: "", collection_title: "" },
  { leaf_title: "第 8 话 回声之海: 上篇/下篇", episode_title: "回声之海: 上篇/下篇", order: "8", season_title: "星海旅人", season_number: "1", episode_number: "8", section_title: "正片", uploader: "示例动画工作室", pub_time: "2026-04-12", video_quality: "1080P", video_codec: "AVC", bvid: "BV1xx0000008", ep_id: "000008", p: "", parent_title: "", collection_title: "" },
  { leaf_title: "正式预告", episode_title: "正式预告", order: "25", season_title: "星海旅人", season_number: "1", episode_number: "", section_title: "PV", uploader: "示例动画工作室", pub_time: "2026-01-23", video_quality: "1080P", video_codec: "AVC", bvid: "BV1xx0000025", ep_id: "000025", p: "", parent_title: "", collection_title: "" },
];

const base = { video_quality: "1080P", video_codec: "AVC" };

/** 合集样本（取自"Rust 入门"会话）；第三条没有章节，用来演示可选的目录层 */
const COLLECTION_SAMPLES: Sample[] = [
  { ...base, leaf_title: "Rust 入门 1-1：所有权", order: "1", section_title: "第一章 · 准备环境", collection_title: "Rust 入门", uploader: "代码与咖啡", pub_time: "2026-02-14", bvid: "BV1xx0000201" },
  { ...base, leaf_title: "Rust 入门 2-3：借用检查 / 常见报错", order: "9", section_title: "第二章 · 所有权与借用", collection_title: "Rust 入门", uploader: "代码与咖啡", pub_time: "2026-03-07", bvid: "BV1xx0000209" },
  { ...base, leaf_title: "Rust 入门 番外：学习路线", order: "42", section_title: "", collection_title: "Rust 入门", uploader: "代码与咖啡", pub_time: "2026-05-30", bvid: "BV1xx0000242" },
];

/** 多P视频样本 */
const PARTS_SAMPLES: Sample[] = [
  { ...base, leaf_title: "老街夜骑", parent_title: "城市漫步 4K 合辑", p: "1", order: "1", uploader: "慢镜头日记", pub_time: "2026-03-21", bvid: "BV1xx0000301" },
  { ...base, leaf_title: "灯塔旅拍: 日出 / 日落", parent_title: "城市漫步 4K 合辑", p: "12", order: "12", uploader: "慢镜头日记", pub_time: "2026-03-21", bvid: "BV1xx0000301" },
];

/** 收藏夹样本：来自不同 UP 主的单个视频 */
const FAVORITE_SAMPLES: Sample[] = [
  { ...base, leaf_title: "海边小镇探店", order: "1", uploader: "橘子汽水", pub_time: "2026-06-02", bvid: "BV1xx0000401" },
  { ...base, leaf_title: "在家做饭：一人食？两人食？", order: "2", uploader: "北纬三十度", pub_time: "2026-06-11", bvid: "BV1xx0000402" },
];

/** 规则预览与下载选项的路径预览用哪些样本：与规则适用的类型一致，"全部类型"各取一条 */
export function samplesFor(type: string): Sample[] {
  if (type === "番剧") return BANGUMI_SAMPLES;
  if (type === "合集" || type === "订阅合集") return COLLECTION_SAMPLES;
  if (type === "多P视频") return PARTS_SAMPLES;
  if (type === "全部类型") return [BANGUMI_SAMPLES[0], COLLECTION_SAMPLES[1], PARTS_SAMPLES[0]];
  return FAVORITE_SAMPLES;
}

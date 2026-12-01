/**
 * 命名模板的模拟数据，结构对照设计草案 02：规则 = 若干目录层 + 文件名；
 * 片段 = 变量（带格式化器链）/ 字面量 / 可选段（Optional，内含片段）。
 *
 * 注意：demo 里的"渲染预览"是前端假实现，只为展示交互；
 * P5 中渲染、清洗、诊断一律调用 core 的 `naming.preview`（ADR-008 职责边界）。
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
  /** 整行可选：所有变量都为空时这一层目录省略 */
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
  /** 当前类型不可用的变量仍可插入，但显示为灰色并说明原因 */
  unavailable?: string;
  recommended?: boolean;
}

export const VARIABLES: VarDef[] = [
  { name: "leaf_title", label: "标题", group: "基本", example: "第 7 话 重逢", recommended: true },
  { name: "parent_title", label: "稿件标题", group: "基本", example: "城市漫步 4K 合辑" },
  { name: "p", label: "分P序号", group: "基本", example: "3" },
  { name: "order", label: "来源内序号", group: "基本", example: "7" },
  { name: "season_title", label: "番剧名", group: "番剧", example: "星海旅人", recommended: true },
  { name: "season_number", label: "季序号", group: "番剧", example: "1", recommended: true },
  { name: "episode_number", label: "集数", group: "番剧", example: "7", recommended: true },
  { name: "episode_title", label: "单集标题", group: "番剧", example: "重逢" },
  { name: "section_title", label: "章节名", group: "合集", example: "正片" },
  { name: "collection_title", label: "合集名", group: "合集", example: "Rust 入门", unavailable: "当前规则用于番剧，番剧没有合集名" },
  { name: "uploader", label: "UP 主", group: "UP 主", example: "示例动画工作室" },
  { name: "pub_time", label: "发布时间", group: "时间", example: "2026-04-05" },
  { name: "video_quality", label: "画质", group: "媒体", example: "1080P" },
  { name: "video_codec", label: "编码", group: "媒体", example: "AVC" },
  { name: "bvid", label: "BV 号", group: "ID", example: "BV1xx0000007" },
  { name: "ep_id", label: "ep 号", group: "ID", example: "000007" },
];

export const FORMATTER_LABEL: Record<Formatter["kind"], string> = {
  pad: "补零",
  truncate: "截断",
  date: "日期格式",
  default: "为空时",
};

let sid = 0;
export const segId = () => `seg${++sid}`;
const v = (name: string, formatters: Formatter[] = []): Segment => ({ id: segId(), type: "var", name, formatters });
const t = (value: string): Segment => ({ id: segId(), type: "text", value });

export function initialRules(): NamingRule[] {
  return [
    {
      id: "r-bangumi",
      name: "番剧 · 媒体服务器友好",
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
      name: "合集 · 按章节分文件夹",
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
      name: "简洁 · 只用标题",
      appliesTo: "全部类型",
      isDefault: false,
      rows: [{ id: "rows1", optional: false, segments: [v("leaf_title")] }],
    },
  ];
}

/** 预览用的样本条目（取自"星海旅人"会话） */
export const SAMPLES: Record<string, string>[] = [
  { leaf_title: "第 7 话 重逢", episode_title: "重逢", order: "7", season_title: "星海旅人", season_number: "1", episode_number: "7", section_title: "正片", uploader: "示例动画工作室", pub_time: "2026-04-05", video_quality: "1080P", video_codec: "AVC", bvid: "BV1xx0000007", ep_id: "000007", p: "", parent_title: "", collection_title: "" },
  { leaf_title: "第 8 话 回声之海: 上篇/下篇", episode_title: "回声之海: 上篇/下篇", order: "8", season_title: "星海旅人", season_number: "1", episode_number: "8", section_title: "正片", uploader: "示例动画工作室", pub_time: "2026-04-12", video_quality: "1080P", video_codec: "AVC", bvid: "BV1xx0000008", ep_id: "000008", p: "", parent_title: "", collection_title: "" },
  { leaf_title: "正式预告", episode_title: "正式预告", order: "25", season_title: "星海旅人", season_number: "1", episode_number: "", section_title: "PV", uploader: "示例动画工作室", pub_time: "2026-03-20", video_quality: "1080P", video_codec: "AVC", bvid: "BV1xx0000025", ep_id: "000025", p: "", parent_title: "", collection_title: "" },
];

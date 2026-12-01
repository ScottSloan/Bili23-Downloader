/** 媒体库的模拟数据，对照设计草案 03：作品 → 条目 → 变体 → 文件状态 */
import { WORDS, int, pick, rng } from "./rand";

export type FileState = "present" | "missing" | "unreachable" | "unknown";

export interface Variant {
  label: string; // 例如 1080P · AVC
  size: number;
  state: FileState;
  path: string;
}

export interface LibraryEntry {
  id: string;
  title: string;
  variants: Variant[];
}

export interface LibraryWork {
  id: string;
  title: string;
  kind: "番剧" | "合集" | "多P视频" | "单个视频";
  up: string;
  coverSeed: number;
  year: number;
  entries: LibraryEntry[];
  root: string;
  addedAt: number;
}

export const FILE_STATE_LABEL: Record<FileState, string> = {
  present: "存在",
  missing: "缺失",
  unreachable: "无法访问",
  unknown: "未检查",
};

export const ROOTS = [
  { path: "D:\\Videos\\Bili23", online: true, label: "本机 · D 盘" },
  { path: "E:\\Archive", online: false, label: "移动硬盘 · E 盘（未接入）" },
];

export function makeLibrary(): LibraryWork[] {
  const r = rng(303);
  const works: LibraryWork[] = [];
  const kinds = ["番剧", "合集", "多P视频", "单个视频"] as const;
  for (let i = 0; i < 48; i++) {
    const kind = i === 0 ? "番剧" : pick(r, kinds);
    const n = kind === "单个视频" ? 1 : kind === "番剧" ? int(r, 6, 13) : int(r, 2, 10);
    const root = r() < 0.2 ? ROOTS[1].path : ROOTS[0].path;
    const title =
      i === 0
        ? "星海旅人 第一季"
        : kind === "番剧"
          ? `${pick(r, WORDS.places)}物语 第${pick(r, ["一", "二", "三"])}季`
          : kind === "合集"
            ? `${pick(r, WORDS.topics)}从零开始`
            : `${pick(r, WORDS.places)}${pick(r, WORDS.acts)}`;
    const entries: LibraryEntry[] = Array.from({ length: n }, (_, j) => {
      const unreachable = root === ROOTS[1].path;
      const st: FileState = unreachable ? "unreachable" : r() < 0.07 ? "missing" : "present";
      const variants: Variant[] = [
        { label: "1080P · AVC", size: int(r, 200, 900) * 1024 * 1024, state: st, path: `${root}\\${title}\\${j + 1}.mp4` },
      ];
      if (r() < 0.15)
        variants.push({ label: "4K · HEVC", size: int(r, 900, 2600) * 1024 * 1024, state: unreachable ? "unreachable" : "present", path: `${root}\\${title}\\${j + 1} [4K].mp4` });
      return {
        id: `e${i}-${j}`,
        title: kind === "番剧" ? `第 ${j + 1} 话` : n === 1 ? title : `P${j + 1}`,
        variants,
      };
    });
    works.push({
      id: `w${i}`,
      title,
      kind,
      up: kind === "番剧" ? "示例动画工作室" : pick(r, WORDS.ups),
      coverSeed: i === 0 ? 4242 : int(r, 1, 99999),
      year: int(r, 2019, 2026),
      entries,
      root,
      addedAt: Date.UTC(2026, 10, 30) - i * 86_400_000 * 2,
    });
  }
  return works;
}

export function workState(w: LibraryWork): FileState {
  const states = w.entries.flatMap((e) => e.variants.map((v) => v.state));
  if (states.includes("unreachable")) return "unreachable";
  if (states.includes("missing")) return "missing";
  return "present";
}

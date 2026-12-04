/** 可复现的伪随机数（mulberry32），保证每次刷新模拟数据一致 */
export function rng(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function pick<T>(r: () => number, arr: readonly T[]): T {
  return arr[Math.floor(r() * arr.length)];
}

export function int(r: () => number, min: number, max: number): number {
  return Math.floor(min + r() * (max - min + 1));
}

export function fmtDuration(sec: number): string {
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = sec % 60;
  const mm = String(m).padStart(h ? 2 : 1, "0");
  const ss = String(s).padStart(2, "0");
  return h ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

export function fmtBytes(n: number): string {
  if (n < 1024) return `${Math.round(n)} B`;
  const u = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < u.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(v >= 100 ? 0 : 1)} ${u[i]}`;
}

/** 日期与时间：2026-11-30 20:00 */
export function fmtTime(ms: number): string {
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** 近期事件的时间：今天 20:00、昨天 20:00、11-30 20:00，往年的才带年份 */
export function fmtWhen(ms: number): string {
  const [day, clock] = fmtTime(ms).split(" ");
  const now = Date.now();
  if (day === fmtTime(now).slice(0, 10)) return `今天 ${clock}`;
  if (day === fmtTime(now - 86_400_000).slice(0, 10)) return `昨天 ${clock}`;
  return `${day.startsWith(`${new Date(now).getFullYear()}-`) ? day.slice(5) : day} ${clock}`;
}

/** 虚构的标题词库：不对应任何真实作品或 UP 主 */
export const WORDS = {
  places: ["海边小镇", "旧书店", "雨夜车站", "山间茶田", "灯塔", "老街", "天台", "星空营地", "早市", "樱花坡", "温室", "钟楼"],
  acts: ["散步", "探店", "做饭", "修复", "露营", "写生", "夜骑", "开箱", "试听", "旅拍", "手作", "练习"],
  topics: ["所有权", "借用检查", "生命周期", "异步运行时", "模式匹配", "宏", "错误处理", "迭代器", "智能指针", "并发", "trait 对象", "单元测试"],
  ups: ["像素旅馆", "代码与咖啡", "北纬三十度", "慢镜头日记", "小熊工作室", "夜航船", "白噪音电台", "橘子汽水"],
  epTitles: [
    "启程之日", "星图的碎片", "无人的港口", "第一次领航", "风暴前夜", "失落的信标",
    "重逢", "回声之海", "沉默的舰桥", "光年之外", "破晓", "归航",
    "新的航线", "迷雾星云", "约定", "冰封的卫星", "旧日的灯", "双子星",
    "裂隙", "最后的补给站", "星海的另一端", "告别", "远方来信", "旅人之歌",
  ],
};

/**
 * 主题风格（【已定·2026-12-01】保留"晴空"与"放映厅"两套，用户可在设置中切换；"樱桃汽水"已淘汰）。
 *
 * 每套风格 = 默认强调色 + 表面色（明 / 暗）+ 圆角 + 阴影；强调色可以由用户自定义（预设色板或取色）。
 * 自定义颜色只取色相与饱和度，亮度由 16 级色阶统一决定，保证任何颜色在明暗主题下的对比度都可控。
 * 主题 = Fluent 品牌色色阶（BrandVariants）+ 对 Fluent token 的少量覆盖 + Fluent 没有的扩展变量（`--b23-*`）。
 */
import {
  createDarkTheme,
  createLightTheme,
  type BrandVariants,
  type Theme,
} from "@fluentui/react-components";

export type DirectionId = "fluent" | "cinema";
export type CardStyle = "overlay" | "below";
export type ColorMode = "light" | "dark";

export interface Direction {
  id: DirectionId;
  name: string;
  tagline: string;
  /** 品牌色的色相与饱和度，用来生成 16 级色阶 */
  brand: { hue: number; sat: number };
  /** 第二强调色（用于徽标、图表、少量点缀） */
  accent2: string;
  radius: { s: number; m: number; l: number; xl: number };
  /** 背景色调（light / dark） */
  surfaces: Record<ColorMode, SurfaceSet>;
  /** 卡片阴影 */
  shadow: Record<ColorMode, string>;
}

interface SurfaceSet {
  /** 窗口底色（导航栏与标题栏所在的层） */
  app: string;
  /** 内容区底色 */
  canvas: string;
  /** 卡片 / 面板 */
  card: string;
  /** 卡片悬停 */
  cardHover: string;
  /** 导航栏 */
  nav: string;
  /** 分隔线 */
  stroke: string;
}

export const DIRECTIONS: Direction[] = [
  {
    id: "fluent",
    name: "晴空",
    tagline: "Fluent 原生：贴近 Windows 11，中性灰加天蓝，克制、信息密度高",
    brand: { hue: 205, sat: 88 },
    accent2: "#7A5AF8",
    radius: { s: 4, m: 6, l: 8, xl: 12 },
    surfaces: {
      light: {
        app: "#EEF1F5",
        canvas: "#F7F9FB",
        card: "#FFFFFF",
        cardHover: "#F5F8FB",
        nav: "rgba(238,241,245,0.85)",
        stroke: "#E1E5EA",
      },
      dark: {
        app: "#1B1D21",
        canvas: "#202328",
        card: "#2A2D33",
        cardHover: "#31353C",
        nav: "rgba(27,29,33,0.85)",
        stroke: "#363A41",
      },
    },
    shadow: {
      light: "0 1px 2px rgba(16,24,40,.06), 0 1px 3px rgba(16,24,40,.08)",
      dark: "0 1px 2px rgba(0,0,0,.4)",
    },
  },
  {
    id: "cinema",
    name: "放映厅",
    tagline: "沉浸媒体中心：深色优先、海报墙为主角，青绿强调，表面更深、对比更强",
    brand: { hue: 172, sat: 70 },
    accent2: "#F5A524",
    radius: { s: 4, m: 8, l: 10, xl: 14 },
    surfaces: {
      light: {
        app: "#E9ECEF",
        canvas: "#F4F5F7",
        card: "#FFFFFF",
        cardHover: "#F0F3F4",
        nav: "rgba(233,236,239,0.9)",
        stroke: "#DADFE3",
      },
      dark: {
        app: "#0B0E12",
        canvas: "#10141A",
        card: "#171C23",
        cardHover: "#1E242D",
        nav: "rgba(11,14,18,0.92)",
        stroke: "#232A33",
      },
    },
    shadow: {
      light: "0 2px 4px rgba(15,23,42,.08), 0 6px 16px rgba(15,23,42,.06)",
      dark: "0 4px 18px rgba(0,0,0,.55)",
    },
  },
];

export function getDirection(id: DirectionId): Direction {
  return DIRECTIONS.find((d) => d.id === id) ?? DIRECTIONS[0];
}

/** HSL → #RRGGBB */
function hsl(h: number, s: number, l: number): string {
  const sN = s / 100;
  const lN = l / 100;
  const k = (n: number) => (n + h / 30) % 12;
  const a = sN * Math.min(lN, 1 - lN);
  const f = (n: number) => lN - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)));
  const hex = (x: number) =>
    Math.round(x * 255)
      .toString(16)
      .padStart(2, "0");
  return `#${hex(f(0))}${hex(f(8))}${hex(f(4))}`.toUpperCase();
}

/** 由色相与饱和度生成 Fluent 的 16 级品牌色阶（10 最深，160 最浅） */
export function brandRamp(hue: number, sat: number): BrandVariants {
  const steps = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160] as const;
  const ramp = {} as Record<(typeof steps)[number], string>;
  steps.forEach((step, i) => {
    // 亮度从 8% 到 95%，中段（80 档）落在 ~46%，作为浅色主题的主品牌色
    const l = 8 + (i / (steps.length - 1)) * 87;
    // 两端降低饱和度，避免过艳或发灰
    const s = sat * (i < 3 ? 0.75 : i > 12 ? 0.8 : 1);
    ramp[step] = hsl(hue, s, l);
  });
  return ramp as BrandVariants;
}

const FONT_BASE =
  '"Segoe UI Variable Text", "Segoe UI", "Microsoft YaHei UI", "PingFang SC", "Noto Sans SC", system-ui, sans-serif';

/** 强调色预设（色相、饱和度）；色板上显示的是 80 档的颜色 */
export const ACCENT_PRESETS: { name: string; hue: number; sat: number }[] = [
  { name: "天蓝", hue: 205, sat: 88 },
  { name: "青绿", hue: 172, sat: 70 },
  { name: "樱粉", hue: 340, sat: 78 },
  { name: "堇紫", hue: 262, sat: 68 },
  { name: "琥珀", hue: 32, sat: 90 },
  { name: "竹青", hue: 142, sat: 55 },
];

/** #RRGGBB → 色相与饱和度 */
export function hexToHueSat(hex: string): { hue: number; sat: number } {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return { hue: 205, sat: 88 };
  const n = parseInt(m[1], 16);
  const r = ((n >> 16) & 255) / 255;
  const g = ((n >> 8) & 255) / 255;
  const b = (n & 255) / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  const d = max - min;
  if (d === 0) return { hue: 0, sat: 0 };
  const s = d / (1 - Math.abs(2 * l - 1));
  let h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  h = Math.round(h * 60);
  if (h < 0) h += 360;
  // 饱和度太低的颜色做品牌色会发灰，下限 35
  return { hue: h, sat: Math.max(35, Math.min(95, Math.round(s * 100))) };
}

export function accentHueSat(dir: Direction, accent: string | null) {
  return accent ? hexToHueSat(accent) : dir.brand;
}

export function buildTheme(dir: Direction, mode: ColorMode, accent: string | null = null): Theme {
  const a = accentHueSat(dir, accent);
  const ramp = brandRamp(a.hue, a.sat);
  const base = mode === "light" ? createLightTheme(ramp) : createDarkTheme(ramp);
  const s = dir.surfaces[mode];
  const theme: Theme = {
    ...base,
    fontFamilyBase: FONT_BASE,
    borderRadiusSmall: `${dir.radius.s}px`,
    borderRadiusMedium: `${dir.radius.m}px`,
    borderRadiusLarge: `${dir.radius.l}px`,
    borderRadiusXLarge: `${dir.radius.xl}px`,
    colorNeutralBackground1: s.card,
    colorNeutralBackground1Hover: s.cardHover,
    colorNeutralBackground2: s.canvas,
    colorNeutralBackground3: s.app,
    colorNeutralStroke2: s.stroke,
  };
  if (mode === "dark") {
    // 深色下让品牌色更亮一些，保证文字对比度
    theme.colorBrandForeground1 = ramp[120];
    theme.colorBrandForegroundLink = ramp[120];
  }
  return theme;
}

/** Fluent 主题以外的扩展变量，挂在根节点上 */
export function extraVars(dir: Direction, mode: ColorMode, accent: string | null = null): Record<string, string> {
  const s = dir.surfaces[mode];
  const a = accentHueSat(dir, accent);
  const ramp = brandRamp(a.hue, a.sat);
  return {
    "--b23-app": s.app,
    "--b23-canvas": s.canvas,
    "--b23-card": s.card,
    "--b23-card-hover": s.cardHover,
    "--b23-nav": s.nav,
    "--b23-stroke": s.stroke,
    "--b23-shadow": dir.shadow[mode],
    "--b23-accent2": dir.accent2,
    "--b23-brand": mode === "light" ? ramp[80] : ramp[110],
    "--b23-brand-soft": mode === "light" ? ramp[150] : ramp[30],
    "--b23-brand-softer": mode === "light" ? ramp[160] : ramp[20],
    "--b23-r-s": `${dir.radius.s}px`,
    "--b23-r-m": `${dir.radius.m}px`,
    "--b23-r-l": `${dir.radius.l}px`,
    "--b23-r-xl": `${dir.radius.xl}px`,
  };
}

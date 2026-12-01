/**
 * 三套视觉方向（demo 阶段供维护者挑选，选定后只保留一套深化）。
 *
 * 每套方向 = Fluent 品牌色色阶（BrandVariants）+ 对 Fluent 主题 token 的少量覆盖
 * + 几个 Fluent 没有的扩展变量（`--b23-*`，例如应用背景、导航栏背景、卡片圆角）。
 * 明暗两版由同一套参数生成。
 */
import {
  createDarkTheme,
  createLightTheme,
  type BrandVariants,
  type Theme,
} from "@fluentui/react-components";

export type DirectionId = "fluent" | "soda" | "cinema";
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
  /** 导航栏样式：rail = 图标在上文字在下的窄栏；pill = 带文字的胶囊列表 */
  nav: "rail" | "pill";
  /** 背景色调（light / dark） */
  surfaces: Record<ColorMode, SurfaceSet>;
  /** 卡片阴影 */
  shadow: Record<ColorMode, string>;
  /** 封面卡片标题是否叠在封面上（放映厅风格） */
  overlayTitles: boolean;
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
    nav: "rail",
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
    overlayTitles: false,
  },
  {
    id: "soda",
    name: "樱桃汽水",
    tagline: "暖调粉蓝：樱粉为主、天蓝点缀，大圆角与柔和彩色阴影，更活泼",
    brand: { hue: 340, sat: 78 },
    accent2: "#2BA3F0",
    radius: { s: 6, m: 10, l: 14, xl: 20 },
    nav: "pill",
    surfaces: {
      light: {
        app: "#FBEFF3",
        canvas: "#FFF8FA",
        card: "#FFFFFF",
        cardHover: "#FFF2F6",
        nav: "rgba(251,239,243,0.9)",
        stroke: "#F3DCE4",
      },
      dark: {
        app: "#1F1A1D",
        canvas: "#251F23",
        card: "#2F282C",
        cardHover: "#382F34",
        nav: "rgba(31,26,29,0.9)",
        stroke: "#41363C",
      },
    },
    shadow: {
      light: "0 2px 6px rgba(232,87,138,.10), 0 8px 24px rgba(232,87,138,.08)",
      dark: "0 2px 8px rgba(0,0,0,.45)",
    },
    overlayTitles: false,
  },
  {
    id: "cinema",
    name: "放映厅",
    tagline: "沉浸媒体中心：深色优先、海报墙为主角，青绿强调，标题叠在封面上",
    brand: { hue: 172, sat: 70 },
    accent2: "#F5A524",
    radius: { s: 4, m: 8, l: 10, xl: 14 },
    nav: "rail",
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
    overlayTitles: true,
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

export function buildTheme(dir: Direction, mode: ColorMode): Theme {
  const ramp = brandRamp(dir.brand.hue, dir.brand.sat);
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
export function extraVars(dir: Direction, mode: ColorMode): Record<string, string> {
  const s = dir.surfaces[mode];
  const ramp = brandRamp(dir.brand.hue, dir.brand.sat);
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

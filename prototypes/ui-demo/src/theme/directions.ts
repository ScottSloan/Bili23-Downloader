/**
 * 主题风格（【已定·2026-12-01】"晴空""放映厅""简约"三套，用户可在设置中切换；初稿的"樱桃汽水"已并入晴空）。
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

export type DirectionId = "fluent" | "cinema" | "minimal";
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
  /** 默认导航栏：expanded = 带文字的展开式（可在设置中改） / rail = 图标在上文字在下的窄栏 */
  nav: "expanded" | "rail";
  /** 表面是否随强调色轻微染色（晴空：是，明亮通透；放映厅、简约：否） */
  tint: boolean;
  /** 窗口布局：titlebar = 顶部整条标题栏 + 下方导航与内容（Windows 风格）；sidebar = 侧栏贯通到窗口顶部（macOS 风格） */
  layout: "titlebar" | "sidebar";
  /** 默认卡片样式（卡片样式设为"跟随主题风格"时使用） */
  card: CardStyle;
  /** "标题在封面下方"时卡片不画底框与阴影，只有封面和文字（简约） */
  flatCards: boolean;
  /** 导航选中项是否带品牌色指示条（简约只用中性灰底） */
  navIndicator: boolean;
  /** 背景色调（light / dark）；tint 为 true 时只作为兜底，实际按强调色色相生成 */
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
    tagline: "明亮通透：带文字的展开式导航，表面随强调色轻轻染色，柔和的彩色阴影与较大圆角",
    brand: { hue: 205, sat: 88 },
    accent2: "#7A5AF8",
    radius: { s: 6, m: 10, l: 14, xl: 20 },
    nav: "expanded",
    tint: true,
    layout: "titlebar",
    card: "overlay",
    flatCards: false,
    navIndicator: true,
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
    tagline: "沉浸媒体中心：深色优先、窄栏导航把空间让给海报，中性深色表面，对比更强",
    brand: { hue: 172, sat: 70 },
    accent2: "#F5A524",
    radius: { s: 4, m: 8, l: 10, xl: 14 },
    nav: "rail",
    tint: false,
    layout: "titlebar",
    card: "overlay",
    flatCards: false,
    navIndicator: true,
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
  {
    id: "minimal",
    name: "简约",
    tagline: "macOS 式的简洁窗口：侧栏贯通到顶部，白色内容区，封面卡片没有底框，强调色只作点缀",
    brand: { hue: 211, sat: 100 },
    accent2: "#FF9F0A",
    radius: { s: 6, m: 8, l: 10, xl: 12 },
    nav: "expanded",
    tint: false,
    layout: "sidebar",
    card: "below",
    flatCards: true,
    navIndicator: false,
    surfaces: {
      light: {
        app: "#ECECEF",
        canvas: "#FFFFFF",
        card: "#FFFFFF",
        cardHover: "#F5F5F7",
        nav: "#ECECEF",
        stroke: "#E2E2E6",
      },
      dark: {
        app: "#2A2A2D",
        canvas: "#1E1E20",
        card: "#262628",
        cardHover: "#2E2E31",
        nav: "#2A2A2D",
        stroke: "#38383C",
      },
    },
    shadow: {
      light: "0 1px 3px rgba(0,0,0,.14)",
      dark: "0 1px 3px rgba(0,0,0,.55)",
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

/** 表面色：tint 风格按强调色色相生成（借鉴"樱桃汽水"初稿的暖调表面，推广到任意强调色），否则用固定的中性色 */
export function surfacesFor(dir: Direction, mode: ColorMode, hue: number): SurfaceSet {
  if (!dir.tint) return dir.surfaces[mode];
  return mode === "light"
    ? {
        app: hsl(hue, 60, 96),
        canvas: hsl(hue, 90, 98.6),
        card: "#FFFFFF",
        cardHover: hsl(hue, 90, 97.4),
        nav: hsl(hue, 60, 96),
        stroke: hsl(hue, 50, 91),
      }
    : {
        app: hsl(hue, 9, 11),
        canvas: hsl(hue, 9, 13),
        card: hsl(hue, 8, 17),
        cardHover: hsl(hue, 8, 21),
        nav: hsl(hue, 9, 11),
        stroke: hsl(hue, 9, 24),
      };
}

export function shadowFor(dir: Direction, mode: ColorMode, hue: number): string {
  if (!dir.tint) return dir.shadow[mode];
  return mode === "light"
    ? `0 2px 6px hsla(${hue}, 70%, 50%, .10), 0 8px 24px hsla(${hue}, 70%, 50%, .08)`
    : "0 2px 8px rgba(0,0,0,.45)";
}

export function buildTheme(dir: Direction, mode: ColorMode, accent: string | null = null): Theme {
  const a = accentHueSat(dir, accent);
  const ramp = brandRamp(a.hue, a.sat);
  const base = mode === "light" ? createLightTheme(ramp) : createDarkTheme(ramp);
  const s = surfacesFor(dir, mode, a.hue);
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
  const a = accentHueSat(dir, accent);
  const s = surfacesFor(dir, mode, a.hue);
  const ramp = brandRamp(a.hue, a.sat);
  return {
    "--b23-app": s.app,
    "--b23-canvas": s.canvas,
    "--b23-card": s.card,
    "--b23-card-hover": s.cardHover,
    "--b23-nav": s.nav,
    "--b23-stroke": s.stroke,
    "--b23-shadow": shadowFor(dir, mode, a.hue),
    "--b23-accent2": dir.accent2,
    "--b23-brand": mode === "light" ? ramp[80] : ramp[110],
    "--b23-brand-soft": mode === "light" ? ramp[150] : ramp[30],
    "--b23-brand-softer": mode === "light" ? ramp[160] : ramp[20],
    // 封面占位（灰）与内嵌输入框底色（比所在表面深一层）
    "--b23-ph-bg": mode === "light" ? "#F1F2F4" : "#2A2D32",
    "--b23-ph-fg": mode === "light" ? "#D3D6DB" : "#454A52",
    "--b23-inset": mode === "light" ? "rgba(0,0,0,.055)" : "rgba(255,255,255,.07)",
    "--b23-inset-hover": mode === "light" ? "rgba(0,0,0,.08)" : "rgba(255,255,255,.1)",
    "--b23-r-s": `${dir.radius.s}px`,
    "--b23-r-m": `${dir.radius.m}px`,
    "--b23-r-l": `${dir.radius.l}px`,
    "--b23-r-xl": `${dir.radius.xl}px`,
  };
}

/**
 * 封面占位图：浅灰底 + 线条图标（明暗主题各一套灰度，延续 2.x 的灰色占位风格；图标是 demo 自绘的通用"播放框"，
 * 不使用任何品牌形象）。P5 中封面加载出来之前、或没有封面（例如课程）时显示它；
 * 真实封面由 core 封面缓存返回的本地路径提供（草案 01 §7）。
 */
import { memo } from "react";
import { makeStyles } from "@fluentui/react-components";

interface Props {
  /** 保留参数：P5 中用于取真实封面；占位图不再按 seed 着色 */
  seed?: number;
  /** 16:9（视频）或 3:4（海报） */
  ratio?: "video" | "poster";
  className?: string;
  style?: React.CSSProperties;
  dim?: boolean;
}

export const Cover = memo(function Cover({ ratio = "video", className, style, dim }: Props) {
  const w = ratio === "video" ? 320 : 240;
  const h = ratio === "video" ? 180 : 320;
  // 图标按短边的 28% 绘制，居中
  const s = Math.min(w, h) * 0.28;
  const x = (w - s * 1.25) / 2;
  const y = (h - s) / 2;
  return (
    <svg
      viewBox={`0 0 ${w} ${h}`}
      preserveAspectRatio="xMidYMid slice"
      className={className}
      style={{ display: "block", width: "100%", height: "100%", opacity: dim ? 0.55 : 1, ...style }}
      aria-hidden
    >
      <rect width={w} height={h} fill="var(--b23-ph-bg)" />
      <g fill="none" stroke="var(--b23-ph-fg)" strokeWidth={Math.max(3, s * 0.07)} strokeLinecap="round" strokeLinejoin="round">
        <rect x={x} y={y} width={s * 1.25} height={s} rx={s * 0.18} />
        <path d={`M${x + s * 0.52} ${y + s * 0.32} L${x + s * 0.82} ${y + s * 0.5} L${x + s * 0.52} ${y + s * 0.68} Z`} />
      </g>
    </svg>
  );
});

const usePillStyles = makeStyles({
  pill: {
    position: "absolute",
    padding: "0 6px",
    borderRadius: "999px",
    background: "rgba(0,0,0,.6)",
    color: "#fff",
    fontSize: "11px",
    lineHeight: "18px",
    fontVariantNumeric: "tabular-nums",
    whiteSpace: "nowrap",
  },
});

/** 压在封面角上的小胶囊（时长、序号、类型），高 18px；位置由 style 决定（top / right / bottom / left） */
export function CoverPill({ style, children }: { style: React.CSSProperties; children: React.ReactNode }) {
  const s = usePillStyles();
  return (
    <span className={s.pill} style={style}>
      {children}
    </span>
  );
}

/**
 * 封面：真实封面经宿主的 `cover://` 协议由 core 下载并缓存（core/cover.ts）；加载出来之前、加载失败或没有封面
 * （例如课程）时显示占位图：浅灰底 + 线条图标（明暗主题各一套灰度，延续 2.x 的灰色占位风格，不使用任何品牌形象）。
 */
import { memo, useState } from "react";
import { makeStyles } from "@fluentui/react-components";
import { coverUrl } from "../core/cover";
import type { SizeClass } from "../core/types.gen";

interface Props {
  /** B 站图床上的封面地址；没有时只显示占位图 */
  url?: string | null;
  /** 缩略图尺寸（列表用 small，卡片用 medium） */
  size?: SizeClass;
  /** 16:9（视频）或 3:4（海报） */
  ratio?: "video" | "poster";
  className?: string;
  style?: React.CSSProperties;
  dim?: boolean;
}

const usePlaceholderStyles = makeStyles({
  wrap: { position: "relative", width: "100%", height: "100%", overflow: "hidden" },
  img: {
    position: "absolute",
    inset: 0,
    width: "100%",
    height: "100%",
    objectFit: "cover",
    transitionProperty: "opacity",
    transitionDuration: "180ms",
  },
});

export const Cover = memo(function Cover({ url, size = "medium", ratio = "video", className, style, dim }: Props) {
  const c = usePlaceholderStyles();
  const src = coverUrl(url, size);
  // 记住加载成功的地址：虚拟列表复用元素换了地址时，新图加载完之前先显示占位图
  const [loaded, setLoaded] = useState<string | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const showImg = src && failed !== src;
  return (
    <div className={className} style={{ ...WRAP, opacity: dim ? 0.55 : 1, ...style }} aria-hidden>
      <div className={c.wrap}>
        <Placeholder ratio={ratio} />
        {showImg && (
          <img
            key={src}
            className={c.img}
            src={src}
            alt=""
            loading="lazy"
            decoding="async"
            draggable={false}
            style={{ opacity: loaded === src ? 1 : 0 }}
            onLoad={() => setLoaded(src)}
            onError={() => setFailed(src)}
          />
        )}
      </div>
    </div>
  );
});

const WRAP: React.CSSProperties = { display: "block", width: "100%", height: "100%" };

function Placeholder({ ratio }: { ratio: "video" | "poster" }) {
  const w = ratio === "video" ? 320 : 240;
  const h = ratio === "video" ? 180 : 320;
  // 图标按短边的 28% 绘制，居中
  const s = Math.min(w, h) * 0.28;
  const x = (w - s * 1.25) / 2;
  const y = (h - s) / 2;
  return (
    <svg viewBox={`0 0 ${w} ${h}`} preserveAspectRatio="xMidYMid slice" style={{ display: "block", width: "100%", height: "100%" }}>
      <rect width={w} height={h} fill="var(--b23-ph-bg)" />
      <g fill="none" stroke="var(--b23-ph-fg)" strokeWidth={Math.max(3, s * 0.07)} strokeLinecap="round" strokeLinejoin="round">
        <rect x={x} y={y} width={s * 1.25} height={s} rx={s * 0.18} />
        <path d={`M${x + s * 0.52} ${y + s * 0.32} L${x + s * 0.82} ${y + s * 0.5} L${x + s * 0.52} ${y + s * 0.68} Z`} />
      </g>
    </svg>
  );
}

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

/**
 * 封面：真实封面经宿主的 `cover://` 协议由 core 下载并缓存（core/cover.ts）；加载出来之前、加载失败或没有封面
 * （例如课程）时显示占位图：浅灰底 + 线条图标（明暗主题各一套灰度，延续 2.x 的灰色占位风格，不使用任何品牌形象）。
 */
import { memo, useState } from "react";
import { makeStyles, mergeClasses } from "@fluentui/react-components";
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

// 占位图标：带圆角的方框加播放三角。用 CSS 遮罩画而不是内联 SVG：长列表滚动时每张封面少建好几个节点
const ICON = `url("data:image/svg+xml,${encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="-4 -4 71 58.4" fill="none" stroke="#000" stroke-width="3.5" stroke-linecap="round" stroke-linejoin="round"><rect width="63" height="50.4" rx="9"/><path d="M26.2 16.1 41.3 25.2 26.2 34.3Z"/></svg>',
)}")`;

const usePlaceholderStyles = makeStyles({
  wrap: {
    position: "relative",
    width: "100%",
    height: "100%",
    overflow: "hidden",
    background: "var(--b23-ph-bg)",
    "::before": {
      content: '""',
      position: "absolute",
      top: "50%",
      left: "50%",
      width: "22%",
      aspectRatio: "71 / 58.4",
      transform: "translate(-50%, -50%)",
      background: "var(--b23-ph-fg)",
      maskImage: ICON,
      maskSize: "100% 100%",
    },
  },
  poster: { "::before": { width: "39%" } },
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
      <div className={mergeClasses(c.wrap, ratio === "poster" && c.poster)}>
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

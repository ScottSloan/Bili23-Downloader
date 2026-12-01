/**
 * 本地生成的占位封面：按 seed 生成渐变与几何图形，不引用任何外部图片。
 * P5 中替换为 core 封面缓存返回的本地路径（草案 01 §7）。
 */
import { memo, useId } from "react";

interface Props {
  seed: number;
  /** 16:9（视频）或 3:4（海报） */
  ratio?: "video" | "poster" | "square";
  label?: string;
  className?: string;
  style?: React.CSSProperties;
  dim?: boolean;
}

function hues(seed: number) {
  // 相邻色相（相差 18°～48°），避免互补色混出浑浊的中间色
  const h1 = (seed * 47) % 360;
  const h2 = (h1 + 18 + (seed % 31)) % 360;
  return [h1, h2];
}

export const Cover = memo(function Cover({ seed, ratio = "video", label, className, style, dim }: Props) {
  const id = useId();
  const [h1, h2] = hues(seed);
  const w = ratio === "video" ? 320 : ratio === "poster" ? 240 : 200;
  const h = ratio === "video" ? 180 : ratio === "poster" ? 320 : 200;
  const shape = seed % 3;
  return (
    <svg
      viewBox={`0 0 ${w} ${h}`}
      preserveAspectRatio="xMidYMid slice"
      className={className}
      style={{ display: "block", width: "100%", height: "100%", filter: dim ? "grayscale(.85) opacity(.55)" : undefined, ...style }}
      aria-hidden
    >
      <defs>
        <linearGradient id={`${id}g`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor={`hsl(${h1} 72% 68%)`} />
          <stop offset="1" stopColor={`hsl(${h2} 58% 42%)`} />
        </linearGradient>
        <radialGradient id={`${id}r`} cx="0.75" cy="0.2" r="0.7">
          <stop offset="0" stopColor="#fff" stopOpacity=".45" />
          <stop offset="1" stopColor="#fff" stopOpacity="0" />
        </radialGradient>
      </defs>
      <rect width={w} height={h} fill={`url(#${id}g)`} />
      <rect width={w} height={h} fill={`url(#${id}r)`} />
      {shape === 0 && (
        <>
          <circle cx={w * 0.22} cy={h * 0.78} r={h * 0.42} fill="#fff" opacity=".12" />
          <circle cx={w * 0.82} cy={h * 0.95} r={h * 0.3} fill="#000" opacity=".1" />
        </>
      )}
      {shape === 1 && (
        <path
          d={`M0 ${h * 0.7} C ${w * 0.3} ${h * 0.5}, ${w * 0.6} ${h * 0.95}, ${w} ${h * 0.65} L ${w} ${h} L 0 ${h} Z`}
          fill="#000"
          opacity=".14"
        />
      )}
      {shape === 2 && (
        <g opacity=".16" fill="#fff">
          {[0, 1, 2, 3].map((i) => (
            <rect key={i} x={w * (0.1 + i * 0.22)} y={h * (0.55 - i * 0.08)} width={w * 0.12} height={h} rx="6" />
          ))}
        </g>
      )}
      {label && (
        <text
          x={w / 2}
          y={h / 2}
          textAnchor="middle"
          dominantBaseline="middle"
          fill="#fff"
          opacity=".85"
          fontSize={ratio === "video" ? 26 : 30}
          fontWeight={600}
          fontFamily="system-ui, sans-serif"
        >
          {label}
        </text>
      )}
    </svg>
  );
});

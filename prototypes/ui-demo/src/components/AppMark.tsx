/** 应用标志的占位图形（demo 自绘；正式图标在 P5 由维护者提供） */
export function AppMark({ size = 24 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 32 32" style={{ flexShrink: 0 }} aria-hidden>
      <defs>
        <linearGradient id="b23mark" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="var(--b23-brand)" />
          <stop offset="1" stopColor="var(--b23-accent2)" />
        </linearGradient>
      </defs>
      <rect x="2" y="2" width="28" height="28" rx="8" fill="url(#b23mark)" />
      <path d="M16 8v11m0 0-4.5-4.5M16 19l4.5-4.5M10 23.5h12" stroke="#fff" strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round" fill="none" />
    </svg>
  );
}

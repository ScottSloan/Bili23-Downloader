/** 应用标志，与 `src-tauri/icons/icon.svg` 是同一个图形（改图形时两处一起改，再用 `pnpm tauri icon` 重新生成各尺寸） */
export function AppMark({ size = 24 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 64 64" style={{ flexShrink: 0 }} aria-hidden>
      <rect width="64" height="64" rx="15" fill="#0F7FD6" />
      <g fill="none" stroke="#fff" strokeWidth="7" strokeLinecap="round">
        <line x1="17" y1="11" x2="17" y2="37" />
        <circle cx="32" cy="37" r="15" />
      </g>
      <polygon points="26,34 38,34 32,41" fill="#FFC233" stroke="#FFC233" strokeWidth="4" strokeLinejoin="round" />
    </svg>
  );
}

/** 应用标志，与 `src-tauri/icons/icon.svg`、`index.html` 的网页图标是同一个图形（改图形时三处一起改，再用 `pnpm tauri icon` 重新生成各尺寸） */
export function AppMark({ size = 24 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 64 64" style={{ flexShrink: 0 }} aria-hidden>
      <path d="M16.5 8l9 9M47.5 8l-9 9" fill="none" stroke="#00A1D6" strokeWidth="6" strokeLinecap="round" />
      <path
        d="M18.5 14h27A15.5 15.5 0 0 1 61 29.5v14A15.5 15.5 0 0 1 45.5 59h-27A15.5 15.5 0 0 1 3 43.5v-14A15.5 15.5 0 0 1 18.5 14ZM15.5 31.5v10a3 3 0 0 0 6 0v-10a3 3 0 0 0-6 0ZM43.38 27.38l-7 7a3 3 0 0 0 0 4.24l7 7a3 3 0 0 0 4.24-4.24L42.74 36.5l4.88-4.88a3 3 0 0 0-4.24-4.24Z"
        fill="#00A1D6"
        fillRule="evenodd"
      />
    </svg>
  );
}

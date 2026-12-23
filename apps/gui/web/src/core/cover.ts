/**
 * 封面地址：经宿主的 `cover://` 协议由 core 下载并缓存（apps/gui/src-tauri/src/protocol.rs）。
 * Windows 上 WebView2 访问自定义协议的实际地址是 `http://<协议>.localhost/…`（与 Tauri 的 convertFileSrc 规则一致）。
 */
import type { SizeClass } from "./types.gen";

const isWindows = typeof navigator !== "undefined" && /Windows/i.test(navigator.userAgent);
const BASE = isWindows ? "http://cover.localhost" : "cover://localhost";

/** B 站图床地址 → 本地缩略图地址；没有封面时为 undefined。 */
export function coverUrl(url: string | null | undefined, size: SizeClass = "medium"): string | undefined {
  if (!url) return undefined;
  const normalized = url.startsWith("//") ? `https:${url}` : url.replace(/^http:\/\//, "https://");
  return `${BASE}/thumb?size=${size}&url=${encodeURIComponent(normalized)}`;
}

/** 收藏夹封面（未设置封面时 core 取第一个视频的封面）。 */
export function favoriteCoverUrl(mediaId: number, size: SizeClass = "medium"): string {
  return `${BASE}/favorite?size=${size}&id=${mediaId}`;
}

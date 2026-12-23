/**
 * 附加内容的格式代码（crates/store/src/config.rs `Extras` 与 crates/domain/src/task.rs `ExtrasOverride`）与界面上的名称。
 * 设置页（全局默认）与下载选项（这一次的覆盖）共用。
 */
export const DANMAKU_FORMATS = [
  ["ass", "ASS（可在播放器中显示）"],
  ["xml", "XML"],
  ["json", "JSON"],
] as const;
export const SUBTITLE_FORMATS = [["srt", "SRT"], ["ass", "ASS"], ["lrc", "LRC"], ["txt", "TXT"], ["json", "JSON"]] as const;
export const COVER_FORMATS = [["jpg", "JPG"], ["png", "PNG"], ["webp", "WebP"], ["avif", "AVIF"]] as const;

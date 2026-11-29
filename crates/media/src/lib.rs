//! 媒体处理（ADR-004）。P1 只有纯函数部分：弹幕、字幕、章节的格式转换与 FFmpeg 命令构造；
//! FFmpeg 的运行、看门狗、ffprobe、NFO 在 P3。

pub mod chapter;
pub mod danmaku;
pub mod ffmpeg;
pub mod json;
pub mod pyfmt;
pub mod subtitle;

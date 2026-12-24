//! 媒体处理（ADR-004）。P1 的纯函数部分：弹幕、字幕、章节的格式转换与 FFmpeg 命令构造；
//! P3 加入 FFmpeg 的定位、运行（进度、看门狗、取消）、ffprobe 与组件需求清单的核对。

pub mod chapter;
pub mod components;
pub mod danmaku;
pub mod danmaku_ass;
pub mod ffmpeg;
pub mod json;
pub mod locate;
pub mod media_info;
pub mod metadata;
pub mod probe;
pub mod pyfmt;
pub mod runner;
pub mod spawn;
pub mod subtitle;

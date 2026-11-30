//! Source 抽象（ADR-004 §2；R3 §6.4）。
//!
//! 一个任务的数据从哪里来。P3 只实现 [`SourceSpec::Http`]：有限长度、可 Range、可续传的 HTTP 文件（点播的
//! DASH 音视频、FLV 分段、MP4、m4a）。直播流在 3.0 之后实现，下表是为它预留的扩展点，**不是 P3 的实现要求**：
//!
//! | R3 §6.4 | 预留方式 |
//! |---|---|
//! | L1 无限长流 | [`SourceCaps::length_known`] / [`SourceCaps::resumable`] 为 `false` 时，进度改报"已录字节 / 时长 / 码率"，暂停 = 结束当前分段 |
//! | L2 两种拉取形态（HTTP-FLV、HLS） | 新增 `SourceSpec::Live { pull: LivePull::Flv \| Hls }`，对上层都输出有序的数据块 |
//! | L3 地址重新解析 | 回退链的 [`crate::fallback::StreamResolver`] 已经是"解析器"而不是固定 URL；直播复用同一接口 |
//! | L4 断线重连 | 读停滞复用下载客户端的读超时；直播另设停滞阈值与指数退避上限 |
//! | L5 分段切换 | 直播的 Sink 负责切段与 `.part` → 原子改名；点播没有分段 |
//! | L6 实时封装 | 后处理阶段的 trait（第 B6 批）允许按段调用 |
//! | L7 Sink 与背压 | [`crate::fetch`] 的写盘已经与网络读取解耦（缓冲后写），直播改为有界通道 |
//! | L8 取消与收尾 | 全部接受 `CancellationToken`，取消后先落盘续传状态再返回 |
//! | L9 调度隔离 | 调度器（第 B6 批）按 [`SourceCaps::live`] 分开计数，直播不受全局限速 |
//! | L10 持久化 | `tasks.db` 以后用新的迁移追加"录制会话 / 分段"表 |
//! | L11 事件 | 事件种类只增不改（ADR-006） |
//! | L12～L14 | 监测器、附属弹幕源、资源守卫放在 P7 的调度器中 |

use crate::fetch::FileSpec;

/// 数据来源的能力。
#[allow(clippy::struct_excessive_bools)] // 四个互相独立的能力开关
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceCaps {
    /// 总长度是否已知
    pub length_known: bool,
    /// 是否支持按区间读取（分片并发）
    pub seekable: bool,
    /// 中断后能否从断点继续
    pub resumable: bool,
    /// 是否是直播（不受点播限速与并发名额约束）
    pub live: bool,
}

/// 一个任务的数据来源。
#[derive(Debug, Clone)]
pub enum SourceSpec {
    /// 有限长度的 HTTP 文件（每一路流一个文件）
    Http {
        /// 各路流
        files: Vec<FileSpec>,
    },
}

impl SourceSpec {
    /// 能力。
    pub fn caps(&self) -> SourceCaps {
        match self {
            Self::Http { .. } => SourceCaps {
                length_known: true,
                seekable: true,
                resumable: true,
                live: false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_caps() {
        let caps = SourceSpec::Http { files: vec![] }.caps();
        assert!(caps.length_known && caps.seekable && caps.resumable && !caps.live);
    }
}

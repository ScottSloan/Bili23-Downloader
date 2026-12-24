//! 平台能力的端口（P3 清单 Q1：library 不依赖 `bili23-platform`，由 `bili23-app` 注入实现）。
//!
//! 这样"移动盘拔出 → 无法访问"之类的情况也能用假实现做确定性测试。所有方法都是阻塞的，
//! 调用方放在阻塞线程池中执行。

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use bili23_domain::{CoreError, MediaInfo};
use serde::{Deserialize, Serialize};

/// 卷的标识（草案 03 §5.2）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeId {
    /// 稳定的标识：Windows 卷 GUID 或序列号、macOS 卷标识、Linux 文件系统 UUID 或设备号、网络共享的 UNC
    pub id: String,
    /// 挂载位置（盘符、`/Volumes/<名称>`、挂载点）
    pub mount: String,
}

/// 卷识别。
pub trait VolumeProbe: Send + Sync {
    /// `path` 所在的卷。`path` 本身可以不存在：实现应从最近一个存在的上级目录判断；
    /// 一直到根都不存在（例如盘符已经消失）时返回 `None`。
    fn volume_of(&self, path: &Path) -> Option<VolumeId>;

    /// 当前接入的本地卷，用来找换了盘符的那块盘。
    fn mounted(&self) -> Vec<VolumeId> {
        Vec::new()
    }
}

/// [`MediaProbe::inspect`] 的返回值。
pub type Probing = Pin<Box<dyn Future<Output = Result<MediaInfo, CoreError>> + Send>>;

/// 读媒体信息（ffprobe）。程序的位置随配置变化，所以不放在 [`crate::Ports`] 里，由每次调用传入。
/// 与其他端口不同，这一个是异步的。
pub trait MediaProbe: Send + Sync {
    /// 读一个文件；文件在、但内容读不了时返回标为 `damaged` 的结果。
    fn inspect(&self, path: PathBuf) -> Probing;
}

/// 回收站（W8-2）。
pub trait Trash: Send + Sync {
    /// 把文件移入回收站。不支持回收站时返回 `IO_TRASH_UNSUPPORTED`，**不得**自动改为永久删除。
    ///
    /// # Errors
    ///
    /// 文件不存在（`IO_NOT_FOUND`）、不支持回收站（`IO_TRASH_UNSUPPORTED`）等。
    fn trash(&self, path: &Path) -> Result<(), CoreError>;
}

/// 在系统文件管理器中显示。
pub trait Reveal: Send + Sync {
    /// 打开文件所在的目录并选中它。
    ///
    /// # Errors
    ///
    /// 启动文件管理器失败。
    fn reveal_file(&self, path: &Path) -> Result<(), CoreError>;

    /// 打开目录。
    ///
    /// # Errors
    ///
    /// 启动文件管理器失败。
    fn open_dir(&self, path: &Path) -> Result<(), CoreError>;
}

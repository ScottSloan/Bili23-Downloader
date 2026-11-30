//! 回收站（W8-2，草案 03 §8）。用 `trash` crate：Windows 回收站、macOS 废纸篓、Linux freedesktop Trash 规范
//! （含挂载点上的 `.Trash-$uid`）。
//!
//! 不支持回收站的位置（多数网络盘、没有 `.Trash` 权限的挂载点）返回 `IO_TRASH_UNSUPPORTED`，
//! 由调用方提示"改为永久删除 / 取消"，**这里绝不自动降级为永久删除**。

use std::path::Path;

use bili23_domain::{CoreError, ErrorCode};

/// 把文件或目录移入回收站。
///
/// # Errors
///
/// 不存在（`IO_NOT_FOUND`）；其他失败一律为 `IO_TRASH_UNSUPPORTED`（`dev_message` 中是原因）。
pub fn trash(path: &Path) -> Result<(), CoreError> {
    if path.symlink_metadata().is_err() {
        return Err(CoreError::new(ErrorCode::IoNotFound, "path does not exist")
            .with("path", path.to_string_lossy().into_owned()));
    }
    #[allow(unused_mut)] // 只有 macOS 需要改删除方式
    let mut ctx = ::trash::TrashContext::default();
    #[cfg(target_os = "macos")]
    {
        use ::trash::macos::{DeleteMethod, TrashContextExtMacos};
        // 默认经 Finder（AppleScript），需要自动化权限、无界面环境下会卡住；NSFileManager 不需要
        ctx.set_delete_method(DeleteMethod::NsFileManager);
    }
    ctx.delete(path).map_err(|e| {
        CoreError::new(ErrorCode::IoTrashUnsupported, e.to_string())
            .with("path", path.to_string_lossy().into_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_path_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let e = trash(&dir.path().join("nope")).unwrap_err();
        assert_eq!(e.code, ErrorCode::IoNotFound);
    }

    /// 真的移入回收站：只在 `BILI23_REAL_FS=1` 时运行（发布前的 `cargo xtask pre-release`，或本机手动），
    /// 避免在开发机上平白多出回收站条目。Linux 上请把 `XDG_DATA_HOME` 指到与临时目录同一个文件系统。
    #[test]
    fn real_trash_when_enabled() {
        if std::env::var_os("BILI23_REAL_FS").is_none() {
            return;
        }
        let base =
            std::env::var_os("BILI23_REAL_FS_DIR").map_or_else(std::env::temp_dir, Into::into);
        let dir = tempfile::tempdir_in(base).unwrap();
        let f = dir.path().join("bili23-trash-test.txt");
        std::fs::write(&f, b"x").unwrap();
        trash(&f).unwrap();
        assert!(!f.exists());
    }
}

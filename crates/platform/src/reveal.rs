//! 在系统文件管理器中显示文件（"打开文件位置"，#507；草案 03 §8 第 5 条）。
//!
//! | 平台 | 选中文件 | 打开目录 |
//! |---|---|---|
//! | Windows | `SHOpenFolderAndSelectItems`；失败时 `explorer /select,"<路径>"` | `explorer "<目录>"` |
//! | macOS | `open -R <路径>` | `open <目录>` |
//! | Linux | `DBus` `org.freedesktop.FileManager1.ShowItems`（经 `dbus-send`）；失败时 `xdg-open <所在目录>` | `xdg-open <目录>` |
//!
//! 只负责启动文件管理器，不等它退出（Windows 的 explorer 即使成功也返回非零）。
//!
//! Windows 上优先用 Shell 接口选中文件：有的系统（安全软件或系统策略）拒绝未签名程序以
//! `/select,` 参数启动 explorer（`CreateProcess` 返回 os error 5），而 Shell 接口不新建进程。
//! 选哪个文件、文件是否存在由媒体库决定。

use std::fmt::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use bili23_domain::{CoreError, ErrorCode};

fn spawn(mut cmd: Command) -> Result<(), CoreError> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| {
            CoreError::new(
                ErrorCode::IoOther,
                format!("failed to launch file manager: {e}"),
            )
        })
}

/// `file://` 地址（路径按字节做百分号编码，保留 `/` 与非保留字符）。
pub fn file_url(path: &Path) -> String {
    let s = path.to_string_lossy();
    let mut out = String::from("file://");
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(char::from(*b));
            }
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

/// 打开文件所在的目录并选中它。
///
/// # Errors
///
/// 启动文件管理器失败（`IO_OTHER`）。
pub fn reveal_file(path: &Path) -> Result<(), CoreError> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if win::select_in_explorer(path) {
            return Ok(());
        }
        let mut cmd = Command::new("explorer");
        // explorer 自己解析命令行：`/select,` 与带引号的路径之间不能有空格
        cmd.raw_arg(format!("/select,\"{}\"", path.display()));
        spawn(cmd)
    }
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("open");
        cmd.arg("-R").arg(path);
        spawn(cmd)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let shown = Command::new("dbus-send")
            .args([
                "--session",
                "--print-reply",
                "--dest=org.freedesktop.FileManager1",
                "--type=method_call",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1.ShowItems",
            ])
            .arg(format!("array:string:{}", file_url(path)))
            .arg("string:")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if shown {
            return Ok(());
        }
        open_dir(path.parent().unwrap_or(path))
    }
}

#[cfg(windows)]
mod win {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems};

    /// 用 `SHOpenFolderAndSelectItems` 打开所在目录并选中文件；失败时返回 false。
    /// 在单独的线程中进行：COM 需要单线程套间，不能占用调用方（异步运行时）的线程。
    pub(super) fn select_in_explorer(path: &Path) -> bool {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        std::thread::spawn(move || select(&wide))
            .join()
            .unwrap_or(false)
    }

    #[allow(unsafe_code)] // Shell 接口只有 C / COM 接口（ADR-004 §4：platform 中的 FFI 逐处豁免）
    fn select(wide: &[u16]) -> bool {
        // SAFETY：wide 以 0 结尾；pidl 由 ILCreateFromPathW 分配、用后 ILFree；
        // CoInitializeEx 成功（含 S_FALSE）时才配对 CoUninitialize，都在本线程内。
        unsafe {
            let init = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let pidl = ILCreateFromPathW(wide.as_ptr());
            let ok =
                !pidl.is_null() && SHOpenFolderAndSelectItems(pidl, 0, std::ptr::null(), 0) >= 0;
            if !pidl.is_null() {
                ILFree(pidl);
            }
            if init >= 0 {
                CoUninitialize();
            }
            ok
        }
    }
}

/// 打开目录。
///
/// # Errors
///
/// 启动文件管理器失败（`IO_OTHER`）。
pub fn open_dir(path: &Path) -> Result<(), CoreError> {
    #[cfg(windows)]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let program = "xdg-open";
    let mut cmd = Command::new(program);
    cmd.arg(path);
    spawn(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_encoding() {
        assert_eq!(
            file_url(Path::new("/home/a b/视频#1.mp4")),
            "file:///home/a%20b/%E8%A7%86%E9%A2%91%231.mp4"
        );
        assert_eq!(file_url(Path::new("/x/y-z_1.~")), "file:///x/y-z_1.~");
    }

    #[test]
    fn spawn_failure_is_reported() {
        let e = spawn(Command::new("definitely-not-a-real-program-bili23")).unwrap_err();
        assert_eq!(e.code, ErrorCode::IoOther);
    }
}

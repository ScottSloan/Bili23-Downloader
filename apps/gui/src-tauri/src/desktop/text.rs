//! 宿主自己显示的文案：托盘菜单与系统通知。集中在这里，翻译时按 `App::language()` 选择。

pub const TRAY_TOOLTIP: &str = "Bili23 Downloader";
pub const TRAY_SHOW: &str = "显示主窗口";
pub const TRAY_EXIT: &str = "退出";

/// 一条系统通知：标题与内容。
pub type Notice = (String, String);

/// 队列跑空，全部成功。
pub fn all_done(done: usize) -> Notice {
    ("下载已完成".into(), format!("完成了 {done} 个任务"))
}

/// 队列跑空，部分失败。
pub fn some_failed(done: usize, failed: usize) -> Notice {
    (
        "下载已结束".into(),
        format!("完成了 {done} 个任务，{failed} 个失败"),
    )
}

/// 任务失败。
pub fn failed(n: usize) -> Notice {
    (
        "下载失败".into(),
        format!("{n} 个任务下载失败，可以在下载页查看原因并重试"),
    )
}

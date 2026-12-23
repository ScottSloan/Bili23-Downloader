//! 宿主自己显示的文案：托盘菜单与系统通知。窗口隐藏在托盘时页面不一定在运行，所以译文放在这里，不经过前端。

use bili23_domain::Lang;

pub const TRAY_TOOLTIP: &str = "Bili23 Downloader";

/// 托盘菜单：显示主窗口。
pub fn tray_show(lang: Lang) -> &'static str {
    match lang {
        Lang::ZhCn => "显示主窗口",
        Lang::ZhTw => "顯示主視窗",
        Lang::EnUs => "Show window",
    }
}

/// 托盘菜单：退出。
pub fn tray_exit(lang: Lang) -> &'static str {
    match lang {
        Lang::ZhCn => "退出",
        Lang::ZhTw => "結束",
        Lang::EnUs => "Exit",
    }
}

/// 一条系统通知的内容。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// 队列跑空，全部成功
    AllDone { done: usize },
    /// 队列跑空，部分失败
    SomeFailed { done: usize, failed: usize },
    /// 任务失败
    Failed { failed: usize },
}

impl Notice {
    /// 标题与内容。
    pub fn text(self, lang: Lang) -> (&'static str, String) {
        match (self, lang) {
            (Self::AllDone { done }, Lang::ZhCn) => ("下载已完成", format!("完成了 {done} 个任务")),
            (Self::AllDone { done }, Lang::ZhTw) => ("下載已完成", format!("完成了 {done} 個任務")),
            (Self::AllDone { done }, Lang::EnUs) => {
                ("Downloads finished", format!("Tasks completed: {done}"))
            }
            (Self::SomeFailed { done, failed }, Lang::ZhCn) => (
                "下载已结束",
                format!("完成了 {done} 个任务，{failed} 个失败"),
            ),
            (Self::SomeFailed { done, failed }, Lang::ZhTw) => (
                "下載已結束",
                format!("完成了 {done} 個任務，{failed} 個失敗"),
            ),
            (Self::SomeFailed { done, failed }, Lang::EnUs) => (
                "Downloads finished with errors",
                format!("Tasks completed: {done}, failed: {failed}"),
            ),
            (Self::Failed { failed }, Lang::ZhCn) => (
                "下载失败",
                format!("{failed} 个任务下载失败，可以在下载页查看原因并重试"),
            ),
            (Self::Failed { failed }, Lang::ZhTw) => (
                "下載失敗",
                format!("{failed} 個任務下載失敗，可以在下載頁查看原因並重試"),
            ),
            (Self::Failed { failed }, Lang::EnUs) => (
                "Download failed",
                format!("Tasks failed: {failed}. See the Downloads page for details and to retry."),
            ),
        }
    }
}

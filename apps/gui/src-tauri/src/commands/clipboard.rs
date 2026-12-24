//! 识别剪贴板中的链接（P5-32）。读系统剪贴板属于桌面交互，由宿主做；"哪些内容算链接"由 core 判断
//! （[`bili23_app::links::auto_link`]，只认强信号）。
//!
//! 只在用户打开了这个选项、并且窗口获得焦点时读一次，不在后台轮询。剪贴板的内容不交给前端、不写日志，
//! 宿主只记住它的散列，用来判断"和上次相比有没有变"。
//!
//! 写剪贴板一般由前端做；含令牌的内容不经过前端，用这里的 [`write_text`]。

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Mutex;

use bili23_app::links;
use tauri::State;

use super::CmdResult;
use crate::state::internal;

/// 已经看过的剪贴板内容（散列）。
#[derive(Debug, Default)]
pub struct ClipboardSeen(Mutex<Option<u64>>);

impl ClipboardSeen {
    /// 记下当前内容；与上次记下的不同时返回 `true`。
    fn update(&self, text: &str) -> bool {
        let mut h = DefaultHasher::new();
        text.hash(&mut h);
        let now = Some(h.finish());
        let mut seen = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        std::mem::replace(&mut *seen, now) != now
    }
}

/// 剪贴板中的文字；空的、不是文字、正被其他程序占用时为 `None`。
async fn read_text() -> CmdResult<Option<String>> {
    // 剪贴板被其他程序占用时 arboard 会等一会再试，不能放在主线程上
    tauri::async_runtime::spawn_blocking(|| match arboard::Clipboard::new() {
        Ok(mut c) => c.get_text().ok(),
        Err(e) => {
            tracing::debug!(error = %e, "clipboard unavailable");
            None
        }
    })
    .await
    .map_err(|e| internal(e.to_string()))
}

/// 写进剪贴板，并记为已看过。`secret` 为真时请系统不要留进剪贴板历史、不要同步到其他设备。
pub async fn write_text(seen: &ClipboardSeen, text: String, secret: bool) -> CmdResult<()> {
    seen.update(&text);
    tauri::async_runtime::spawn_blocking(move || set_text(text, secret))
        .await
        .map_err(|e| internal(e.to_string()))?
        .map_err(|e| internal(format!("clipboard unavailable: {e}")))
}

fn set_text(text: String, secret: bool) -> Result<(), arboard::Error> {
    #[cfg(target_os = "macos")]
    use arboard::SetExtApple as _;
    #[cfg(target_os = "linux")]
    use arboard::SetExtLinux as _;
    #[cfg(windows)]
    use arboard::SetExtWindows as _;

    let mut clipboard = arboard::Clipboard::new()?;
    let mut set = clipboard.set();
    if secret {
        set = set.exclude_from_history();
        #[cfg(windows)]
        {
            set = set.exclude_from_cloud();
        }
    }
    set.text(text)?;
    // X11 的剪贴板内容由写入的程序提供，释放之后就取不到了
    #[cfg(target_os = "linux")]
    {
        static OWNER: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);
        *OWNER
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(clipboard);
    }
    Ok(())
}

/// 剪贴板的内容变了、并且是要解析的链接时返回这条链接。同一份内容只返回一次。
#[tauri::command(rename_all = "snake_case")]
pub async fn clipboard_take_link(seen: State<'_, ClipboardSeen>) -> CmdResult<Option<String>> {
    Ok(read_text()
        .await?
        .filter(|t| seen.update(t))
        .and_then(|t| links::auto_link(&t)))
}

/// 把剪贴板当前的内容记为已看过：窗口失去焦点时调用，在本程序里复制的内容（标题、路径、链接）
/// 就不会在回到窗口时被当成新链接（2.x `ownsClipboard`）；打开这个选项时也调用一次。
#[tauri::command(rename_all = "snake_case")]
pub async fn clipboard_mark_seen(seen: State<'_, ClipboardSeen>) -> CmdResult<()> {
    if let Some(t) = read_text().await? {
        seen.update(&t);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::ClipboardSeen;

    #[test]
    fn same_content_is_reported_once() {
        let seen = ClipboardSeen::default();
        assert!(seen.update("a"));
        assert!(!seen.update("a"));
        assert!(seen.update("b"));
        assert!(seen.update("a"));
    }
}

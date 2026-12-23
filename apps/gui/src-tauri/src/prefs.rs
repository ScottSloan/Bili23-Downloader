//! 纯界面偏好（ADR-008 前端职责边界）：主题风格、明暗、强调色、列配置等由 GUI 自己持久化到数据目录下的
//! `ui.json`，不进 core 的配置（CLI 用不到它们）。内容由前端定义，宿主只负责原子地读写一个 JSON 对象。
//!
//! 例外是 [`WINDOW_KEY`]（窗口位置）：由宿主写入。前端保存的是它启动时读到的整份内容，所以保存时以文件里的为准。

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use bili23_domain::{CoreError, ErrorCode};
use serde::Serialize;
use serde_json::{Map, Value};

/// 文件名。
pub const FILE_NAME: &str = "ui.json";
/// 窗口位置的键，只由宿主写。
pub const WINDOW_KEY: &str = "window";

/// 前端保存与宿主保存都是"读出、修改、写回"，不能交错。
static WRITING: Mutex<()> = Mutex::new(());

/// `ui.json` 的位置。
pub fn path(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE_NAME)
}

/// 读取；文件不存在或内容不是 JSON 对象时返回 `None`（前端用默认值）。
pub fn load(file: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(file).ok()?;
    if let Ok(v @ Value::Object(_)) = serde_json::from_str::<Value>(&text) {
        Some(v)
    } else {
        tracing::warn!(path = %file.display(), "ui.json is not a JSON object, ignored");
        None
    }
}

/// 保存前端的偏好；宿主写的窗口位置保持文件里原来的值。
///
/// # Errors
///
/// 内容不是 JSON 对象（`ARG_INVALID`）；写盘失败（`IO_WRITE`）。
pub fn save(file: &Path, value: &Value) -> Result<(), CoreError> {
    let Value::Object(mut next) = value.clone() else {
        return Err(CoreError::new(
            ErrorCode::ArgInvalid,
            "ui prefs must be an object",
        ));
    };
    let _guard = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    next.remove(WINDOW_KEY);
    if let Some(w) = load(file).and_then(|mut old| old.get_mut(WINDOW_KEY).map(Value::take)) {
        next.insert(WINDOW_KEY.to_owned(), w);
    }
    write(file, &next)
}

/// 保存窗口位置，其余内容不变。
///
/// # Errors
///
/// 写盘失败（`IO_WRITE`）。
pub fn save_window(file: &Path, window: &impl Serialize) -> Result<(), CoreError> {
    let window = serde_json::to_value(window)
        .map_err(|e| CoreError::new(ErrorCode::Internal, e.to_string()))?;
    let _guard = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut all = match load(file) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    };
    all.insert(WINDOW_KEY.to_owned(), window);
    write(file, &all)
}

/// 先写临时文件再改名，避免写到一半时程序退出留下损坏的文件。
fn write(file: &Path, value: &Map<String, Value>) -> Result<(), CoreError> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| CoreError::new(ErrorCode::Internal, e.to_string()))?;
    let tmp = file.with_extension("json.tmp");
    let io = |e: std::io::Error| {
        CoreError::new(ErrorCode::IoOther, e.to_string()).with("path", file.display().to_string())
    };
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    std::fs::write(&tmp, text).map_err(io)?;
    std::fs::rename(&tmp, file).map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_rejects_non_objects() {
        let dir = std::env::temp_dir().join(format!("bili23-gui-prefs-{}", std::process::id()));
        let file = path(&dir);
        assert!(load(&file).is_none());
        let v = serde_json::json!({"direction": "cinema", "accent": null});
        save(&file, &v).unwrap();
        assert_eq!(load(&file), Some(v));
        assert_eq!(
            save(&file, &serde_json::json!([1])).unwrap_err().code,
            ErrorCode::ArgInvalid
        );
        // 窗口位置由宿主写：前端手里的旧值不会盖掉它
        let v = serde_json::json!({"direction": "cinema", "window": {"x": 1}});
        save(&file, &v).unwrap();
        assert_eq!(
            load(&file),
            Some(serde_json::json!({"direction": "cinema"}))
        );
        save_window(&file, &serde_json::json!({"x": 2})).unwrap();
        save(&file, &v).unwrap();
        assert_eq!(
            load(&file),
            Some(serde_json::json!({"direction": "cinema", "window": {"x": 2}}))
        );
        std::fs::write(&file, "[1,2]").unwrap();
        assert!(load(&file).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}

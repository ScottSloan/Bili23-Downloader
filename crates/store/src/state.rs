//! 运行状态文件（`data/state/*.json`）：设备与风控状态、解析会话（W6）。不是配置，用户不需要手改。
//!
//! 写入是原子的（临时文件 + 改名）；文件损坏时按"没有状态"处理并报告，由调用方决定是否记日志（不影响启动）。

use std::path::Path;

use bili23_domain::{CoreError, ErrorCode};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// 写入 JSON（两个空格缩进）。
///
/// # Errors
///
/// 序列化失败（`INTERNAL`）或写盘失败（`IO_*`）。
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), CoreError> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| CoreError::new(ErrorCode::Internal, format!("serialize state: {e}")))?;
    crate::io::write_atomic(path, &(text + "\n"))
}

/// 读取 JSON；文件不存在时返回 `Ok(None)`。
///
/// # Errors
///
/// 读不了（`IO_*`），或者内容不是合法的 JSON / 结构不符（`CFG_INVALID`）。
pub fn load_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, CoreError> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(crate::io::io_err(&e, path)),
    };
    serde_json::from_str(&text).map(Some).map_err(|e| {
        CoreError::new(ErrorCode::CfgInvalid, format!("state file: {e}"))
            .with("path", path.to_string_lossy().into_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn roundtrip_and_errors() {
        let dir = std::env::temp_dir().join(format!("bili23-state-{}", std::process::id()));
        let path = dir.join("state").join("x.json");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load_json::<BTreeMap<String, u32>>(&path).unwrap(), None);
        let mut m = BTreeMap::new();
        m.insert("a".to_owned(), 1u32);
        save_json(&path, &m).unwrap();
        assert_eq!(load_json::<BTreeMap<String, u32>>(&path).unwrap(), Some(m));
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(
            load_json::<BTreeMap<String, u32>>(&path).unwrap_err().code,
            ErrorCode::CfgInvalid
        );
        assert!(load_json::<BTreeMap<String, u32>>(&dir).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

//! 诊断包（`system.doctor_bundle`、`bili23 doctor --bundle`，P5-17）：把自检结果、配置与最近的日志打成一个 zip，供反馈问题时附上。
//!
//! | 文件 | 内容 |
//! |---|---|
//! | `README.txt` | 包里有什么、发送前要留意什么 |
//! | `doctor.json` | 自检结果（`DoctorReport`） |
//! | `config.toml` | `config.export` 的文本（不含凭据） |
//! | `logs/` | 最近 [`LOGS_KEPT`] 个日志与全部崩溃报告，每个最多保留末尾 [`MAX_LOG_BYTES`] 字节 |
//!
//! 日志写出时已经脱敏，这里对全部文本再过一遍 [`redact`]（规则可能比写日志时的版本新），并把用户目录换成 `~`：
//! 路径里往往带着真实姓名。凭据库、任务库、媒体库、会话快照都不进包。

use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

use bili23_domain::{CoreError, DiagnosticsBundle, ErrorCode};
use regex::Regex;
use zip::write::SimpleFileOptions;

use crate::App;
use crate::logging::redact;

/// 放进包里的日志文件数（按天滚动，即最近几天）。
const LOGS_KEPT: usize = 7;
/// 每个日志文件最多取末尾多少字节。
const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

const README: &str = "Bili23 Downloader 诊断包

doctor.json   自检结果：FFmpeg、目录、凭据库、代理、网络
config.toml   设置（不含登录信息、代理用户名和密码）
logs/         最近几天的日志和崩溃报告

登录信息已经去掉，用户目录已换成 ~。日志里仍可能有解析过的视频标题、链接和下载位置，公开发送之前请先看一遍。
";

impl App {
    /// `system.doctor_bundle`：运行一次自检，连同配置与日志写成 `path` 处的 zip（已有同名文件时覆盖）。
    ///
    /// # Errors
    ///
    /// 写不了文件（`IO_*`）。单个日志读不了时跳过，不算失败。
    pub async fn system_doctor_bundle(
        &self,
        path: PathBuf,
        offline: bool,
    ) -> Result<DiagnosticsBundle, CoreError> {
        let report = self.system_doctor(offline).await;
        let doctor = serde_json::to_string_pretty(&report)
            .map_err(|e| CoreError::new(ErrorCode::Internal, e.to_string()))?;
        let config = self.config_export().await;
        let logs = self.logs_dir().to_path_buf();
        tokio::task::spawn_blocking(move || {
            let mut entries = vec![
                ("README.txt".to_owned(), README.to_owned()),
                ("doctor.json".to_owned(), doctor),
                ("config.toml".to_owned(), config),
            ];
            entries.extend(collect_logs(&logs));
            let home = bili23_platform::paths::home_dir();
            let home = home.as_deref().and_then(home_pattern);
            for (_, text) in &mut entries {
                *text = scrub(text, home.as_ref());
            }
            write_zip(&path, &entries)
        })
        .await
        .unwrap_or_else(|e| Err(CoreError::new(ErrorCode::Internal, e.to_string())))
    }
}

/// 脱敏，并把用户目录换成 `~`。
fn scrub(text: &str, home: Option<&Regex>) -> String {
    let text = redact(text);
    match home {
        Some(re) => re.replace_all(&text, "~").into_owned(),
        None => text.into_owned(),
    }
}

/// 匹配用户目录的各种写法：正反斜杠、JSON 与日志里转义过的双反斜杠，不分大小写。根目录之类太短的路径不处理。
fn home_pattern(home: &Path) -> Option<Regex> {
    let home = home.to_string_lossy();
    let parts: Vec<String> = home
        .split(['/', '\\'])
        .filter(|s| !s.is_empty())
        .map(regex::escape)
        .collect();
    if parts.len() < 2 {
        return None;
    }
    let lead = if home.starts_with('/') { "/" } else { "" };
    Regex::new(&format!(r"(?i){lead}{}\b", parts.join(r"[\\/]+"))).ok()
}

/// 最近的日志与崩溃报告：（包内路径，内容）。
fn collect_logs(dir: &Path) -> Vec<(String, String)> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(std::time::SystemTime, String, PathBuf)> = rd
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let modified = e.metadata().ok().filter(std::fs::Metadata::is_file)?;
            Some((modified.modified().ok()?, name, e.path()))
        })
        .collect();
    files.sort_by(|a, b| b.cmp(a));
    let has_ext = |name: &str, ext: &str| Path::new(name).extension().is_some_and(|e| e == ext);
    let logs = files
        .iter()
        .filter(|(_, n, _)| n.starts_with("bili23-") && has_ext(n, "log"))
        .take(LOGS_KEPT);
    let crashes = files
        .iter()
        .filter(|(_, n, _)| n.starts_with("crash-") && has_ext(n, "txt"));
    logs.chain(crashes)
        .filter_map(|(_, name, path)| match read_tail(path) {
            Ok(text) => Some((format!("logs/{name}"), text)),
            Err(e) => {
                tracing::warn!(name, error = %e, "log skipped in diagnostics bundle");
                None
            }
        })
        .collect()
}

/// 读文件末尾 [`MAX_LOG_BYTES`] 字节；截断时从下一个整行开始。
fn read_tail(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let skip = f.metadata()?.len().saturating_sub(MAX_LOG_BYTES);
    f.seek(SeekFrom::Start(skip))?;
    let mut buf = Vec::new();
    f.take(MAX_LOG_BYTES).read_to_end(&mut buf)?;
    let text = String::from_utf8_lossy(&buf);
    Ok(if skip == 0 {
        text.into_owned()
    } else {
        // 半行可能正好切断了凭据的键名，脱敏认不出来，整行丢掉
        text.split_once('\n').map_or("", |(_, t)| t).to_owned()
    })
}

/// 先写临时文件再改名，失败时不留下半个 zip。
fn write_zip(path: &Path, entries: &[(String, String)]) -> Result<DiagnosticsBundle, CoreError> {
    let io = |e: &std::io::Error| {
        let code = match e.kind() {
            std::io::ErrorKind::PermissionDenied => ErrorCode::IoPermission,
            std::io::ErrorKind::NotFound => ErrorCode::IoNotFound,
            _ => ErrorCode::IoOther,
        };
        CoreError::new(code, e.to_string()).with("path", path.to_string_lossy().into_owned())
    };
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let write = || -> std::io::Result<u64> {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&tmp)?);
        for (name, text) in entries {
            zip.start_file(name.as_str(), SimpleFileOptions::default())?;
            zip.write_all(text.as_bytes())?;
        }
        let file = zip.finish()?;
        file.sync_all()?;
        let size = file.metadata()?.len();
        drop(file);
        std::fs::rename(&tmp, path)?;
        Ok(size)
    };
    let size = write().map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io(&e)
    })?;
    Ok(DiagnosticsBundle {
        path: path.to_string_lossy().into_owned(),
        files: entries.iter().map(|(n, _)| n.clone()).collect(),
        size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubs_home_and_secrets() {
        let win = home_pattern(Path::new("C:\\Users\\Zhang San"));
        for (src, want) in [
            (r"C:\Users\Zhang San\Videos", r"~\Videos"),
            (r"C:\\Users\\Zhang San\\Videos", r"~\\Videos"),
            ("c:/users/zhang san/Videos", "~/Videos"),
            (r"C:\Users\Zhang Sanfeng\x", r"C:\Users\Zhang Sanfeng\x"),
        ] {
            assert_eq!(scrub(src, win.as_ref()), want);
        }
        let unix = home_pattern(Path::new("/home/u"));
        assert_eq!(
            scrub("/home/u/dl /home/user2", unix.as_ref()),
            "~/dl /home/user2"
        );
        assert!(home_pattern(Path::new("/root")).is_none());
        assert_eq!(scrub("SESSDATA=abc; x", None), "SESSDATA=***; x");
    }

    #[test]
    fn tail_drops_partial_line() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.log");
        let line = format!("{}\n", "x".repeat(99));
        let n = usize::try_from(MAX_LOG_BYTES).unwrap() / line.len() + 10;
        std::fs::write(&p, format!("SESSDATA=secret{}", line.repeat(n))).unwrap();
        let t = read_tail(&p).unwrap();
        assert!(
            t.len() as u64 <= MAX_LOG_BYTES && t.starts_with("xxx") && t.len().is_multiple_of(100)
        );
    }
}

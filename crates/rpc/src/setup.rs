//! 给用户复制的客户端配置：`bili23 mcp`（标准输入输出）与界面内的 HTTP 端点各一份。
//!
//! 写法是各客户端通用的 `mcpServers`。HTTP 一份要写明 `"type": "http"`：Claude Code 把没有 `type` 的条目当成标准输入输出。

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::http::PATH;

/// 配置里的服务器名。
const NAME: &str = "bili23";
/// 为什么给不出命令行程序的路径。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramProblem {
    /// 在 `AppImage` 中运行：里面的路径每次都不同
    AppImage,
    /// macOS 从下载的位置直接运行（App Translocation）：路径是临时的，移到"应用程序"之后才固定
    Translocated,
    /// 界面旁边没有命令行程序
    Missing,
}

/// 命令行程序的文件名，与界面放在同一个文件夹。
fn program_file() -> String {
    format!("bili23{}", std::env::consts::EXE_SUFFIX)
}

/// 与当前程序放在一起的命令行程序。
///
/// # Errors
///
/// 路径不固定，或者没有找到。
pub fn cli_program() -> Result<PathBuf, ProgramProblem> {
    let exe = std::env::current_exe().map_err(|_| ProgramProblem::Missing)?;
    let app_dir = std::env::var_os("APPDIR").filter(|d| !d.is_empty());
    locate(&exe, app_dir.as_deref().map(Path::new))
}

/// `app_dir` 是 `AppImage` 的挂载位置。别的 `AppImage` 启动本程序时也会带着这个变量，所以还要看程序是否真的在里面。
fn locate(exe: &Path, app_dir: Option<&Path>) -> Result<PathBuf, ProgramProblem> {
    if app_dir.is_some_and(|d| exe.starts_with(d)) {
        return Err(ProgramProblem::AppImage);
    }
    if exe
        .components()
        .any(|c| c.as_os_str() == "AppTranslocation")
    {
        return Err(ProgramProblem::Translocated);
    }
    let program = exe.with_file_name(program_file());
    if program.is_file() {
        Ok(program)
    } else {
        Err(ProgramProblem::Missing)
    }
}

// 用结构体而不是 `json!`，字段按这里的顺序写出
#[derive(Serialize)]
struct Stdio {
    command: String,
    args: Vec<String>,
}

#[derive(Serialize)]
struct Http {
    r#type: &'static str,
    url: String,
    headers: Headers,
}

#[derive(Serialize)]
struct Headers {
    #[serde(rename = "Authorization")]
    authorization: String,
}

fn servers<T: Serialize>(server: &T) -> String {
    #[derive(Serialize)]
    struct File<T> {
        #[serde(rename = "mcpServers")]
        servers: std::collections::BTreeMap<&'static str, T>,
    }
    serde_json::to_string_pretty(&File {
        servers: [(NAME, server)].into(),
    })
    .unwrap_or_default()
}

/// 由客户端启动 `bili23 mcp` 的配置，不含令牌。`data_dir` 是界面用 `BILI23_DATA_DIR` 指定的数据根目录：
/// 客户端不会带上这个环境变量，不写明就会用到另一份数据。
pub fn stdio_config(program: &Path, data_dir: Option<&Path>) -> String {
    let text = |p: &Path| p.to_string_lossy().into_owned();
    let mut args = vec!["mcp".to_owned()];
    if let Some(d) = data_dir {
        args.extend(["--data-dir".to_owned(), text(d)]);
    }
    servers(&Stdio {
        command: text(program),
        args,
    })
}

/// 直接连接界面内端点的配置，含令牌。
pub fn http_config(port: u16, token: &str) -> String {
    servers(&Http {
        r#type: "http",
        url: format!("http://127.0.0.1:{port}{PATH}"),
        headers: Headers {
            authorization: format!("Bearer {token}"),
        },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn configs_are_ready_to_paste() {
        let parse = |s: String| serde_json::from_str::<Value>(&s).unwrap();
        let program = Path::new(r"C:\Program Files\Bili23\bili23.exe");
        assert_eq!(
            parse(stdio_config(program, None)),
            json!({"mcpServers": {"bili23": {
                "command": r"C:\Program Files\Bili23\bili23.exe", "args": ["mcp"]}}})
        );
        assert_eq!(
            parse(stdio_config(program, Some(Path::new(r"D:\数据"))))["mcpServers"]["bili23"]["args"],
            json!(["mcp", "--data-dir", r"D:\数据"])
        );
        assert_eq!(
            parse(http_config(23360, "t0")),
            json!({"mcpServers": {"bili23": {
                "type": "http", "url": "http://127.0.0.1:23360/mcp",
                "headers": {"Authorization": "Bearer t0"}}}})
        );
    }

    #[test]
    fn unstable_locations_are_not_offered() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("bili23-gui");
        assert_eq!(locate(&exe, None), Err(ProgramProblem::Missing));
        let cli = dir.path().join(program_file());
        std::fs::write(&cli, "").unwrap();
        assert_eq!(locate(&exe, None), Ok(cli.clone()));
        assert_eq!(
            locate(&exe, Some(dir.path())),
            Err(ProgramProblem::AppImage)
        );
        // 变量是从别的 AppImage 继承来的
        assert_eq!(locate(&exe, Some(&dir.path().join("other"))), Ok(cli));
        assert_eq!(
            locate(
                Path::new("/private/var/folders/x/AppTranslocation/1/d/B.app/Contents/MacOS/b"),
                None
            ),
            Err(ProgramProblem::Translocated)
        );
    }
}

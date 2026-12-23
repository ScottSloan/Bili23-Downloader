//! CLI 测试的公共部分：在进程内运行命令（捕获输出、注入传输层与假回收站），以及黑盒运行可执行文件。
#![allow(dead_code, clippy::missing_panics_doc)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bili23_app::AppOptions;
use bili23_cli::Env;
use bili23_cli::cli::Cli;
use bili23_domain::{CoreError, Lang};
use clap::Parser;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

/// 可以读回内容的输出缓冲。
#[derive(Clone, Default)]
pub struct Buf(pub Arc<Mutex<Vec<u8>>>);

impl Write for Buf {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Buf {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

/// 一次运行的结果。
pub struct Out {
    pub code: u8,
    pub stdout: String,
    pub stderr: String,
}

impl Out {
    /// `--json` 的输出文档。
    pub fn json(&self) -> Value {
        let line = self.stdout.lines().last().unwrap_or_default();
        serde_json::from_str(line).unwrap_or_else(|e| {
            panic!(
                "stdout 不是 JSON（{e}）：\n{}\n{}",
                self.stdout, self.stderr
            )
        })
    }

    /// `--json` 的结果。
    pub fn result(&self) -> Value {
        let doc = self.json();
        assert_eq!(doc["schema_version"], 1, "{doc}");
        doc["result"].clone()
    }

    /// `--json` 的错误。
    pub fn error(&self) -> CoreError {
        serde_json::from_value(self.json()["error"].clone()).unwrap()
    }
}

/// 假的回收站：把文件删掉并记下路径（不碰本机真正的回收站）。
#[derive(Default)]
pub struct FakeTrash(pub Mutex<Vec<PathBuf>>);

impl bili23_library::Trash for FakeTrash {
    fn trash(&self, path: &Path) -> Result<(), CoreError> {
        std::fs::remove_file(path)
            .map_err(|e| CoreError::new(bili23_domain::ErrorCode::IoOther, e.to_string()))?;
        self.0.lock().unwrap().push(path.to_path_buf());
        Ok(())
    }
}

struct NoVolumes;
impl bili23_library::VolumeProbe for NoVolumes {
    fn volume_of(&self, _: &Path) -> Option<bili23_library::VolumeId> {
        None
    }
}

struct NoReveal;
impl bili23_library::Reveal for NoReveal {
    fn reveal_file(&self, _: &Path) -> Result<(), CoreError> {
        Ok(())
    }
    fn open_dir(&self, _: &Path) -> Result<(), CoreError> {
        Ok(())
    }
}

/// 测试用的环境：临时数据目录、内存凭据库、可选的传输层与假回收站。
pub struct Harness {
    pub dir: PathBuf,
    pub transport: Option<Arc<dyn bili23_app::DevTransport>>,
    pub trash: Arc<FakeTrash>,
}

impl Harness {
    /// `config` 是写进数据目录的配置文件内容（不含 `schema_version`）。
    pub fn new(
        dir: &Path,
        config: &str,
        transport: Option<Arc<dyn bili23_app::DevTransport>>,
    ) -> Self {
        std::fs::create_dir_all(dir.join("config")).unwrap();
        std::fs::write(
            dir.join("config").join("config.toml"),
            format!("schema_version = 1\n{config}"),
        )
        .unwrap();
        Self {
            dir: dir.to_path_buf(),
            transport,
            trash: Arc::new(FakeTrash::default()),
        }
    }

    pub fn options(&self) -> AppOptions {
        AppOptions {
            data_dir: Some(self.dir.clone()),
            locale: "zh-CN".into(),
            secrets: Some(Arc::new(bili23_app::MemorySecrets::default())),
            transport: self.transport.clone(),
            program: "bili23-test".into(),
            library_ports: Some(bili23_library::Ports {
                volume: Arc::new(NoVolumes),
                trash: self.trash.clone(),
                reveal: Arc::new(NoReveal),
            }),
            ..AppOptions::default()
        }
    }

    /// 在进程内运行一条命令（`args` 不含程序名）。
    pub async fn run(&self, args: &[&str]) -> Out {
        self.run_with(args, CancellationToken::new(), "").await
    }

    /// 带中断令牌与标准输入运行。
    pub async fn run_with(&self, args: &[&str], interrupt: CancellationToken, stdin: &str) -> Out {
        let mut cmdline = vec!["bili23"];
        cmdline.extend_from_slice(args);
        let cli = Cli::try_parse_from(cmdline).unwrap_or_else(|e| panic!("{e}"));
        let out = Buf::default();
        let err = Buf::default();
        let env = Env {
            options: self.options(),
            lang: Lang::ZhCn,
            stdout: Env::shared(out.clone()),
            stderr: Env::shared(err.clone()),
            stdin: Arc::new(Mutex::new(Box::new(std::io::Cursor::new(
                stdin.as_bytes().to_vec(),
            )))),
            interactive: false,
            progress: false,
            interrupt,
        };
        let code = bili23_cli::run(cli, env).await;
        Out {
            code,
            stdout: out.text(),
            stderr: err.text(),
        }
    }

    /// 同一个数据目录上的 App（核对契约用）。
    pub fn app(&self) -> bili23_app::App {
        bili23_app::App::start(self.options()).unwrap()
    }
}

/// 黑盒运行可执行文件（不联网的命令）。界面语言固定为中文，不随本机的系统语言变化。
pub fn bin(args: &[&str], data_dir: &Path) -> Out {
    bin_lang(args, data_dir, "zh-CN")
}

/// 同 [`bin`]，指定环境变量 `BILI23_LANG`。
pub fn bin_lang(args: &[&str], data_dir: &Path, lang: &str) -> Out {
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_bili23"))
        .arg("--data-dir")
        .arg(data_dir)
        .args(args)
        .env("NO_COLOR", "1")
        .env("BILI23_LANG", lang)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    Out {
        code: u8::try_from(o.status.code().unwrap_or(255)).unwrap_or(255),
        stdout: String::from_utf8_lossy(&o.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
    }
}

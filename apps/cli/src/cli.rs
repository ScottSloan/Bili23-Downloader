//! 命令行参数（Plan 9.3、附录 B-5；P4 清单第 4、6 项）。

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

/// Bili23 Downloader 3.x 命令行（alpha，只供内部试用）
#[derive(Debug, Parser)]
#[command(
    name = "bili23",
    version,
    about = "Bili23 Downloader 3.x 命令行（alpha，只供内部试用）",
    long_about = None
)]
pub struct Cli {
    /// 全局选项
    #[command(flatten)]
    pub global: Global,
    /// 子命令
    #[command(subcommand)]
    pub cmd: Option<Cmd>,
}

/// 全局选项。
#[derive(Debug, Clone, Default, Args)]
#[allow(clippy::struct_excessive_bools)] // 命令行开关
pub struct Global {
    /// 数据根目录（覆盖系统目录与 `BILI23_DATA_DIR`；配置、数据、缓存、日志都放在它下面）
    #[arg(long, global = true, value_name = "DIR")]
    pub data_dir: Option<PathBuf>,
    /// 以 JSON 输出最终结果（`{"schema_version": 1, "result": …}` 或 `{"schema_version": 1, "error": …}`）
    #[arg(long, global = true, conflicts_with = "jsonl")]
    pub json: bool,
    /// 逐行输出事件封套（JSON Lines），最后一行是结果或错误
    #[arg(long, global = true)]
    pub jsonl: bool,
    /// 不做任何交互：需要登录时返回 4，查重的"询问"按跳过处理
    #[arg(long, global = true)]
    pub non_interactive: bool,
    /// 在标准错误输出更多日志（-v 为 info，-vv 为 debug）
    #[arg(short, long, global = true, action = clap::ArgAction::Count)]
    pub verbose: u8,
    /// 不在标准错误输出日志与提示
    #[arg(short, long, global = true, conflicts_with = "verbose")]
    pub quiet: bool,
    /// 不使用颜色（也可以设置环境变量 `NO_COLOR`）
    #[arg(long, global = true)]
    pub no_color: bool,
    /// 本次运行使用的 HTTP 代理，例如 `http://127.0.0.1:7890`（不写入配置）
    #[arg(long, global = true, value_name = "URL")]
    pub proxy: Option<String>,
}

impl Global {
    /// 是否以机器可读的格式输出（`--json` / `--jsonl`）。
    pub fn machine(&self) -> bool {
        self.json || self.jsonl
    }
}

/// 子命令。
#[derive(Debug, Subcommand)]
pub enum Cmd {
    /// 登录与登录状态
    #[command(subcommand)]
    Login(LoginCmd),
    /// 退出登录（删除本机保存的凭据）
    Logout,
    /// 解析链接，列出条目
    Parse(ParseArgs),
    /// 解析并下载
    Download(DownloadArgs),
    /// 管理下载任务
    #[command(subcommand)]
    Task(TaskCmd),
    /// 查看与修改配置
    #[command(subcommand)]
    Config(ConfigCmd),
    /// 媒体库
    #[command(subcommand)]
    Library(LibraryCmd),
    /// 诊断：FFmpeg、目录、凭据库、代理、网络、更新
    Doctor {
        /// 跳过联网的诊断项（连通性、检查更新）
        #[arg(long)]
        offline: bool,
    },
    /// 版本信息
    Version {
        /// 检查是否有新版本（联网）
        #[arg(long)]
        check: bool,
    },
    /// 生成命令补全脚本
    Completions {
        /// shell
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
    /// 开发用命令（回放、测试身份、真实接口冒烟）
    #[cfg(feature = "dev")]
    #[command(subcommand)]
    Dev(crate::dev::DevCmd),
}

/// `login` 子命令。
#[derive(Debug, Subcommand)]
pub enum LoginCmd {
    /// 扫码登录：在终端显示二维码，用哔哩哔哩手机客户端扫描
    Qr,
    /// 导入 Cookie 文本（`SESSDATA=…; bili_jct=…; DedeUserID=…`），从文件或标准输入读取
    Cookie {
        /// Cookie 文件；`-` 或省略时从标准输入读取
        #[arg(long, value_name = "FILE")]
        file: Option<PathBuf>,
    },
    /// 登录状态（联网核对）
    Status,
}

/// `parse` 的参数。
#[derive(Debug, Args)]
pub struct ParseArgs {
    /// 链接；`-` 表示从标准输入读取（每行一个）
    #[arg(required = true, value_name = "URL")]
    pub urls: Vec<String>,
    /// 选择表达式（例如 `all`、`target`、`1-20`、`main available`、`not-in-library`；多个子句用空格分隔，取交集），只列出被选中的条目
    #[arg(long, value_name = "EXPR")]
    pub select: Option<String>,
    /// 列表类来源加载剩余页，至多 N 页
    #[arg(long, value_name = "N", num_args = 0..=1, default_missing_value = "100")]
    pub load_all: Option<u32>,
    /// 同时列出可选的清晰度、编码与音质（至多 4 个条目）
    #[arg(long)]
    pub streams: bool,
}

/// 下载哪几路流。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StreamsArg {
    /// 视频与音频
    Av,
    /// 只要视频
    VideoOnly,
    /// 只要音频
    AudioOnly,
    /// 只下载附加内容
    None,
}

/// `download` 的参数。
#[derive(Debug, Args)]
pub struct DownloadArgs {
    /// 链接；`-` 表示从标准输入读取（每行一个）
    #[arg(required = true, value_name = "URL")]
    pub urls: Vec<String>,
    /// 输出目录（不给时用配置 `download.default_dir`）
    #[arg(short = 'o', long = "dir", value_name = "DIR")]
    pub dir: Option<PathBuf>,
    /// 选择表达式（语法同 `parse --select`）。默认 `auto`：链接指向某个条目时只下载它，列表类链接下载全部
    #[arg(long, value_name = "EXPR", default_value = "auto")]
    pub select: String,
    /// 选择"全部"时，列表类来源至多加载多少页
    #[arg(long, value_name = "N", default_value_t = 100)]
    pub max_pages: u32,
    /// 最多建多少个任务（按选择结果的顺序截取）
    #[arg(long, value_name = "N")]
    pub limit: Option<usize>,
    /// 画质（例如 `1080p`、`1080p+`、`1080p60`、`4k`、`hdr`、`dolby_vision`，不区分大小写）；不给时按配置的优先级
    #[arg(long, value_name = "QUALITY")]
    pub quality: Option<String>,
    /// 视频编码：`avc` / `hevc` / `av1`；不给时按配置的优先级
    #[arg(long, value_name = "CODEC")]
    pub codec: Option<String>,
    /// 音质（例如 `192k`、`132k`、`hi_res`、`dolby_atmos`）；不给时按配置的优先级
    #[arg(long, value_name = "QUALITY")]
    pub audio: Option<String>,
    /// 下载哪几路流
    #[arg(long, value_enum)]
    pub streams: Option<StreamsArg>,
    /// 库中已有时怎么做：`skip`（跳过）、`download_anyway` / `new_variant`（两份都留）、`overwrite` / `replace`
    /// （新的完成后把旧的移入回收站）。不给时按配置 `library.dedup`，终端中会询问
    #[arg(long, value_name = "ACTION")]
    pub on_exists: Option<String>,
    /// 只列出将要下载的条目，不建任务
    #[arg(long)]
    pub dry_run: bool,
}

/// `task` 子命令。
#[derive(Debug, Subcommand)]
pub enum TaskCmd {
    /// 列出任务
    List {
        /// 只列出这些状态（可以重复），例如 `failed`、`awaiting_decision`
        #[arg(long = "state", value_name = "STATE")]
        states: Vec<String>,
        /// 每页条数
        #[arg(long, default_value_t = 50)]
        limit: u32,
        /// 上一页返回的游标
        #[arg(long, value_name = "CURSOR")]
        after: Option<String>,
    },
    /// 一个任务的详情
    Get {
        /// 任务 ID
        id: String,
    },
    /// 运行库中排队的任务，直到全部结束（同时解除风控暂停）
    Run,
    /// 暂停
    Pause(TaskIds),
    /// 继续（并在前台运行到结束）
    Resume(TaskIds),
    /// 取消
    Cancel(TaskIds),
    /// 重试失败的任务（并在前台运行到结束）
    Retry(TaskIds),
    /// 删除任务记录（不删除任何文件）
    Remove(TaskIds),
    /// 回答查重问题（等待决定的任务）
    Resolve {
        /// 任务
        #[command(flatten)]
        ids: TaskIds,
        /// 回答：`skip` / `download_anyway` / `new_variant` / `replace` / `overwrite`
        #[arg(long, value_name = "ACTION")]
        choice: String,
    },
}

/// 一组任务 ID。
#[derive(Debug, Args)]
pub struct TaskIds {
    /// 任务 ID（`tsk_…`）
    #[arg(value_name = "ID", required_unless_present = "all")]
    pub ids: Vec<String>,
    /// 全部符合条件的任务（例如 `retry --all` 重试全部失败的任务）
    #[arg(long)]
    pub all: bool,
}

/// `config` 子命令。
#[derive(Debug, Subcommand)]
pub enum ConfigCmd {
    /// 查看整份配置或一个键（点分键，例如 `download.max_concurrent_tasks`）
    Get {
        /// 键
        key: Option<String>,
    },
    /// 设置一个键。值按 JSON 解析（`3`、`true`、`"x"`、`null`），解析不了时当作字符串
    Set {
        /// 键
        key: String,
        /// 值
        value: String,
    },
    /// 把一个键（或整份配置）恢复为默认值
    Reset {
        /// 键；省略时重置整份配置（附加文件限定词保留）
        key: Option<String>,
    },
    /// 配置的 JSON Schema
    Schema,
    /// 配置文件与各目录的位置
    Path,
    /// 导出配置（不含任何凭据）
    Export {
        /// 写到文件；省略时输出到标准输出
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
}

/// 检查范围。
#[derive(Debug, Args)]
pub struct ScopeArgs {
    /// 只检查这个根目录
    #[arg(long, value_name = "ROOT_ID", conflicts_with = "item")]
    pub root: Option<i64>,
    /// 只检查这些条目（可以重复）
    #[arg(long, value_name = "ITEM_ID")]
    pub item: Vec<String>,
}

/// 删除记录时文件怎么处理。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RemoveFilesArg {
    /// 只删记录（默认）
    None,
    /// 文件移入回收站
    Trash,
    /// 永久删除文件（需要 `--yes`）
    Permanent,
}

/// `library` 子命令（名称以 app 的用例为准，草案 03 文末第 6 项）。
#[derive(Debug, Subcommand)]
pub enum LibraryCmd {
    /// 按来源键查询库内状态
    Lookup {
        /// 来源键（例如 `bili:ugc:170001:279786`）
        #[arg(required = true)]
        keys: Vec<String>,
    },
    /// 条目详情（按条目 ID 或来源键）
    Item {
        /// 条目 ID 或来源键
        id: String,
    },
    /// 条目列表
    List {
        /// 每页条数
        #[arg(long, default_value_t = 50)]
        limit: u32,
        /// 上一页返回的游标
        #[arg(long, value_name = "CURSOR")]
        after: Option<String>,
    },
    /// 根目录
    Roots,
    /// 检查文件状态（存在 / 缺失 / 无法访问）
    Check {
        /// 范围（默认全部）
        #[command(flatten)]
        scope: ScopeArgs,
        /// 忽略按需检查的有效期
        #[arg(long)]
        force: bool,
    },
    /// 完整校验（读全部内容算哈希，较慢）
    Verify {
        /// 范围（默认全部）
        #[command(flatten)]
        scope: ScopeArgs,
    },
    /// 根目录整体搬家后重新指定位置（先抽样验证）
    Relocate {
        /// 根目录 ID
        root_id: i64,
        /// 新位置
        new_path: PathBuf,
        /// 不询问，直接提交（非交互时必须给）
        #[arg(long)]
        yes: bool,
        /// 抽样验证不通过也提交
        #[arg(long)]
        force: bool,
    },
    /// 撤销上一次重新指定位置
    UndoRelocate {
        /// 根目录 ID
        root_id: i64,
    },
    /// 给根目录起名
    RenameRoot {
        /// 根目录 ID
        root_id: i64,
        /// 名字；省略时清除
        label: Option<String>,
    },
    /// 在一个目录中查找移动过的文件
    FindMoved {
        /// 在这个目录中查找
        search_dir: PathBuf,
        /// 范围（默认全部）
        #[command(flatten)]
        scope: ScopeArgs,
    },
    /// 接受"已变更"文件的新状态
    AcceptChanged {
        /// 文件 ID
        #[arg(required = true)]
        file_ids: Vec<i64>,
    },
    /// 删除条目记录（默认只删记录）
    Remove {
        /// 条目 ID
        #[arg(required = true)]
        item_ids: Vec<String>,
        /// 文件怎么处理
        #[arg(long, value_enum, default_value = "none")]
        files: RemoveFilesArg,
        /// 永久删除时必须给
        #[arg(long)]
        yes: bool,
    },
    /// 在文件管理器中显示
    Reveal {
        /// 条目 ID
        #[arg(long, conflicts_with = "file", required_unless_present = "file")]
        item: Option<String>,
        /// 文件 ID
        #[arg(long)]
        file: Option<i64>,
    },
    /// 接管一个目录中已有的文件（只读扫描，登记进媒体库）
    Adopt {
        /// 目录
        dir: PathBuf,
    },
}

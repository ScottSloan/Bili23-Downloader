//! 命令行参数（Plan 9.3、附录 B-5；P4 清单第 4、6 项）。

// 这些文档注释就是终端里的帮助文本，反引号会原样显示，所以不按 rustdoc 的 markdown 写
#![allow(clippy::doc_markdown)]

use std::path::PathBuf;

use bili23_domain::Lang;
use clap::{Args, Parser, Subcommand, ValueEnum};

/// Bili23 Downloader 3.x 命令行（预览版）
#[derive(Debug, Parser)]
#[command(
    name = "bili23",
    version,
    about = "Bili23 Downloader 3.x 命令行（预览版：命令与输出格式在 3.0 前仍可能调整）",
    long_about = None,
    arg_required_else_help = true,
    after_help = "全局选项（--data-dir、--json 等）与退出码见 bili23 --help；完整说明见 docs/cli.md",
    after_long_help = EXIT_CODES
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
    /// 数据根目录（优先于 BILI23_DATA_DIR）
    #[arg(
        long,
        global = true,
        value_name = "DIR",
        help_heading = "全局选项",
        hide_short_help = true
    )]
    pub data_dir: Option<PathBuf>,
    /// 输出一个 JSON 文档：{schema_version, result 或 error}
    #[arg(
        long,
        global = true,
        conflicts_with = "jsonl",
        help_heading = "全局选项",
        hide_short_help = true
    )]
    pub json: bool,
    /// 逐行输出事件封套（JSON Lines），最后一行是结果或错误
    #[arg(long, global = true, help_heading = "全局选项", hide_short_help = true)]
    pub jsonl: bool,
    /// 不做任何交互：需要登录时返回 4，查重的"询问"按跳过处理
    #[arg(long, global = true, help_heading = "全局选项", hide_short_help = true)]
    pub non_interactive: bool,
    /// 在标准错误输出更多日志（-v 为 info，-vv 为 debug）
    #[arg(short, long, global = true, action = clap::ArgAction::Count, help_heading = "全局选项", hide_short_help = true)]
    pub verbose: u8,
    /// 不在标准错误输出日志与提示
    #[arg(
        short,
        long,
        global = true,
        conflicts_with = "verbose",
        help_heading = "全局选项",
        hide_short_help = true
    )]
    pub quiet: bool,
    /// 不使用颜色（同 NO_COLOR）
    #[arg(long, global = true, help_heading = "全局选项", hide_short_help = true)]
    pub no_color: bool,
    /// 本次运行使用的 HTTP 代理，例如 http://127.0.0.1:7890（不写入配置）
    #[arg(
        long,
        global = true,
        value_name = "URL",
        help_heading = "全局选项",
        hide_short_help = true
    )]
    pub proxy: Option<String>,
    /// 界面语言：zh-CN、zh-TW、en-US，或 auto（按配置与系统语言）；优先于 BILI23_LANG 与配置 ui.language
    #[arg(
        long,
        global = true,
        value_enum,
        value_name = "LANG",
        ignore_case = true,
        hide_possible_values = true,
        help_heading = "全局选项",
        hide_short_help = true
    )]
    pub lang: Option<LangArg>,
}

/// `--lang` 的取值。解析参数之前就由 [`crate::i18n::detect`] 读出，这里只负责校验与帮助。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum LangArg {
    /// 按配置与系统语言
    Auto,
    /// 简体中文
    #[value(name = "zh-CN")]
    ZhCn,
    /// 繁体中文
    #[value(name = "zh-TW")]
    ZhTw,
    /// English
    #[value(name = "en-US")]
    EnUs,
}

impl LangArg {
    /// 指定的语言；`auto` 为 `None`。
    pub fn chosen(self) -> Option<Lang> {
        match self {
            Self::Auto => None,
            Self::ZhCn => Some(Lang::ZhCn),
            Self::ZhTw => Some(Lang::ZhTw),
            Self::EnUs => Some(Lang::EnUs),
        }
    }
}

impl Global {
    /// 是否以机器可读的格式输出（`--json` / `--jsonl`）。
    pub fn machine(&self) -> bool {
        self.json || self.jsonl
    }
}

/// 子命令。
#[derive(Debug, Subcommand)]
#[allow(clippy::large_enum_variant)] // 只在解析命令行时构造一次，体积差别无关紧要
pub enum Cmd {
    /// 登录与登录状态
    #[command(subcommand)]
    Login(LoginCmd),
    /// 退出登录（删除本机保存的凭据）
    Logout,
    /// 解析链接，列出条目
    #[command(after_help = PARSE_EXAMPLES)]
    Parse(ParseArgs),
    /// 解析并下载
    #[command(
        after_help = DOWNLOAD_EXAMPLES,
        after_long_help = DOWNLOAD_LONG,
        // 链接由命令自己检查"至少一个"（`--danmaku <链接>` 时要把链接挪回来，B16），用法里仍写成必填
        override_usage = "bili23 download [OPTIONS] <URL>..."
    )]
    Download(DownloadArgs),
    /// 管理下载任务
    #[command(subcommand)]
    Task(TaskCmd),
    /// 查看与修改配置
    #[command(subcommand)]
    Config(ConfigCmd),
    /// 管理媒体库
    #[command(subcommand)]
    Library(LibraryCmd),
    /// 诊断：FFmpeg、目录、凭据库、代理、网络、更新
    Doctor {
        /// 跳过联网的诊断项（连通性、检查更新）
        #[arg(long)]
        offline: bool,
        /// 把诊断结果、设置与最近的日志写成一个 zip（已去掉登录信息），反馈问题时附上
        #[arg(long, value_name = "FILE")]
        bundle: Option<PathBuf>,
    },
    /// 显示版本
    Version {
        /// 检查是否有新版本（联网）
        #[arg(long)]
        check: bool,
    },
    /// 供 AI 客户端调用的 MCP 服务器（实验性）：由客户端启动，通过标准输入输出通信
    #[command(after_help = MCP_HELP)]
    Mcp {
        /// 只提供查看类工具，不能创建或改动下载任务
        #[arg(long)]
        read_only: bool,
    },
    /// 生成命令补全脚本
    Completions {
        /// 目标 shell
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
    /// 开发用命令（回放、测试身份、真实接口冒烟）
    #[cfg(feature = "dev")]
    #[command(subcommand)]
    Dev(crate::dev::DevCmd),
}

/// 退出码（docs/cli.md 第 5 节）。
pub const EXIT_CODES: &str = "退出码：
  0    成功
  1    未分类错误（数据目录被另一个 bili23 占用、配置无效等）
  2    用法错误（参数、选择表达式、链接或 BV 号格式、输出目录不可用）
  3    网络错误
  4    需要登录
  5    被风控拦截（稍后 bili23 task run 继续）
  6    一批任务中部分失败
  7    FFmpeg 找不到或合并失败
  8    资源不可用（下架、地区限制、付费、大会员专享）
  9    库中已有、已跳过（--on-exists 指定怎么做）
  130  被中断（重新运行同一条命令续传）

完整说明见 docs/cli.md。";

const MCP_HELP: &str = "在 AI 客户端的 MCP 设置中，命令填 bili23 的完整路径，参数填 mcp。
解析结果、任务列表和文件路径会发给你使用的 AI 服务。

说明见 docs/cli.md。";

const PARSE_EXAMPLES: &str = "示例：
  bili23 parse https://www.bilibili.com/video/BV1GJ411x7h7
  bili23 parse https://www.bilibili.com/bangumi/play/ss28324 --select \"main available\"
  bili23 parse https://space.bilibili.com/<mid> --load-all 5
  bili23 parse <链接> --streams                 每个条目可选的画质、编码、分辨率与预计大小";

/// `download` 的示例（短帮助与长帮助共用）。
macro_rules! download_examples {
    () => {
        "示例：
  bili23 download https://www.bilibili.com/video/BV1GJ411x7h7
  bili23 download <番剧链接> --select \"1-12 main\" --quality 1080p --codec hevc
  bili23 download <合集链接> --select all --dry-run
  bili23 download <链接> --danmaku ass --subtitles srt --cover png -o D:\\Videos
  bili23 download <链接> --streams none --danmaku ass     只下载弹幕，不下载音视频
  bili23 download <链接> --on-exists keep_both            库中已有时另存一份
  bili23 download <合集链接> --select all -j 3            同时下载 3 个

中断后重新运行同一条命令（选项相同时从断点继续，选项改了时按新选项重新下载），或运行 bili23 task run。"
    };
}

const DOWNLOAD_EXAMPLES: &str = download_examples!();

const DOWNLOAD_LONG: &str = concat!(
    download_examples!(),
    "

退出码：0 成功；2 用法错误；3 网络；4 需要登录；5 风控；6 部分失败；7 FFmpeg；8 资源不可用；9 已跳过；130 中断（完整的表见 bili23 --help）"
);

/// 库中已有时怎么做（`--on-exists`；草案 03 §6.2 的三种意图，套到会询问的各情形上）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OnExists {
    /// 跳过
    Skip,
    /// 保留两份：相同版本另存为"名字 (1)"，其他版本下载为新版本
    #[value(
        name = "keep_both",
        alias = "keep-both",
        alias = "download_anyway",
        alias = "new_variant"
    )]
    KeepBoth,
    /// 用新的替换旧的：旧文件在新文件完成后移入回收站
    #[value(alias = "overwrite")]
    Replace,
}

/// `login` 子命令。
#[derive(Debug, Subcommand)]
pub enum LoginCmd {
    /// 扫码登录：在终端显示二维码，用哔哩哔哩手机客户端扫描
    Qr,
    /// 导入 Cookie 文本（SESSDATA=…; bili_jct=…; DedeUserID=…），从文件或标准输入读取
    Cookie {
        /// Cookie 文件；- 或省略时从标准输入读取
        #[arg(long, value_name = "FILE")]
        file: Option<PathBuf>,
    },
    /// 查看登录状态（联网）
    Status,
}

/// `parse` 的参数。
#[derive(Debug, Args)]
pub struct ParseArgs {
    /// 链接；- 表示从标准输入读取（每行一个）
    #[arg(required = true, value_name = "URL")]
    pub urls: Vec<String>,
    /// 选择表达式，只列出被选中的条目。子句：all、loaded、target、序号（1,3-5,8-）、main、available、not-in-library、
    /// section:N、page:N、source:N，前加 ! 表示排除；多个子句用空格分隔，取交集
    #[arg(long, value_name = "EXPR")]
    pub select: Option<String>,
    /// 加载列表类来源的剩余页，至多 N 页（省略 N 为 100）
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
#[allow(clippy::struct_excessive_bools)] // 命令行开关
pub struct DownloadArgs {
    /// 链接；- 表示从标准输入读取（每行一个）
    #[arg(value_name = "URL")]
    pub urls: Vec<String>,
    /// 输出目录（不给时用配置 download.default_dir，没有设置时用系统的"下载"目录）
    #[arg(short = 'o', long = "dir", value_name = "DIR")]
    pub dir: Option<PathBuf>,
    /// 选择表达式（语法同 parse --select）。默认 auto：链接指向某个条目时只下载它，列表类链接下载全部
    #[arg(long, value_name = "EXPR", default_value = "auto")]
    pub select: String,
    /// 选择"全部"时，列表类来源至多加载多少页
    #[arg(long, value_name = "N", default_value_t = 100)]
    pub max_pages: u32,
    /// 最多建多少个任务（按选择结果的顺序截取）
    #[arg(long, value_name = "N")]
    pub limit: Option<usize>,
    /// 画质（例如 1080p、1080p+、1080p60、4k、hdr、dolby_vision，不区分大小写，或 qn）；不给时按配置的优先级
    #[arg(long, value_name = "QUALITY")]
    pub quality: Option<String>,
    /// 视频编码：avc / hevc / av1 或 codecid；不给时按配置的优先级
    #[arg(long, value_name = "CODEC")]
    pub codec: Option<String>,
    /// 音质（例如 192k、132k、hi_res、dolby_atmos，或 id）；不给时按配置的优先级
    #[arg(long, value_name = "QUALITY")]
    pub audio: Option<String>,
    /// 下载哪几路流
    #[arg(long, value_enum)]
    pub streams: Option<StreamsArg>,
    /// 库中已有时怎么做（查重不分输出目录：换了 -o 也算已有）。不给时按配置 library.dedup：终端中询问，非交互时跳过
    #[arg(long, value_enum, value_name = "ACTION")]
    pub on_exists: Option<OnExists>,
    /// 这次运行同时下载的任务数（1～10，不写入配置；默认按配置 download.max_concurrent_tasks，为 1）
    #[arg(short = 'j', long, value_name = "N", value_parser = clap::value_parser!(u8).range(1..=10))]
    pub jobs: Option<u8>,
    /// 只列出将要下载的条目，不建任务
    #[arg(long)]
    pub dry_run: bool,
    /// 下载弹幕：xml、json、ass，逗号分隔；不写格式时按配置 extras.danmaku_formats（没有设置时为 ass）
    #[arg(long, value_name = "FORMATS", num_args = 0..=1, default_missing_value = "")]
    pub danmaku: Option<String>,
    /// 下载字幕：srt、ass、lrc、txt、json；不写格式时按配置 extras.subtitle_format
    #[arg(long, visible_alias = "subtitle", value_name = "FORMAT", num_args = 0..=1, default_missing_value = "")]
    pub subtitles: Option<String>,
    /// 只要这些语言的字幕，逗号分隔，例如 zh-CN,ai-zh（同时打开 --subtitles）；不给时按配置 extras.subtitle_languages
    #[arg(long, value_name = "LANGS", value_delimiter = ',')]
    pub subtitle_langs: Vec<String>,
    /// 另存封面：jpg、png、webp、avif；不写格式时按配置 extras.cover_format
    #[arg(long, value_name = "FORMAT", num_args = 0..=1, default_missing_value = "")]
    pub cover: Option<String>,
    /// 写 NFO（Kodi / Jellyfin）
    #[arg(long)]
    pub nfo: bool,
    /// 写 JSON 元数据
    #[arg(long)]
    pub metadata: bool,
    /// 嵌入章节
    #[arg(long)]
    pub chapters: bool,
    /// 不合并视频与音频，各存一个文件；不给时按配置 postprocess.merge
    #[arg(long)]
    pub no_merge: bool,
}

/// `task` 子命令。
#[derive(Debug, Subcommand)]
pub enum TaskCmd {
    /// 列出任务（ID、状态、创建时间、进度或大小、标题；路径见 task get）
    List {
        /// 只列出这些状态（可以重复），例如 failed、awaiting_decision
        #[arg(long = "state", value_name = "STATE")]
        states: Vec<String>,
        /// 每页条数
        #[arg(long, default_value_t = 50)]
        limit: u32,
        /// 上一页返回的游标
        #[arg(long, value_name = "CURSOR")]
        after: Option<String>,
    },
    /// 查看任务详情
    Get {
        /// 任务 ID
        id: String,
    },
    /// 在前台运行全部排队的任务直到结束；解除风控暂停
    Run {
        /// 这次运行同时下载的任务数（1～10，不写入配置）
        #[arg(short = 'j', long, value_name = "N", value_parser = clap::value_parser!(u8).range(1..=10))]
        jobs: Option<u8>,
    },
    /// 暂停
    Pause(TaskIds),
    /// 继续（并在前台运行到结束）
    Resume(TaskIds),
    /// 取消
    Cancel(TaskIds),
    /// 重试失败的任务（并在前台运行到结束）
    Retry(TaskIds),
    /// 合并失败的任务不再合并，直接保留已下载的视频和音频（并在前台运行到结束）
    KeepStreams(TaskIds),
    /// 删除任务记录（不删除任何文件）
    Remove(TaskIds),
    /// 回答查重问题（等待决定的任务）
    Resolve {
        /// 任务
        #[command(flatten)]
        ids: TaskIds,
        /// 回答：skip / keep_both / replace（也接受 download_anyway / new_variant / overwrite）
        #[arg(long, value_name = "ACTION")]
        choice: String,
    },
}

/// 一组任务 ID。
#[derive(Debug, Args)]
pub struct TaskIds {
    /// 任务 ID（tsk_…）
    #[arg(value_name = "ID", required_unless_present = "all")]
    pub ids: Vec<String>,
    /// 全部符合条件的任务（例如 retry --all 重试全部失败的任务）
    #[arg(long)]
    pub all: bool,
}

/// `config` 子命令。
#[derive(Debug, Subcommand)]
pub enum ConfigCmd {
    /// 查看整份配置或一个键（点分键，例如 download.max_concurrent_tasks）
    Get {
        /// 键
        key: Option<String>,
    },
    /// 设置一个键。值按 JSON 解析（3、true、"x"、null），解析不了时当作字符串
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
    /// 列出命名规则可以用的变量（名称、示例值、可用的内容类型）
    NamingVariables,
    /// 导出配置（不含任何凭据）
    Export {
        /// 写到文件；省略时输出到标准输出
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
    /// 导入配置（替换现有配置，先备份；代理用户名与密码不受影响）
    Import {
        /// `config export` 导出的文件；`-` 表示标准输入
        file: PathBuf,
    },
    /// 设置手动代理的密码：从标准输入读一行，存进系统凭据库
    ProxyPassword {
        /// 清除已保存的密码
        #[arg(long)]
        clear: bool,
    },
}

/// 处理的范围。
#[derive(Debug, Args)]
pub struct ScopeArgs {
    /// 只处理这个根目录
    #[arg(long, value_name = "ROOT_ID", conflicts_with = "item")]
    pub root: Option<i64>,
    /// 只处理这些条目（可以重复）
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
    /// 永久删除文件（需要 --yes）
    Permanent,
}

/// `library` 子命令（名称以 app 的用例为准，草案 03 文末第 6 项）。
#[derive(Debug, Subcommand)]
pub enum LibraryCmd {
    /// 按来源键查询库内状态
    Lookup {
        /// 来源键（例如 bili:ugc:170001:279786）
        #[arg(required = true)]
        keys: Vec<String>,
    },
    /// 条目详情（按条目 ID 或来源键）
    Item {
        /// 条目 ID 或来源键
        id: String,
    },
    /// 列出条目
    List {
        /// 每页条数
        #[arg(long, default_value_t = 50)]
        limit: u32,
        /// 上一页返回的游标
        #[arg(long, value_name = "CURSOR")]
        after: Option<String>,
    },
    /// 按作品列出：番剧的一季、合集、多P稿件、课程各为一项
    Works {
        /// 标题或 UP 主包含的文字
        #[arg(long)]
        search: Option<String>,
        /// 内容类型
        #[arg(long, value_parser = ["ugc", "pgc", "cheese", "lesson", "audio"])]
        kind: Option<String>,
        /// 状态
        #[arg(long, value_parser = ["complete", "partial", "missing", "unreachable"])]
        status: Option<String>,
        /// 排序依据
        #[arg(long, default_value = "added", value_parser = ["added", "title", "uploader", "pubtime"])]
        sort: String,
        /// 反向排序
        #[arg(long)]
        reverse: bool,
        /// 跳过前几项
        #[arg(long, default_value_t = 0)]
        offset: u32,
        /// 最多列出几项
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// 刷新元数据：标题、封面、简介、分组，以及没有改过的 NFO 与 JSON
    Refresh {
        /// 范围（默认全部）
        #[command(flatten)]
        scope: ScopeArgs,
        /// 只刷新这些作品（可以重复）
        #[arg(long, value_name = "WORK_ID", conflicts_with_all = ["root", "item"])]
        work: Vec<String>,
    },
    /// 读取视频、音频文件的分辨率、编码、音轨等信息
    Probe {
        /// 条目 ID 或来源键
        id: String,
    },
    /// 列出根目录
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
    /// 移除没有文件记录的根目录（不删除磁盘上的文件夹）
    RemoveRoot {
        /// 根目录 ID
        root_id: i64,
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
    /// 删除条目记录；文件按 --files 处理（默认保留）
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

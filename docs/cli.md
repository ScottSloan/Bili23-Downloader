# `bili23` 命令行使用说明（CLI alpha）

> 适用版本：3.0.0-alpha.0（P4 与之后的易用性补丁）。CLI 是**预览版**，命令与输出格式在 3.0 正式版前仍可能调整；`--json` 的结构受契约快照守护（`apps/cli/tests/snapshots/`、`crates/domain/tests/snapshots/`），变化会在 PR 中说明。
> 实现见 `apps/cli/`；设计依据见 Plan 9.3、ADR-006 文末"W21 的结论"与"P4 落地的细节"、[P4 报告](phases/P4-report.md)。

## 1. 准备

```powershell
cargo build -p bili23-cli --release
```

- 可执行文件在 `target\release\bili23.exe`。
- **FFmpeg**：默认使用"随包"FFmpeg，即与 `bili23.exe` 放在同一目录的 `ffmpeg.exe`、`ffprobe.exe`（与发布的 CLI 压缩包布局相同）。可以用 `cargo xtask ffmpeg fetch` 下载锁定版本（解压到 `.cache\ffmpeg\<tag>\<目标>\`），再复制过去。找不到随包的 FFmpeg 时退回系统 PATH（`doctor` 中 FFmpeg 一项显示"注意"并说明原因）；环境变量 `BILI23_FFMPEG_DIR` 优先于一切。`bili23 doctor` 会显示实际用的是哪一个，并按组件清单核对（常规的完整构建，例如 gyan 的 essentials，也能通过）。要下载音视频时，`download` 在建任务之前就检查能否找到 FFmpeg，找不到时直接报错（退出码 7），不会先下完再失败。
- **数据目录**：默认是系统目录（Windows 为 `%APPDATA%\com.scottsloan.bili23.next\` 等，ADR-002），与 2.x 完全分开。`bili23 config path` 列出配置文件与各目录的实际位置。想把一切放在一处时：
  - **便携模式**（Windows）：在 `bili23.exe` 同目录放一个名为 `portable` 的空文件（便携版压缩包自带），配置、数据、缓存、日志都放在同目录的 `data\` 下，凭据用 DPAPI 加密后存进 `data\`，不写系统凭据管理器（ADR-002 §6）；
  - 或者每次用 `--data-dir <目录>`（或环境变量 `BILI23_DATA_DIR`），四个目录放在它下面的 `config\ data\ cache\ logs\`。验收时建议用一个空目录。
- **凭据**：非便携模式下，登录凭据存在系统凭据库（Windows 凭据管理器），不在数据目录里；`bili23 logout` 删除。

## 2. 全局选项

可以放在子命令前后任意位置。`bili23 <命令> -h` 只显示这个命令自己的选项；`--help` 另外列出"全局选项"与退出码。不带任何参数运行 `bili23` 时显示帮助并以 2 退出。

| 选项 | 作用 |
|---|---|
| `--data-dir <DIR>` | 数据根目录 |
| `--json` | 只输出一个 JSON 文档：成功 `{"schema_version": 1, "result": …}`，失败 `{"schema_version": 1, "error": CoreError}` |
| `--jsonl` | 逐行输出事件封套（`{schema_version, seq, ts, scope, kind, payload}`），最后一行是结果或错误。与 `--json` 互斥 |
| `--non-interactive` | 不做任何交互：扫码登录直接返回 4；查重的"询问"按跳过处理 |
| `-v` / `-vv` | 标准错误输出 info / debug 级日志（默认只输出 warn 及以上） |
| `-q` | 标准错误不输出日志与提示 |
| `--no-color` | 不用颜色（也认环境变量 `NO_COLOR`） |
| `--proxy <URL>` | 本次运行使用的 HTTP 代理（只在内存中，不写配置；地址里不能带用户名密码）。同一次运行中的 `config get / set / export` 看到的仍是配置文件中的代理 |
| `--lang <LANG>` | 界面语言：`zh-CN`、`zh-TW`、`en-US` 或 `auto`（不区分大小写），见下面"界面语言" |

输出约定：**结果写标准输出**（`download` / `task run` 结束时各任务的结局与"共 N 个任务"的计数都在标准输出，按顺序出现），提示、出路、进度条与日志写标准错误。给了 `--json` / `--jsonl` / `--non-interactive`，或标准输入、标准错误有一个不是终端时，视为非交互；给了 `--json` / `--jsonl` / `-q`，或标准错误不是终端时，不画进度条（从管道读链接时仍会画进度条）。

**界面语言**：简体中文、繁体中文、英文。按以下顺序取第一个给出的：

1. `--lang <LANG>`；
2. 环境变量 `BILI23_LANG`（取值同上，也接受 `zh_TW.UTF-8` 这样的系统写法；空值与 `auto` 等于没有设置）；
3. 配置 `ui.language`（与 GUI 共用，默认 `auto`；用 `--data-dir` 时看那个目录里的配置）；
4. 系统语言：台湾、香港、澳门的中文用繁体，其余中文用简体，别的语言一律用英文。

`--lang auto` 跳过环境变量，按配置与系统语言决定。帮助、错误、提示、进度与表格都随语言变化；不随语言变化的有：`--json` / `--jsonl` 的结构、键名与错误码，写进文件的内容，日志，参数解析器自带的英文字样（`Usage`、`Options`、`error: …`），以及 `config schema` 中键的说明（中文）。首次运行时附加文件限定词的默认值（中文系统为 `弹幕`，其他为 `danmaku`）按系统语言决定，不看 `--lang`。

```powershell
bili23 --lang en-US download --help
$env:BILI23_LANG = "en-US"; bili23 doctor
bili23 config set ui.language en-US
```

## 3. 命令

### 3.1 登录

| 命令 | 说明 |
|---|---|
| `bili23 login qr` | 在终端显示二维码，用哔哩哔哩手机客户端扫码并确认。二维码约 3 分钟过期，过期返回 4，重新运行即可 |
| `bili23 login cookie [--file <文件>]` | 导入 Cookie 文本（`SESSDATA=…; bili_jct=…; DedeUserID=…`）；省略 `--file` 或给 `-` 时从标准输入读 |
| `bili23 login status` | 联网核对登录状态（用户名、uid、是否大会员） |
| `bili23 logout` | 退出登录，删除本机保存的凭据 |

短信登录要在 WebView 中完成极验，CLI 不提供（P5）。

### 3.2 解析：`bili23 parse <链接…>`

列出来源与条目。链接可以是 13 类中的任意一类；`-` 表示从标准输入逐行读取。带标题的分享文案可以直接粘贴（`【标题】 https://b23.tv/…`），会取出其中的 B 站链接；一行里有几条链接就得到几个来源。

- 来源一行：标题、类别（投稿、番剧、收藏夹……）、UP 主、条目数，还有更多页时提示 `--load-all`；
- 条目按章节分组（`【章节标题】`），每条一行：**来源内的序号**（与 `--select` 的序号一致）、标题、时长、发布日期、可用性或角标、SourceKey；
- `--streams` 时每个条目下列出可选流：每档画质一行（编码、分辨率与帧率、预计大小），标出按当前偏好会选中的一档（`← 默认`），再列出音质；只能试看时提示。

```text
【官方 MV】Never Gonna Give You Up - Rick Astley  [投稿]  UP 主：索尼音乐中国  1 个条目
   1. 【官方 MV】Never Gonna Give You Up - Rick Astley  3:33  2020-01-01  bili:ugc:80433022:137649199
      1080P        AVC/HEVC        1920x1080@25       41.2 MiB  ← 默认
      720P         AVC/HEVC        1280x720@25        25.6 MiB
      音质：192K（默认）  132K  64K
```

| 选项 | 说明 |
|---|---|
| `--select <EXPR>` | 只列出被选中的条目（语法见第 4 节） |
| `--load-all [N]` | 列表类来源（空间、收藏夹、合集……）加载剩余页，至多 N 页（省略 N 为 100） |
| `--streams` | 同时列出前 4 个条目可选的画质、编码、分辨率、音质与预计大小 |

```powershell
bili23 parse https://www.bilibili.com/video/BV1GJ411x7h7
bili23 parse https://www.bilibili.com/bangumi/play/ss28324 --select "1-3"
bili23 parse https://space.bilibili.com/<mid> --load-all 5 --json
```

### 3.3 下载：`bili23 download <链接…>`

流程：解析 → 选择 → 需要时加载剩余页、展开 → 建任务（同一批中来源键重复的只建一个）→ **在前台运行到这一批全部结束** → 列出结果。合并、写附加内容、登记媒体库都自动完成。

终端中能看到：

- 没有登录（或登录已失效）、又要下载音视频流时，开始前在标准错误提示一行：只能下载未登录可看的画质（通常最高 480P），用 `bili23 login qr` 登录后再下载。只是提示，不会停下来询问；`--json` / `--jsonl` / `-q` 时不提示；
- 建任务后：`新建 N 个任务，保存到 <目录>`；有复用、替换的任务时另起一行说明（见下面"中断与续传"）；
- 每个任务开始下载时：`开始  标题  1080P AVC 1920x1080@30 / 192K → mp4，约 312.4 MiB`——**实际选中**的画质、编码、分辨率、音质、容器与预计大小。指定的画质不可选（例如不是大会员时的 4K）、指定的编码这一档没有、指定的音质不存在、只能试看时，下面各有一行"注意：……"；
- 进度条：当前任务的百分比、已下 / 总量、速度、剩余时间，后面是"已结束数 / 总数"、阶段（下载中、合并中、入库中）与标题；
- 结束后每个完成的任务一行：实际画质与**文件大小**，下一行是带扩展名的完整路径（覆盖时是实际写出的文件名，即原来的名字）；要了字幕或章节、但视频本来就没有时，下面有一行"注意：这个条目没有字幕"；
- 失败的在过程中逐条提示（标准错误）；跳过的只在汇总中列一次。汇总时补上还没提示过的，失败的写出原因与任务 ID，并给出出路：`task retry <ID>`、`task remove <ID>`，或改了选项直接重新运行 `download`；因库中已有而跳过的写出已有文件的位置。

**中断与续传**：Ctrl-C 后任务保持排队。**重新运行同一条命令**即可从断点继续——同一来源键已有没有结束的任务（排队、暂停、失败、等待决定）时：

- **这次的选项与它相同**（输出目录、画质 / 编码 / 音质、`--streams`、附加内容、后处理配置、查重策略）：不新建，直接复用它（暂停的继续、失败的重试，沿用断点），提示"接着运行 N 个没有结束的任务"；
- **选项不同**（例如换了 `-o` 或 `--quality`）：删除旧任务（连同它的临时文件），按这次的选项新建，提示"已删除旧任务，按这次的选项重新下载"。`--json` 的结果中 `replaced` 列出被删除的旧任务。

也可以运行 `bili23 task run` 续传全部排队的任务。

**建任务之前的检查**：输出目录建不出来或不能写（例如盘符不存在）、要下载音视频却找不到 FFmpeg 时，直接报错，不建任务、不联网下载。

| 选项 | 说明 |
|---|---|
| `-o, --dir <DIR>` | 输出目录；不给时用配置 `download.default_dir`，没有设置时用系统的"下载"目录（取不到时在联网之前报错，退出码 2） |
| `--select <EXPR>` | 默认 `auto`：链接指向某个条目（稿件、单集）时只下载它，列表类链接下载全部 |
| `--max-pages <N>` | 选择"全部"时，列表类来源至多加载多少页（默认 100） |
| `--limit <N>` | 最多建多少个任务 |
| `--quality <Q>` | 画质：`360p`、`480p`、`720p`、`1080p`、`1080p+`、`1080p60`、`4k`、`hdr`、`dolby_vision`、`8k` 等（不区分大小写），也可以写 qn 数字；不给时按配置的优先级取最高可用 |
| `--codec <C>` | `avc` / `hevc` / `av1`，或 codecid 数字 |
| `--audio <A>` | `64k` / `132k` / `192k` / `hi_res` / `dolby_atmos`，或 id 数字 |
| `--streams <S>` | `av` / `video-only` / `audio-only` / `none`（只下附加内容）；不给时按配置 `download.streams`（默认 `av`） |
| `--on-exists <A>` | 库中已有时怎么做：`skip` / `keep_both` / `replace`，见下表 |
| `-j, --jobs <N>` | 这次运行同时下载的任务数（1～10），只对这次生效，不写入配置；默认按配置 `download.max_concurrent_tasks`（1） |
| `--dry-run` | 只列出将要下载的条目（来源内的序号），不建任务 |
| `--danmaku [FORMATS]` | 下载弹幕：`xml` / `json` / `ass`，逗号分隔；不写格式时按配置 `extras.danmaku_formats`（没有设置时为 `ass`） |
| `--subtitles [FORMAT]`（别名 `--subtitle`） | 下载字幕：`srt` / `ass` / `lrc` / `txt` / `json`；不写格式时按配置 `extras.subtitle_format`（默认 `srt`） |
| `--subtitle-langs <LANGS>` | 只要这些语言的字幕，逗号分隔（接口的语言代码，不区分大小写），例如 `zh-CN,ai-zh`；写了它就会下载字幕；不给时按配置 `extras.subtitle_languages`（默认全部） |
| `--cover [FORMAT]` | 另存封面：`jpg` / `png` / `webp` / `avif`（由图片服务器转换）；不写格式时按配置 `extras.cover_format`（默认 `jpg`） |
| `--nfo`、`--metadata`、`--chapters` | NFO、JSON 元数据、嵌入章节 |
| `--no-merge` | 不合并，视频与音频各存一个文件（`标题.mp4` 与 `标题.m4a`）；不给时按配置 `postprocess.merge` |

附加内容参数只对这一次生效，覆盖配置 `extras.*` 中的对应项，没给的沿用配置（默认都不下载）。**只要附加内容、不要音视频**时加 `--streams none`，例如只下载 ASS 弹幕：`bili23 download <链接> --streams none --danmaku ass`。

格式写在参数后面（`--danmaku ass`）。`--danmaku`、`--subtitles`、`--cover` 后面紧跟的如果是链接或编号（`https://…`、`BV1…`、`ep…` 等），会被当作链接，格式按配置。

`--on-exists` 表达三种意图，套到"会询问"的各情形上（草案 03 §6.2）：

| 取值 | 已有相同版本 | 已有其他版本（画质、编码不同） | 已有的在无法访问的位置 |
|---|---|---|---|
| `skip` | 跳过 | 跳过 | 跳过 |
| `keep_both` | 另存一份 `名字 (1)` | 下载为新版本 | 另存一份 |
| `replace` | 旧文件移入回收站，新文件用原名 | 新版本完成后旧版本移入回收站 | 另存一份 |

旧写法仍然接受：`download_anyway`、`new_variant` 等同 `keep_both`，`overwrite` 等同 `replace`。

- **查重按条目，不分输出目录**（草案 03 §6：媒体库按来源键记录每个条目）：换一个 `-o` 再下载同一个视频，仍算"库中已有"。跳过时会写出已有文件的位置；确实要在新目录再要一份时用 `--on-exists keep_both`。

- 不给 `--on-exists` 时按配置 `library.dedup`（默认"询问"）：交互终端中，队列只剩等待决定的任务时按情形分组问一次；非交互时按跳过处理，退出码 9。
- 回收站失败时**不会**改为永久删除：任务以"完成（有警告）"结束，旧文件保留。
- 文件"以前下载过、现在不在了"时默认直接重新下载。

```powershell
bili23 download https://www.bilibili.com/video/BV1GJ411x7h7 -o D:\Downloads
bili23 download https://www.bilibili.com/bangumi/play/ep289986 -o D:\Downloads --quality 1080p --codec hevc
bili23 download https://www.bilibili.com/video/BV1HW1MzZERS -o D:\Downloads --select "1-3" --dry-run
bili23 download <链接> --danmaku ass --subtitles srt --cover png
bili23 download <链接> --streams none --danmaku ass
bili23 download <链接> -o D:\Downloads --on-exists keep_both
bili23 download <合集链接> --select all -j 3
```

默认的文件名按内置规则（草案 02 §9）：普通稿件 `标题.mp4`，分P `稿件标题/P01-分P标题.mp4`，番剧 `番剧名/集标题.mp4`，课堂 `课程名/课时标题.mp4` 等。临时文件在输出目录下的 `.bili23-tmp\`，合并完成后删除。

### 3.4 任务：`bili23 task …`

没有后台服务时，任务只在某个 `bili23` 进程前台运行期间推进；中断后任务保持"排队"，用 `task run` 续传，或重新运行同一条 `download` 命令（选项相同时复用原来的任务，见 3.3 节"中断与续传"）。

| 命令 | 说明 |
|---|---|
| `task list [--state <S>]… [--limit N] [--after <游标>]` | 列出任务：ID、状态、创建日期、进度或大小、标题；路径见 `task get`。上一个 `bili23` 被强行结束（没有经过 Ctrl-C 的落盘）时，残留的"下载中"等状态显示为 `queued（中断）`，用 `task run` 续传（状态：`queued`、`downloading`、`awaiting_decision`、`completed`、`completed_with_warnings`、`failed`、`skipped`、`paused`、`cancelled` 等） |
| `task get <ID>` | 一个任务的详情（含最终路径、失败原因、跳过原因、待回答的问题） |
| `task run [-j N]` | 运行库中全部排队的任务直到结束；同时解除风控暂停。`-j` 同 `download` |
| `task resume <ID…> \| --all` | 继续已暂停的任务，并在前台运行到结束。`resume`、`retry`、`keep-streams` 中被拒绝的任务写在同一份结果的 `rejected` 里（只在有拒绝时出现），退出码按失败算：全部被拒绝为 1，部分被拒绝一般为 6 |
| `task retry <ID…> \| --all` | 重试失败的任务，并在前台运行到结束 |
| `task keep-streams <ID…> \| --all` | 合并失败的任务不再合并：把已下载的视频流、音频流原样放到保存位置并登记到媒体库，不运行 FFmpeg、不重新下载（会重新取一次播放地址）。文件里没有来源标签，也没有嵌入封面、章节等。不是合并失败的任务会被拒绝；`--all` 只选合并失败的。不再查重：库里已有别的版本时照样保留，也不覆盖它 |
| `task pause / cancel <ID…> \| --all` | 暂停 / 取消（只改状态） |
| `task remove <ID…> \| --all` | 删除任务记录，**不删除任何文件** |
| `task resolve <ID…> \| --all --choice <A>` | 回答查重问题：`skip` / `keep_both` / `replace`（按各任务的情形换成具体动作，同 `--on-exists`；也接受 `download_anyway` / `new_variant` / `overwrite`）；回答后用 `task run` 运行 |

### 3.5 配置：`bili23 config …`

| 命令 | 说明 |
|---|---|
| `config get [KEY]` | 整份配置或一个点分键 |
| `config set KEY VALUE` | 值按 JSON 解析（`3`、`true`、`null`、`"x"`），解析不了时当作字符串；数组类的键可以写成逗号分隔（`ass,xml`，空字符串清空）；`null` 清除可选键。非法值报错，文件不变 |
| `config reset [KEY]` | 恢复默认值；省略 KEY 时重置整份配置（附加文件限定词保留） |
| `config schema` | 配置的 JSON Schema（全部键与说明） |
| `config naming-variables` | 列出命名规则可以用的变量与示例值；`--json` 另有适用的内容类型 |
| `config path` | 配置文件与各目录的位置 |
| `config export [-o 文件]` | 导出完整配置，**不含任何凭据** |
| `config import <文件>` | 用导出的配置替换现有配置（`-` 表示标准输入）：先迁移、校验，再备份现有的 `config.toml`，出错时现有配置不变。代理用户名与密码、附加文件限定词在文件里没有时沿用现有的；自定义命名规则不在配置里，绑定到本机没有的规则时改回内置规则 |
| `config proxy-password [--clear]` | 设置（或清除）手动代理的密码：从标准输入读一行，存进系统凭据库，不写进配置文件，重启后生效 |

常用的键：

| 键 | 说明 |
|---|---|
| `ui.language` | 界面语言：`auto`（跟随系统，默认）/ `zh-CN` / `zh-TW` / `en-US`，GUI 与 CLI 共用 |
| `download.default_dir` | 默认输出目录 |
| `download.max_concurrent_tasks` | 同时下载的任务数（1～10，默认 1：单个任务通常已能跑满带宽，P3 实测；批量时可以调大，或者只对一次运行用 `-j`） |
| `download.speed_limit_mib_s` | 限速（MiB/s；`null` 不限） |
| `postprocess.container` | `mp4` / `mkv` |
| `postprocess.merge` | 是否合并视频与音频（默认 `true`） |
| `postprocess.keep_original_streams` | 合并后另外保留原始流：`none` / `video` / `audio` / `both`，文件名为 `标题.video.m4s`、`标题.audio.m4s` |
| `postprocess.ffmpeg_source` / `postprocess.ffmpeg_dir` | `bundled` / `system` / `custom`（custom 时给目录） |
| `extras.danmaku_formats`、`extras.subtitles`、`extras.subtitle_format`、`extras.subtitle_languages`、`extras.cover`、`extras.cover_format`、`extras.nfo`、`extras.json_metadata` | 附加内容与默认格式 |
| `extras.embed_danmaku`、`extras.embed_subtitles`、`extras.embed_cover`、`extras.chapters` | 嵌入主文件的内容；弹幕与字幕只在 `postprocess.container = "mkv"` 时嵌入。是否另存文件由上一行决定，两者互不影响 |
| `extras.danmaku_style.*`、`extras.subtitle_style.*` | ASS 弹幕、字幕（包括嵌入的）的样式：字体、字号、描边、颜色、画面大小等，全部键见 `config schema` |
| `network.proxy.mode` / `network.proxy.url` | `system` / `disabled` / `manual`；manual 时先设 url 再设 mode |
| `library.dedup.same_variant` / `other_variant` / `missing` / `unreachable` | 查重的默认策略 |
| `library.watch` / `library.background_check` | 监听本地磁盘上的媒体库文件夹（默认开）、空闲时后台检查全部文件（默认关）。只在图形界面运行时有效，命令行不监听、不做后台检查 |

改了 `network.*` 等少数键要重启才生效，输出中会提示。

### 3.6 媒体库：`bili23 library …`

条目 ID 形如 `med_…`；来源键形如 `bili:ugc:<aid>:<cid>`、`bili:pgc:ep:<ep_id>`；文件与根目录的 ID 是数字。

| 命令 | 说明 |
|---|---|
| `library lookup <来源键…>` | 库内状态：`complete` / `partial` / `missing` / `unreachable` / 不在库中 |
| `library item <条目 ID 或来源键>` | 条目详情：各版本与文件、文件状态 |
| `library list [--limit N] [--after <游标>]` | 条目列表：ID、状态、首次登记日期、版本数、标题 |
| `library remove-root <根目录 ID>` | 移除没有文件记录的根目录，不删除磁盘上的文件夹 |
| `library works [--search <文字>] [--kind …] [--status …] [--sort added\|title\|uploader\|pubtime] [--reverse] [--offset N] [--limit N]` | 按作品列出：番剧的一季、合集、多P稿件、课程各为一项，其余条目单独成项 |
| `library refresh [--root <ID> \| --item <ID>… \| --work <作品 ID>…]` | 刷新元数据（标题、封面、简介、UP 主、分组），默认全部。同一稿件、同一季只请求一次；触发风控、连不上网络或磁盘已满时停下（退出码 1），已经更新的保留；某个文件写不进去时继续其余的，最后列出（退出码 1）。磁盘上只重写本程序写出、之后没有改过的 NFO 与 JSON，跳过的会列出；不改视频和文件名，不新增文件。取不到的条目保留原有信息 |
| `library probe <条目 ID 或来源键>` | 主文件的分辨率、编码、动态范围、帧率、码率、音轨、时长；内容不完整的标为可能损坏。需要 ffprobe（随包提供），找不到时退出码 7 |
| `library roots` | 根目录（下载时的输出目录会自动登记为根目录）。检查过后访问不了、而它所在的磁盘接在别的盘符时，提示现在的位置与更新命令；不自动更新 |
| `library check [--root <ID> \| --item <ID>…] [--force]` | 检查文件是否还在、能否访问 |
| `library verify [--root … \| --item …]` | 完整校验（读全部内容，较慢） |
| `library relocate <根目录 ID> <新位置> [--yes] [--force]` | 整个根目录搬家后重新指定；先抽样验证，非交互时要 `--yes` |
| `library undo-relocate <根目录 ID>` | 撤销上一次重新指定 |
| `library rename-root <根目录 ID> [名字]` | 给根目录起名 |
| `library find-moved <目录> [范围]` | 在目录中找回移动过的文件 |
| `library accept-changed <文件 ID…>` | 接受"已变更"文件的新内容 |
| `library remove <条目 ID…> [--files none\|trash\|permanent] [--yes]` | 删除记录；默认只删记录，`trash` 移入回收站，`permanent` 要 `--yes`。连同文件一起删时先核对：所在的文件夹没有接入、那个盘符现在是另一块盘，或者文件与登记时不一致，都不删文件，也保留记录，并写出原因（退出码 1）；确认是同一个文件后先 `library accept-changed` |
| `library reveal --item <ID> \| --file <ID>` | 在资源管理器中显示 |
| `library adopt <目录>` | 接管目录中已有的文件（只读扫描，不改动文件）：按同名的 JSON 元数据 / NFO 识别（3.x 写的 SourceKey、2.x 的 JSON 元数据、NFO 的 bvid 加弹幕 XML 的 cid）；没有附加文件的 3.x 产物按视频里记的来源键识别。画质与编码由文件内容推断，1080P 与 1080P 高码率分不出，记为 1080P。报告新登记、已在库中、没有认出、分P未确定的数量与可能损坏的文件 |

### 3.7 诊断与其他

| 命令 | 说明 |
|---|---|
| `bili23 doctor [--offline] --bundle <文件>` | 导出诊断包（zip）：自检结果、设置（不含凭据）、最近 7 个日志与崩溃报告。日志再脱敏一遍，用户目录换成 `~`；日志里仍可能有视频标题与链接，公开发送前先看一遍。写成功就退出 0，不看自检结果 |
| `bili23 doctor [--offline]` | FFmpeg 来源与版本、组件清单核对（缺组件时列出缺的是哪些）、ffprobe、四个目录是否可写、凭据库、数据目录是否被占用、代理、网络连通、检查更新；有"故障"项时退出 1。`--offline` 跳过最后两项 |
| `bili23 version [--check]` | 版本；`--check` 检查更新（只发版本号与语言，不带 Cookie） |
| `bili23 completions <shell>` | 生成补全脚本（`bash` / `zsh` / `fish` / `powershell` / `elvish`），例如 `bili23 completions powershell >> $PROFILE` |

### 3.8 AI 客户端：`bili23 mcp`（实验性）

`bili23 mcp` 是一个 [MCP](https://modelcontextprotocol.io/) 服务器，由 Claude Desktop、Claude Code、Cursor 等 AI 客户端启动，通过标准输入输出通信，不用手动运行。设计依据见 [ADR-010](adr/ADR-010-mcp-server.md)。

在客户端的 MCP 设置中，命令填 `bili23` 的完整路径，参数填 `mcp`。界面的"设置 › AI 助手"里有写好路径的配置，可以直接复制。多数客户端使用这样的配置：

```json
{
  "mcpServers": {
    "bili23": {
      "command": "C:\\路径\\bili23.exe",
      "args": ["mcp"]
    }
  }
}
```

| 选项 | 作用 |
|---|---|
| `--read-only` | 只提供查看类工具，不能创建或改动下载任务。也可以在配置中打开：`bili23 config set mcp.read_only true` |

- **能做什么**：解析链接、列出条目与可选清晰度、创建下载、暂停 / 继续 / 重试 / 取消任务、查询登录状态与媒体库，共 13 个工具。
- **不能做什么**：登录、改设置、指定保存位置、覆盖或删除已有文件。保存位置与命名沿用你的设置；库中已有的内容默认跳过。
- **历史记录与稍后再看**默认不允许读取；需要时运行 `bili23 config set mcp.allow_history true`。
- **隐私**：解析结果、任务列表和文件路径会发给你使用的 AI 服务。登录凭据与播放地址不会发出。
- **下载在这个进程里进行**：AI 客户端退出时进程随之结束，没有下完的任务保存进度，之后用 `bili23 task run` 或界面继续。
- **与界面一起用**：它只在有任务要下载时占用数据目录，全部结束约 1 分钟后释放。下载途中打开界面时，它保存进度并让出，由界面接着下载，一般几秒内完成。
  - 界面的 MCP 开关（`mcp.enabled`，默认关闭）打开时，所有调用都转给界面，新任务直接出现在下载列表里；界面关闭之后改由它自己执行，之前在界面里解析的结果要重新解析。
  - 开关没有打开、或者另一个 `bili23` 正在管理下载时，解析与查询照常，下载类工具会报错（`IO_ENGINE_BUSY`）。
- **打开开关**：在界面的"设置 › AI 助手"里打开"允许 AI 客户端连接正在运行的程序"，立即生效。它在本机的 `127.0.0.1:23360` 开放一个必须带令牌的端点；端口可以在那里改，被占用时会显示原因，不会自动换。令牌存在系统凭据库中，`bili23 mcp` 自己会读，不用填写。
- **直接连接**：不能启动本机程序、但支持 HTTP 的客户端可以直接连接这个端点，只在界面打开时可用。同一页有含令牌的配置可以复制；重新生成令牌后，旧的立即失效。
- **AppImage**：每次运行的路径都不一样，不能写进配置，请改用单独的命令行包。
- **登录与设置**：在界面或命令行中登录、换账号、改设置之后，下一次调用就生效；代理等需要重启的设置，要重新启动 AI 客户端。
- 日志写标准错误，级别仍由 `-v`、`-q` 决定。

## 4. 选择表达式（`--select`）

多个子句用**空格**分隔，表示取交集；`!子句` 表示排除；只有排除子句时从"已加载的全部"开始排除。

| 子句 | 含义 |
|---|---|
| `all` | 来源内全部条目，包括还没加载的页（下载时会先加载，至多 `--max-pages` 页） |
| `loaded` | 已加载的条目 |
| `target` | 链接指向的那个条目 |
| `1,3-5,8-` | 按来源内的全局序号 |
| `main` | 番剧正片（其他内容都算） |
| `section:2`、`section:"花絮"` | 按章节（序号或标题） |
| `page:1-3` | 按页码 |
| `source:2` | 只看第 2 个来源（一次给多个链接时） |
| `available` | 只留当前账号可以下载的：去掉失效、付费、充电专属的；大会员内容在大会员账号下保留 |
| `not-in-library` | 去掉媒体库中已经完整的 |

例：`"main available"`、`"1-10 !not-in-library"`、`"section:1"`。

## 5. 退出码

| 码 | 含义 |
|---|---|
| 0 | 成功 |
| 1 | 未分类错误（含数据目录被另一个 `bili23` 进程占用 `IO_ENGINE_BUSY`、配置无效、媒体库中没有这条记录） |
| 2 | 用法错误（参数、选择表达式、ID 格式、链接或 BV 号格式、输出目录建不出来或不能写；不带任何参数运行） |
| 3 | 网络错误 |
| 4 | 需要登录 / 非交互时的扫码登录 |
| 5 | 被风控拦截（412 等） |
| 6 | 一批任务中部分失败 |
| 7 | 找不到 FFmpeg 或 ffprobe（建任务之前、`library probe` 时检查），或后处理（FFmpeg）失败 |
| 8 | 资源不可用（下架、地区限制、付费、大会员专享） |
| 9 | 库中已有、已跳过，且没有给 `--on-exists` |
| 130 | 被中断（Ctrl-C） |

`bili23 --help` 的末尾也列出这张表。BV 号在本地校验（`BV1` 加 9 位，共 12 位），格式不对时不请求接口，直接报"BV 号格式不对"（2）。

一批任务的规则（W22）：有失败的任务为 6；但**全部**任务都失败、且错误的退出码相同时用那个退出码（例如唯一的任务合并失败为 7）。

## 6. 中断、并发与风控

- **Ctrl-C** 一次：停止运行中的任务，以"排队"状态落盘（至多等 10 秒，不是"暂停"，所以 `task resume` 对它们无效），退出 130；再按一次立即退出。之后重新运行同一条命令，或 `bili23 task run` 续传（终端中会提示）。
- **同一数据目录同一时间只能有一个 `bili23` 在运行任务或改媒体库**（锁文件 `data\engine.lock`）。另一个进程中的查询（`task list`、`library lookup`、`config get`、`doctor`）不受影响；写操作报 `IO_ENGINE_BUSY` 并给出对方的 PID。
- **风控**：任一请求遇到 412 时，自动翻页与下载队列都暂停派发（正在下载的会下完），`download` / `task run` 结束并返回 5；稍后用 `bili23 task run` 继续。遇到 `-509`（请求过频）时自动降速 60 秒，不需要处理。未登录访问个人空间等页面时较容易被风控，登录后通常正常。

## 7. 日志与崩溃报告

- 日志在数据目录的 `logs\bili23-cli.YYYY-MM-DD.log`，按天滚动，保留 14 天；环境变量 `BILI23_LOG`（例如 `debug`）可以调整级别。Cookie、`SESSDATA`、带签名的地址参数、代理密码在写出前都会被替换为 `***`。
- 程序内部错误时在同一目录写 `crash-<时间>.txt`（保留 10 份），终端提示路径；不联网上报。

## 8. 建议的验收步骤

```powershell
$d = "D:\tmp\bili23-check"
bili23 --data-dir $d doctor
bili23 --data-dir $d login qr
bili23 --data-dir $d parse https://www.bilibili.com/video/BV1HW1MzZERS --streams
bili23 --data-dir $d download https://www.bilibili.com/video/BV1HW1MzZERS --select "1-2" -o $d\out
bili23 --data-dir $d library lookup <上一步输出中的来源键>
bili23 --data-dir $d download https://www.bilibili.com/video/BV1HW1MzZERS --select "1-2" -o $d\out --non-interactive
bili23 --data-dir $d download https://www.bilibili.com/video/BV1HW1MzZERS --select "1-2" -o $d\out
bili23 --data-dir $d --json task list
bili23 --data-dir $d logout
```

第 3 步应看到每个分P的时长、日期与可选画质表；第 4 步每个分P开始时打印实际选中的画质与预计大小，结束后列出文件大小与完整路径。第 6 步应全部跳过并退出 9，并写出已有文件的位置；第 7 步在终端中会按情形询问一次。下载中途按一次 Ctrl-C，再运行同一条命令应提示"接着运行"并从断点继续；换一个 `-o` 再运行，应提示"已删除旧任务，按这次的选项重新下载"。

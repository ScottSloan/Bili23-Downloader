# 调研 R1：2.x 字段字典及 3.x 处置

| 项 | 内容 |
|---|---|
| 状态 | 调研稿 v0.1（供 P1 DTO / config schema v1 评审使用） |
| 日期 | 2026-11-28 |
| 参照 | 2.x 仓库 `D:\Projects\Python\Bili23_Downloader_V2.2`，分支 `refactor/quality-baseline` @ `492b87eb`（只读）。2026-12-04 起 3.x 的对照基准是 v2.22.0（`bef5a5ec`，2.x 的最后一个版本），`492b87eb..v2.22.0` 的改动见 porting-ledger 第 22～29 行；本文涉及的配置项中，v2.22.0 去掉了地区（`area`）并把国内 / 海外两份 CDN 节点表合并为 `cdn_server_list`（ledger 第 22 行），新增"未登录下载确认"的开关（第 24 行），正文没有改动 |
| 关联 | Plan 7.1–7.7；ADR-002（不继承 2.x 数据）、ADR-003（存储 / 代理 / Cookie）、ADR-004（crate 划分）、ADR-006（DTO / 配置接口）；设计草案 01（ParseSession）、02（命名模板）、03（媒体库 L1） |

## 0. 说明与图例

**定位**：3.x 不迁移 2.x 的配置、task.db 和下载记录（ADR-002）。本文**不是兼容清单**，而是设计输入：把 2.x 的每个字段的真实语义（包括多义、死字段、隐式约定）摊开，再给出它在 3.x 模型中的去向，供 P1 定 DTO 和配置 schema 时逐项核对。唯一的例外是“接管已有文件”（ADR-002 §3、草案 03 §9）：它要读 2.x 写出的 JSON / NFO，表 1.3 的字段名就是 2.x JSON 元数据的键名（见重点发现 13）。

**覆盖范围与计数**

| 组 | 2.x 来源 | 条目数 |
|---|---|---|
| 表 1 TaskInfo | `src/util/download/task/info.py`：Basic 5、File 9、Episode 54、Download 18、Options 16、Naming 3 | 105 |
| 表 2.1 TreeItem 字段 | `src/util/parse/episode/tree.py`（含基类 3 个、`dyn_time` 派生属性 1 个） | 35 |
| 表 2.2 Attribute 位 | `tree.py:65-92` | 19 |
| 表 2.3 `to_dict()` 键 | `tree.py:282-320`（20 个固定键 + `uploader_info` + 会员购 4 键） | 25 |
| 表 2.4 `related_titles` 子键 | 各 `episode/*.py` | 6 |
| 表 2.5 EpisodeData 附加字段 | 各 parser 写入 `EpisodeData.table` 的键 | 25 |
| 表 3 配置项 | `src/util/common/config.py:332-504`，11 个分组 | 109 |

**处置取值**（每行只取一个主处置，新名或落点写在“3.x 落点”列）：

| 处置 | 含义 |
|---|---|
| 保留 | 同名、同语义进入 3.x |
| 改名 | 语义不变，换名字（新名在落点列） |
| 合并到 X | 与其他字段合成一个 3.x 字段 |
| 拆分为 X+Y | 一个 2.x 字段在 3.x 中由多个字段表达 |
| 结构化 | 由字符串、位标记、哨兵值改为带类型的结构（如 badge → availability） |
| 移入 X | 换到另一个 3.x 概念上（Source / MetadataSnapshot / Variant / FileEntry / NamingRule / Config 分组 / UiPrefs …） |
| 废弃 | 3.x 不再需要，给出理由 |
| 待定 | 需要评审拍板 |

**3.x 概念速查**（均来自现有文档；带“提议”的是本文为便于落表而起的名字，以 P1 定稿为准）

| 记号 | 出处 | 说明 |
|---|---|---|
| `Source` / `Source.kind` / `Source.context` | 草案 01 §2、§3.2 | 解析会话中的一条输入；`kind` 为来源类型；`context`（提议）存来源级信息，如收藏夹名、空间 UP 主、歌单名 |
| `Item` / `Group::*` | 草案 01 §3 | 条目节点 / 分组节点；`Item.titles`、`Item.availability`、`Item.flags`、`Item.resolution`、`Item.library_state` 等 |
| `MetadataSnapshot(archive / season / course)` | 草案 01 §2 | 按稿件 / 季 / 课程分层的不可变元数据，Item 经 `meta_ref` 引用 |
| `SourceKey` | 草案 01 §3.3、草案 03 | 条目业务身份，如 `bili:ugc:{aid}:{cid}` |
| `Task` / `Task.options` / `Task.naming` / `Task.output` / `Task.streams` / `Task.state` | ADR-003 `tasks.db`；草案 02 §7（提议名） | 任务过程记录；`options` 为下载选项快照，`naming` 为规则 AST 快照，`output` 为预览路径 / 最终路径 / 产物组基名，`streams` 为取流计划与续传状态 |
| `TaskProgress` 事件 | ADR-006 §4 | 进度类事件，节流推送，不落盘 |
| `MediaItem` / `MediaGroup` / `Variant` / `Variant.profile` / `FileEntry` / `LibraryRoot` | 草案 03 §2 | 媒体库实体 |
| `NamingRule` / 变量 `var:x` / `naming.bindings` | 草案 02 §2、§4 | 命名规则 AST、变量目录中的变量、上下文到规则的绑定 |
| `Config.<分组>.<键>` | ADR-003 §4（TOML）、ADR-006（`config.*`） | 3.x core 配置；分组名为本文提议（见 §3.0） |
| `UiPrefs` | ADR-008 前端职责 | 纯前端偏好，不进 core 配置（持久化位置待定，见冲突 C9） |
| `CookieStore` / 凭据库 | ADR-003 §2、ADR-002 §1 | 按账号的 Cookie 存储；敏感部分在系统凭据库 |

**crate 列**取 ADR-004：`domain` / `naming` / `store` / `platform` / `api` / `download` / `media` / `library` / `app`，以及 `前端`（`apps/gui/` 下的前端，目录名在 P5 定；P0 空壳为 `apps/gui/shell-web/`）。配置项的 schema 与持久化都在 `store`，crate 列写的是**语义归属 / 消费方**。

行号写法：同一表内首行给出完整文件名，后续行的 `:N` 指同一文件。

---

## 1. TaskInfo（`src/util/download/task/info.py`）

背景事实：
- 每条任务以 `dumps(task_info.to_dict())` 整体存进 task.db 的 `data` 列（`db.py:280-287`），另有 `hash_id` 列用于去重（`hash_id.py:21-93`）。
- `InfoBase.from_dict` 只认 dataclass 声明过的键，其余**静默丢弃**（`info.py:11-16`）。建任务时 `TreeItem.to_dict()` 与 EpisodeData 合流后的 dict（`manager.py:149-173`）里有许多键因此没有进入任务（见重点发现 1）。
- 3.x 中 `tasks.db` 只记录过程，结果登记进 `library.db`（ADR-003、草案 03 §7）。下表中“过程字段”归 download/store，“结果字段”归 library。

### 1.1 Basic（5）

| # | 字段 | 类型 / 默认 | 2.x 位置 | 2.x 语义 | 3.x 处置 | 3.x 落点 | crate |
|---|---|---|---|---|---|---|---|
| B1 | task_id | str / "" | info.py:20 | uuid4 字符串（`manager.py:86`） | 改名 | `Task.task_id: TaskId`（`tsk_` 前缀 + UUIDv7，ADR-006 §3） | domain / store |
| B2 | cover_id | str / "" | :21 | 封面缓存键，由封面 URL 派生（`manager.py:87`） | 废弃 | 封面缓存键由 core 按 `hash(url)+尺寸档位` 计算（草案 01 §7），任务只存 `cover_url`（E6） | — |
| B3 | show_title | str / "" | :22 | 下载列表显示的标题，= 条目 `title` | 改名 | `Task.title`（建任务时的快照） | domain |
| B4 | created_time | int / 0 | :23 | 建任务时间，**毫秒**（`manager.py:89`，`get_timestamp_ms`） | 改名 | `Task.created_at`（统一为带时区的时间点，单位不再混用） | domain / store |
| B5 | completed_time | int / 0 | :24 | 完成时间，**秒**（`merger.py:367`，`get_timestamp`） | 拆分为 `Task.finished_at` + `Variant.completed_at` | 过程侧记任务结束时间；结果侧记变体交付时间（草案 03 §2） | store / library |

### 1.2 File（9）

| # | 字段 | 类型 / 默认 | 2.x 位置 | 2.x 语义 | 3.x 处置 | 3.x 落点 | crate |
|---|---|---|---|---|---|---|---|
| F1 | name | str / "" | info.py:28 | 文件基名（不含扩展名），命名格式化后的最后一段（`manager.py:222`） | 合并到 `Task.output.base` | 产物组基名“目录 + stem”（草案 02 §6）；预览路径与最终路径两阶段（草案 02 §7.2） | naming / store |
| F2 | download_path | str / "" | :30 | 建任务时固化的下载根目录（`manager.py:115`） | 拆分为 `Task.output.root_dir` + `FileEntry.root_id` | 任务侧固化目录；入库后转成 LibraryRoot + 相对路径（草案 03 §5.1） | download / library |
| F3 | folder | str / "" | :31 | 相对下载根目录的子目录（`manager.py:223`） | 合并到 `Task.output.base` | 入库后为 `FileEntry.rel_path` 的目录部分 | naming / library |
| F4 | video_file_ext | str / "" | :33 | 视频流文件扩展名（m4s / mp4 / flv） | 拆分为 `Task.streams[].ext` + `Variant.profile.container` | 中间流扩展名归任务；成品扩展名体现在 profile 与 FileEntry 路径 | download / library |
| F5 | audio_file_ext | str / "" | :34 | 音频流扩展名；m4a 转 mp3 成功后被改写（`merger.py:44-148`） | 拆分为 `Task.streams[].ext` + `Variant.profile.container` | 同上 | download / library |
| F6 | merge_file_ext | str / "" | :35 | 合并产物扩展名（mp4 / mkv） | 移入 `Variant.profile.container` | 主文件 `FileEntry(role=Main)` 的路径自带扩展名 | library |
| F7 | relative_files | list[str] / [] | :37 | 下载中的临时文件清单，合并完成或取消时**逐个删除**（`merger.py:325-330`） | 改名 | `Task.intermediate_files`；只在任务域管理，不登记媒体库（草案 03 §2） | download / store |
| F8 | additional_files | list[str] / [] | :42 | 附加产物（弹幕 / 字幕 / 封面 / 元数据）相对路径，仅用于“打开文件位置”（#507） | 移入 `FileEntry` | 按 `role`（Danmaku / Subtitle / Cover / Nfo / InfoJson）关联到 Variant（草案 03 §2） | library |
| F9 | subtitle_track_list | list[dict] / [] | :47 | 待嵌入字幕轨 `{file, title, language, kind}`，Merger 据此拼 FFmpeg 命令 | 拆分为 `Task` 内的嵌入计划 + `Variant.embedded[]` | 嵌入计划给 media 生成命令；嵌入后只在 `embedded[]` 记录，不登记为独立文件（草案 03 §12-5） | media / library |

### 1.3 Episode（54）

> 2.x 的 Episode 段是“扁平大杂烩”：条目标识、层级标题、季级元数据、来源上下文、码流结果混在一起。3.x 按**归属层级**拆开：条目级 → `Item`；稿件 / 季 / 课程级 → `MetadataSnapshot`；来源级 → `Source.context`；码流结果 → `Variant.profile`。任务建立时由 app 把这些层级“拍平”成命名变量（草案 02 §4）和元数据输出所需的数据。

**标识与内容类型**

| # | 字段 | 类型 / 默认 | 2.x 位置 | 2.x 语义 | 3.x 处置 | 3.x 落点 | crate |
|---|---|---|---|---|---|---|---|
| E1 | attribute | int / 0 | info.py:51 | Attribute 位组合（表 2.2），决定命名类型、取流分支、hash_id 分支 | 拆分为 `content_kind` + `shape` + `Source.kind` + `flags` | 见表 2.2；命名上下文由 naming 按“形态 > 来源 > 结构”派分（草案 02 §4.3） | domain |
| E2 | aid | int / 0 | :53 | 稿件 avid | 保留 | `SourceKey`（`bili:ugc:{aid}:{cid}`）、`MetadataSnapshot(archive)`；变量 `var:aid` | domain |
| E3 | bvid | str / "" | :54 | BV 号；元数据阶段二次请求标签、简介用（`metadata.py:96,110`）；NFO uniqueid | 保留 | `Item.bvid`（展示 / 链接）；NFO `uniqueid type=bvid` | domain / media |
| E4 | cid | int / 0 | :55 | 分P cid | 保留 | `SourceKey` 组成部分；变量 `var:cid` | domain |
| E5 | sid | int / 0 | :56 | 音频 au 号（仅音频） | 改名 | `audio_sid`（类型化 ID；SourceKey `bili:audio:{sid}`）。改名是为避开合集 / 系列列表的 `sid` 参数（草案 01 §8） | domain |
| E6 | cover | str / "" | :57 | 条目封面 URL：任务列表封面、封面下载、NFO thumb | 改名 | `Item.cover_url`；`Task` 中保留快照 | domain |
| E7 | ep_id | int / 0 | :58 | 番剧 / 课堂单集 ID；在空间列表中实为 season_id（`space.py:30`） | 结构化 | 类型化 `PgcEpId` / `CheeseEpId`，进 SourceKey（`bili:pgc:ep:{}` / `bili:cheese:ep:{}`）；“借字段存别的 ID”的用法废弃 | domain |

**时间与序号**

| # | 字段 | 类型 / 默认 | 2.x 位置 | 2.x 语义 | 3.x 处置 | 3.x 落点 | crate |
|---|---|---|---|---|---|---|---|
| E8 | pubtime | int / 0 | :59 | 发布时间（秒），0 表示缺失，但会渲染成 1970（草案 02 §1-3） | 结构化 | `Item.times.published: Option<Time>`；变量 `var:pub_time` / `var:pub_ts` | domain / naming |
| E9 | favtime | int / 0 | :60 | 收藏时间；稍后再看中存的是“加入时间”（`watch_later.py:36`） | 结构化 | `Item.times.added: Option<Time>`；变量 `var:fav_time` / `var:fav_ts` | domain / naming |
| E10 | viewtime | int / 0 | :61 | 最近观看时间（历史记录） | 结构化 | `Item.times.watched: Option<Time>`；变量 `var:last_watched_time` / `var:last_watched_ts` | domain / naming |
| E11 | number | str / "" | :62 | 编号策略的结果（`manager.py:255-270`）：全局递增计数、指定起始号或解析列表序号，可能是 int，也可能是文本标签（`file_name.py:126-133`） | 拆分为 `order` + `index_in_group` + `episode_number` | 变量 `var:number` 是别名，指向哪一个由 `NamingRule.options` 的编号策略决定（草案 02 §4.2）；跨解析的全局计数见冲突 C2 | naming / domain |
| E12 | part_number | int / 0 | :63 | 分P页码；单P为 0 | 保留 | `Item.part_number: Option<u32>`；变量 `var:p`（单P为 None） | domain / naming |
| E13 | episode_number | int / 0 | :64 | 番剧：正片集号（跳过“预告”，`bangumi.py:107-111`）；课堂：跨章节流水号（`cheese.py:62`）；会员购：sectionIndex（`lesson.py:91`） | 保留 | `Item.episode_number`。番剧以外的语义需在 P2 定义（见冲突 C6） | domain |

**层级标题**（2.x 由 `related_titles` 合流而来，见表 2.4）

| # | 字段 | 类型 / 默认 | 2.x 位置 | 2.x 语义 | 3.x 处置 | 3.x 落点 | crate |
|---|---|---|---|---|---|---|---|
| E14 | leaf_title | str / "" | :66 | 条目自身标题，建任务时由 `title` 复制（`manager.py:156`） | 保留 | 数据为 `Item.title`；变量 `var:leaf_title` | domain / naming |
| E15 | parent_title | str / "" | :67 | 多P稿件标题（含合集中的多P） | 移入 `Item.titles.parent` | 变量 `var:parent_title` | domain |
| E16 | source_title | str / "" | :68 | 来源列表名：歌单名、每周必看的期名，或“历史记录”“稍后再看”这类**界面译文**（`history.py:24`、`list_base.py:56`） | 移入 `Source.context.title` | 投影为 `Item.titles.source`；固定标签改为稳定代码，由前端翻译 | domain / app |
| E17 | section_title | str / "" | :69 | 章节标题；UGC 合集只有分节数 > 1 时才填（`video.py:166,199`） | 移入 `Item.titles.section` | 另加 `section_count` / `section_index` / `index_in_section`（草案 02 §4.2，#319） | domain / naming |
| E18 | collection_title | str / "" | :70 | UGC 合集名；合集列表来源由 EpisodeData 写入（`list.py:24`） | 移入 `Item.titles.collection` | 变量 `var:collection_title` | domain |
| E19 | series_title | str / "" | :71 | 番剧系列名（EpisodeData，`bangumi.py:128`）；课堂 / 会员购为课程名（related_titles） | 移入 `Item.titles.series` | 番剧取 `MetadataSnapshot(season)` | domain |
| E20 | season_title | str / "" | :72 | 番剧季名；会员购为课程名（`lesson.py:95`） | 移入 `Item.titles.season` | 变量 `var:season_title` | domain |
| E21 | episode_title | str / "" | :73 | 仅番剧 / 课堂 / 会员购：= `title`（`manager.py:159-160`） | 合并到 `Item.title` | 变量 `var:episode_title` 由 naming 按 `content_kind` 从 `Item.title` 派生，不单独存储 | naming |

**稿件 / 季 / 课程级元数据**

| # | 字段 | 类型 / 默认 | 2.x 位置 | 2.x 语义 | 3.x 处置 | 3.x 落点 | crate |
|---|---|---|---|---|---|---|---|
| E22 | areas | list[str] / [] | :75 | 番剧地区（`bangumi.py:136`），NFO `<country>` | 移入 `MetadataSnapshot(season).areas` | — | domain / media |
| E23 | actors | str / "" | :76 | 番剧演员原文（`bangumi.py:146`） | 移入 `MetadataSnapshot(season).actors` | 是否解析为列表：待定（P2 看接口格式） | domain |
| E24 | description | str / "" | :77 | 简介：稿件 desc / 番剧 evaluate / 课堂 subtitle；元数据阶段还会重新请求并覆盖（`metadata.py:109-121`，#498） | 移入 `MetadataSnapshot.description` | 按层级存放；不再在任务里被覆盖 | domain / api |
| E25 | episode_plot | str / "" | :78 | 单集剧情。番剧为拼接的“《季名》集名”（`bangumi.py:74`），课堂为“play_way_subtitle · subtitle”（`cheese.py:60`），会员购为章节名（`lesson.py:89`） | 改名 | `Item.plot`，只存原始文本；NFO 需要的拼接由 media 在生成时完成 | domain / media |
| E26 | uploader | str / "" | :79 | UP 主名；音频来自条目级 `author`（`audio.py:49`） | 结构化 | `uploader: { mid, name, face_url }`，默认在 `MetadataSnapshot(archive / season / course)`；音频为条目级（冲突 C7）；变量 `var:uploader` | domain |
| E27 | uploader_uid | int / 0 | :80 | UP 主 mid | 合并到 `uploader.mid` | 变量 `var:uploader_uid` | domain |
| E28 | uploader_face | str / "" | :81 | 头像 URL，仅 NFO 使用（`metadata_nfo.py:110`） | 合并到 `uploader.face_url` | — | domain |
| E29 | premiered | int / 0 | :82 | 首播 / 发行时间。番剧解析 publish.pub_time 字符串；课堂用正则在整个 JSON 里找第一个 release_date（`cheese.py:113-122`） | 移入 `MetadataSnapshot(season / course).premiered: Option<Time>` | 课堂的正则取法要在 P2 换成明确字段 | domain / api |
| E30 | poster | str / "" | :83 | 季 / 课程海报 URL，下载为共用的 `poster.jpg`（`metadata.py:85-93`） | 移入 `MetadataSnapshot(season / course).poster_url` | 产物为 `MediaGroup` 的 `FileEntry(role=Poster)`（草案 03 §2） | domain / library |
| E31 | season_id | int / 0 | :84 | 番剧 / 课堂 season；会员购写的是 lessonId（`lesson.py:117`）；NFO `uniqueid type=season_id` | 结构化 | 类型化 ID，进 MediaGroup 键 `bili:pgc:season:{}` / `bili:cheese:season:{}`；会员购的挪用废弃 | domain / library |
| E32 | season_number | int / 0 | :85 | 季序号 = seasons 列表下标 + 1；找不到时函数隐式返回 None（`bangumi.py:157-162`） | 保留 | `MetadataSnapshot(season).season_number: Option` | domain |
| E33 | styles | list[str] / [] | :86 | 风格标签。番剧会额外追加界面译文“Bilibili {类别}”（`bangumi.py:142`），课堂 / 会员购写死“Bilibili 课堂” | 移入 `MetadataSnapshot.styles` | 只存原始值；NFO genre 的附加项由 media 按稳定文本生成 | domain / media |
| E34 | rating | float / 0.0 | :87 | 番剧评分 | 结构化 | `MetadataSnapshot(season).rating: Option<{ score, votes }>` | domain |
| E35 | rating_votes | int / 0 | :88 | 评分人数 | 合并到 `rating.votes` | — | domain |
| E36 | tid | int / 0 | :89 | 旧版分区 ID | 结构化 | `MetadataSnapshot(archive).zone: { tid, tid_v2 }` | domain |
| E37 | tid_v2 | int / 0 | :90 | 新版分区 ID | 合并到 `zone.tid_v2` | — | domain |
| E38 | url | str / "" | :91 | 条目播放页 URL；下载时作为 Referer（`downloader.py:1033,1503`）；任务列表“重新解析”入口（`list_view.py:226`） | 保留 | `Item.url`；`Task` 中保留快照；Referer 由 api 按 SourceKey 生成，不再依赖它 | domain / api |
| E39 | duration | int / 0 | :92 | 时长（秒）；互动视频节点固定为 0（`dynamic.py:146`） | 改名 | `Item.duration_secs: Option<u32>`（未知为 None） | domain |
| E40 | tags | list[str] / [] | :93 | 视频标签，元数据阶段另发请求填入（`metadata.py:95-107`，#494） | 移入 `MetadataSnapshot(archive).tags` | L2“刷新元数据”时获取 | api / library |
| E41 | new_ep_status | bool / False | :94 | **没有任何写入方**；NFO 的连载状态分支（`metadata_nfo.py:174`）永远不触发 | 废弃 | 死字段。L2 如需“连载 / 完结”，从 season 接口重新取（待定） | — |

**来源上下文**（2.x 通过 EpisodeData 继承到二次解析的结果上）

| # | 字段 | 类型 / 默认 | 2.x 位置 | 2.x 语义 | 3.x 处置 | 3.x 落点 | crate |
|---|---|---|---|---|---|---|---|
| E42 | favorites_name | str / "" | :97 | 收藏夹名（`favlist.py:19`） | 移入 `Source.context`（收藏夹） | 变量 `var:favorites_name` | domain / app |
| E43 | favorites_id | int / 0 | :98 | 收藏夹 ID | 移入 `Source.context` | 变量 `var:favorites_id` | domain |
| E44 | favorites_owner | str / "" | :99 | 收藏夹所有者昵称 | 移入 `Source.context` | 变量 `var:favorites_owner` | domain |
| E45 | favorites_owner_id | int / 0 | :100 | 收藏夹所有者 mid | 移入 `Source.context` | 变量 `var:favorites_owner_id` | domain |
| E46 | space_owner | str / "" | :101 | 空间 UP 主昵称（`space.py:20`） | 移入 `Source.context`（空间） | 变量 `var:space_owner` | domain |
| E47 | space_owner_id | int / 0 | :102 | 空间 UP 主 mid | 移入 `Source.context` | 变量 `var:space_owner_id` | domain |

**会员购课程**（该类课程没有 aid / cid / ep_id）

| # | 字段 | 类型 / 默认 | 2.x 位置 | 2.x 语义 | 3.x 处置 | 3.x 落点 | crate |
|---|---|---|---|---|---|---|---|
| E48 | course_id | int / 0 | :105 | courseId，**课程级**，同一课程所有小节相同（`lesson.py:81`） | 保留 | MediaGroup 键 `bili:lesson:course:{id}`；SourceKey 组成部分 | domain |
| E49 | lesson_id | int / 0 | :106 | lessonId，小节上有则取小节值，否则取课程值（`lesson.py:82`） | 待定 | 是否进 SourceKey 由 P2 接口调研决定（草案 01 §12-5） | domain |
| E50 | item_id | int / 0 | :107 | 商品 itemId，**课程级**（`lesson.py:83`） | 保留 | 取流参数（`parse_worker.py:225-228`） | domain / api |
| E51 | section_id | int / 0 | :108 | 小节 sectionId，**唯一能区分小节的 ID**（`lesson.py:84`） | 改名 | `lesson_section_id`（草案 02 §4.2），必须进 SourceKey（冲突 C1） | domain / naming |

**码流结果**（下载开始、选定码流后才写入，`manager.py:648-665`）

| # | 字段 | 类型 / 默认 | 2.x 位置 | 2.x 语义 | 3.x 处置 | 3.x 落点 | crate |
|---|---|---|---|---|---|---|---|
| E52 | video_quality | str / "" | :111 | 实际画质的**界面译文**（`Translator.VIDEO_QUALITY`），会进入文件名 | 移入 `Variant.profile.video.quality` | 存稳定代码；变量 `var:video_quality`，`eval_stage = on_stream_selected`（草案 02 §4.1） | download / library / naming |
| E53 | audio_quality | str / "" | :112 | 实际音质的界面译文 | 移入 `Variant.profile.audio.quality` | 同上 | download / library / naming |
| E54 | video_codec | str / "" | :113 | AVC / HEVC / AV1 | 移入 `Variant.profile.video.codec` | 同上 | download / library / naming |

### 1.4 Download（18）

| # | 字段 | 类型 / 默认 | 2.x 位置 | 2.x 语义 | 3.x 处置 | 3.x 落点 | crate |
|---|---|---|---|---|---|---|---|
| D1 | type | int / 0 | info.py:118 | DownloadType 位：VIDEO / AUDIO / DANMAKU / SUBTITLE / COVER / METADATA / CHAPTER（`enum.py:139-146`）；会员购会被强制去掉附加位（`manager.py:124-127`） | 结构化 | `Task.options.deliverables { streams, danmaku, subtitle, cover, metadata, chapters }`；`Variant.profile.kind` 由它与实际结果派生 | domain |
| D2 | media_type | int / 0 | :119 | MediaType：DASH / MP4 / FLV / M4A（`parse_worker.py:155-158`） | 改名 | `Task.streams.format` | download |
| D3 | speed | int / 0 | :122 | 瞬时速度（B/s） | 移入 `TaskProgress` 事件 | 不落盘（ADR-006 §4 节流） | download / app |
| D4 | progress | int / 0 | :123 | 百分比 | 移入 `TaskProgress` 事件 | 由已下载 / 总量派生，不落盘 | download / app |
| D5 | total_size | int / 0 | :124 | 总字节数 | 移入 `Task.streams[].size` | 续传需要，落盘 | download / store |
| D6 | downloaded_size | int / 0 | :125 | 已下载字节数 | 移入 `Task.streams` 续传状态 | 由分片状态派生；进度事件中带出 | download |
| D7 | status | int / 0 | :126 | DownloadStatus：0 排队、1 解析、2 下载、3 暂停、4 完成、5 等待 FFmpeg、6 合并、7 转换、8 附加处理、100 失败（`enum.py:120-134`） | 结构化 | `Task.state` 状态机；失败带 `CoreError`（ADR-006 §6）；另加“已入库”标记（草案 03 §7） | domain / download |
| D8 | video_quality_id | int / 0 | :129 | 画质偏好；200 = 自动（`runtime.py:60`）；取流后改写为实际值 | 拆分为 `Task.options.stream_pref.video_quality` + `Variant.profile.video.quality` | 偏好用 `Option`（None = 按优先级自动），不再用哨兵值 200 | domain / api / library |
| D9 | audio_quality_id | int / 0 | :130 | 音质偏好；30300 = 自动 | 拆分为 `stream_pref.audio_quality` + `Variant.profile.audio.quality` | 同上 | domain / api / library |
| D10 | video_codec_id | int / 0 | :131 | 编码偏好；20 = 自动 | 拆分为 `stream_pref.video_codec` + `Variant.profile.video.codec` | 同上 | domain / api / library |
| D11 | queue | list[str] / [] | :133 | 待下载的 file_key 列表，只在首次解析时设置（`downloader.py:689-690`） | 移入 `Task.streams` | 续传状态的一部分 | download / store |
| D12 | files | dict / {} | :134 | 每个 file_key 的分片状态：`chunks_list`、`total_chunks`、`finished_chunks`、`chunk_offsets`、`file_size`、`md5`、`md5_failures`（`downloader.py:1461-1473`） | 结构化 | `Task.streams[].segments`（分片表）+ `integrity { etag_md5, failures }` | download / store |
| D13 | merge_video_audio | bool / False | :137 | 是否合并音视频（建任务时固化） | 移入 `Task.options.postprocess.merge` | — | domain / media |
| D14 | keep_original_files | bool / False | :138 | 合并后是否保留原始流 | 合并到 `Task.options.postprocess.keep_original_streams` | 与 O16 合成 None / Video / Audio / Both；结果记入 `Variant.profile.original_files` | domain / media |
| D15 | video_parts_count | int / 0 | :140 | FLV 多段视频的段数（`video_info.py:136`） | 废弃 | 由 `Task.streams.segments` 的长度派生 | — |
| D16 | info_label | str / "" | :143 | 列表上显示的界面译文（“1080P”、“MP4”、“Audio”、“附加文件”，`downloader.py:673,1479-1489`），会落盘 | 废弃 | 前端由 `Task.options` / `Variant.profile` 自行生成文案 | 前端 |
| D17 | status_label | str / "" | :144 | 重试等待提示的界面译文（`downloader.py:820`） | 废弃 | 改为结构化状态 `RetryScheduled { attempt, at }` 或 `Failed { CoreError }`，文案由前端生成 | domain / 前端 |
| D18 | eta | int / 0 | :148 | 平滑后的预计剩余秒数，0 = 无法估算 | 移入 `TaskProgress` 事件 | `Option<u32>`，不落盘 | download / app |

### 1.5 Options（16，下载选项快照）

> 2.x 的约定是“全部默认 None，None 表示没有固化、读取时回落到全局设置”，这只是为了兼容旧任务（`info.py:152-165`、`options.py:87-111`）。3.x 没有旧任务，`Task.options` 在建任务时**完整生成，不允许缺项**，“None = 回落全局”的语义废弃。字段名与 3.x 配置键一一对应（§3.0）。

| # | 字段 | 类型 / 默认 | 2.x 位置 | 2.x 语义 | 3.x 处置 | 3.x 落点 | crate |
|---|---|---|---|---|---|---|---|
| O1 | video_container | str / None | info.py:166 | 输出容器 mp4 / mkv | 移入 `Task.options.postprocess.container` | — | domain / media |
| O2 | danmaku_type | str / None | :168 | 弹幕格式 xml / ass / json | 移入 `Task.options.attachments.danmaku.format` | — | domain / media |
| O3 | danmaku_suffix_mode | str / None | :169 | 弹幕文件限定词模式：default / none / custom | 合并到 `Task.naming.qualifiers.danmaku` | 限定词改为一个固定字符串，留空表示不加（草案 02 §6，#505） | naming |
| O4 | custom_danmaku_suffix | str / None | :170 | 自定义限定词 | 合并到 `Task.naming.qualifiers.danmaku` | 同上 | naming |
| O5 | embed_danmaku | bool / None | :171 | 弹幕作为字幕轨嵌入 | 移入 `attachments.danmaku.embed` | — | domain / media |
| O6 | delete_danmaku_after_embed | bool / None | :172 | 嵌入后删除外挂文件 | 结构化 | `attachments.danmaku.keep_sidecar`（语义取反） | domain / media |
| O7 | subtitle_type | str / None | :174 | 字幕格式 srt / lrc / txt / ass / json | 移入 `attachments.subtitle.format` | — | domain / media |
| O8 | embed_subtitle | bool / None | :175 | 嵌入字幕 | 移入 `attachments.subtitle.embed` | — | domain / media |
| O9 | delete_subtitle_after_embed | bool / None | :176 | 嵌入后删除外挂 | 结构化 | `attachments.subtitle.keep_sidecar`（取反） | domain / media |
| O10 | subtitle_language | dict / None | :177 | `{download_specified, specified_language[]}` | 结构化 | `attachments.subtitle.languages: All 或 Only([lang])`，语言用稳定代码 | domain |
| O11 | cover_type | str / None | :179 | 封面格式 jpg / png / avif / webp | 移入 `attachments.cover.format` | — | domain / media |
| O12 | attach_cover | bool / None | :180 | 封面嵌入主文件（#493） | 移入 `attachments.cover.embed` | — | domain / media |
| O13 | delete_cover_after_attach | bool / None | :181 | 嵌入后删除外挂封面 | 结构化 | `attachments.cover.keep_sidecar`（取反） | domain / media |
| O14 | metadata_type | str / None | :183 | 元数据格式 nfo / json，二选一 | 结构化 | `attachments.metadata.formats`（集合，允许同时输出） | domain / media |
| O15 | m4a_to_mp3 | bool / None | :185 | 纯音频转 MP3 | 结构化 | `postprocess.audio_transcode: None 或 Mp3` | domain / media |
| O16 | keep_original_files_type | int / None | :187 | 保留原始流时保留哪一路：BOTH / VIDEO / AUDIO | 合并到 `postprocess.keep_original_streams` | 与 D14 合并 | domain / media |

### 1.6 Naming（3，命名规则快照）

| # | 字段 | 类型 / 默认 | 2.x 位置 | 2.x 语义 | 3.x 处置 | 3.x 落点 | crate |
|---|---|---|---|---|---|---|---|
| N1 | rule_id | str / None | info.py:207 | 选中规则的 ID，只用于溯源 | 保留 | `Task.naming.rule_id` | domain / naming |
| N2 | rule | str / None | :208 | **模板字符串本身**（`str.format` 语法） | 结构化 | `Task.naming.ast` 快照，带 `schema_version` 与 `catalog_version`（草案 02 §7.1） | naming |
| N3 | type_id | int / None | :209 | ConventionType：11 普通 / 12 分P / 13 合集 / 14 互动 / 20 番剧 / 30 课程 / 40 收藏 / 50 空间 / 60 历史 / 70 稍后再看 / 80 每周必看 / 90 音频（`config.py:167-252`） | 改名 | `Task.naming.context`（12 类命名上下文枚举）+ `dispatch_reason`（草案 02 §4.3“可解释”） | naming |

---

## 2. 解析树（`src/util/parse/episode/tree.py` 与各 parser）

背景事实：
- 2.x 的解析结果是一棵 `TreeItem` 树，同时承担三件事：GUI 模型（勾选状态）、建任务的输入（`to_dict()`）、下载记录标记（`in_download_history`）。
- 稿件级元数据不在节点上，而在全局表 `EpisodeData.table[uuid]` 里，节点通过 `episode_id` 引用（`tree.py:9-63`）。
- 3.x 拆成：会话内的 `Item` / `Group`（草案 01 §3）+ 每个 Source 自有的 `MetadataSnapshot`；选中状态交给前端（Plan 7.1、ADR-008）；建任务的输入改为 NodeId 或选择表达式（草案 01 §6）。

### 2.1 TreeItem 字段（35）

| # | 字段 | 类型 / 默认 | 2.x 位置 | 2.x 语义 | 3.x 处置 | 3.x 落点 | crate |
|---|---|---|---|---|---|---|---|
| T1 | parent | TreeItem / None | tree.py:96 | 父节点引用 | 结构化 | `Node.parent_id: NodeId` | domain |
| T2 | checked | Qt.CheckState / Unchecked | :97 | 三态勾选，含向上 / 向下传播（`:117-179`） | 废弃 | 选中状态由前端持有；core 只给每个分组的条目数（草案 01 §6-3） | 前端 |
| T3 | children | list / [] | :98 | 子节点 | 结构化 | 树投影 / 平铺投影（草案 01 §7） | domain / app |
| T4 | attribute | int / 0 | :233 | Attribute 位组合，见表 2.2 | 拆分为 `Node` 种类 + `content_kind` + `shape` + `Source.kind` + `resolution` + `flags` | 见表 2.2 | domain |
| T5 | pubtime | int / 0 | :236 | 发布时间 | 结构化 | `Item.times.published` | domain |
| T6 | favtime | int / 0 | :237 | 收藏 / 加入稍后再看时间 | 结构化 | `Item.times.added` | domain |
| T7 | viewtime | int / 0 | :238 | 观看时间 | 结构化 | `Item.times.watched` | domain |
| T8 | expired | bool / False | :240 | 失效；只有历史记录会设置（`history.py:39`，以 duration == 0 判断） | 结构化 | `Item.availability = Expired` | domain / api |
| T9 | aid | int / 0 | :242 | 稿件 avid | 保留 | SourceKey | domain |
| T10 | cid | int / 0 | :243 | 分P cid；列表来源常缺失 | 保留 | SourceKey；缺失时 `resolution = Unresolved` | domain |
| T11 | sid | int / 0 | :244 | 音频 au 号 | 改名 | `audio_sid`（同 E5） | domain |
| T12 | url | str / "" | :245 | 播放页 URL | 保留 | `Item.url` | domain |
| T13 | bvid | str / "" | :246 | BV 号；列表来源二次解析的键 | 保留 | `Item.bvid` | domain |
| T14 | ep_id | int / 0 | :247 | 番剧 / 课堂 ep；空间中存 season_id（`space.py:30`）；收藏夹中存 `medias[].id`（`favlist.py:30`） | 结构化 | 类型化 ID（同 E7） | domain |
| T15 | badge | str / "" | :248 | 备注文本，混合了可用性、内容类型、形态、合作标记（重点发现 3） | 结构化 | `Item.availability` + `Item.flags` + `content_kind` / `shape`；原始文本只作展示用的 `badge_text` | domain / api |
| T16 | cover | str / "" | :249 | 封面 URL | 改名 | `Item.cover_url` | domain |
| T17 | title | str / "" | :250 | 显示标题；收藏夹 / 历史中的番剧会被拼成“标题 - 副标题”（`favlist.py:52`、`history.py:53`） | 保留 | `Item.title`（原始标题）；拼接后的显示文本由前端生成 | domain |
| T18 | author | str / "" | :251 | **没有任何 parser 写入**（音频写的是 `uploader`，`audio.py:49`） | 废弃 | 死字段 | — |
| T19 | number | str 或 int / "" | :252 | 分组节点上是类型标签（Translator 文案，或写死的“合集”“章节”“分P”，`video.py:111,126,142`）；条目上是显示序号，每页从 1 开始，二次解析时继承原序号（`base.py:35-39`） | 拆分为 `Group` 种类 + `Item.order` | 类型标签由前端按 `Group` 种类翻译；`order` 在来源内全局连续（草案 01 §3.2） | domain |
| T20 | duration | int / 0 | :253 | 时长（秒） | 改名 | `Item.duration_secs: Option` | domain |
| T21 | episode_id | str / "" | :254 | EpisodeData 表的 uuid 键，**与“剧集 ID”无关** | 结构化 | `Item.meta_ref → MetadataSnapshot`（只属于本 Source） | domain |
| T22 | episode_plot | str / "" | :255 | 单集剧情 | 改名 | `Item.plot`（同 E25） | domain |
| T23 | part_number | int / 0 | :256 | 分P页码 | 保留 | `Item.part_number: Option` | domain |
| T24 | episode_number | int / 0 | :257 | 集号（语义随内容类型而变，同 E13） | 保留 | `Item.episode_number` | domain |
| T25 | related_titles | dict / {} | :258 | 层级标题，键见表 2.4 | 结构化 | `Item.titles { parent, source, section, collection, series, season }` | domain |
| T26 | uploader | str / "" | :260 | 条目级 UP 主（只有音频会写） | 合并到 `uploader` 结构 | 音频为条目级，其余在 MetadataSnapshot（冲突 C7） | domain |
| T27 | uploader_uid | int / 0 | :261 | 条目级 UP 主 mid（目前没有 parser 写入） | 合并到 `uploader.mid` | — | domain |
| T28 | course_id | int / 0 | :264 | 会员购课程 ID | 保留 | 同 E48 | domain |
| T29 | lesson_id | int / 0 | :265 | 会员购 lessonId | 待定 | 同 E49 | domain |
| T30 | item_id | int / 0 | :266 | 会员购商品 ID | 保留 | 同 E50 | domain |
| T31 | section_id | int / 0 | :267 | 会员购小节 ID | 改名 | `lesson_section_id`（同 E51） | domain |
| T32 | page_count | int / 0 | :271 | 稿件分P总数，只有收藏夹条目知道（`favlist.py:35`）；用于判断下载记录是否覆盖全部分P（`download_history.py:83`），不随任务入库 | 改名 | `Item.part_count: Option`（未展开的 UGC 稿件），供“已下载 3/5 个分P”汇总（草案 03 §6.3） | domain / library |
| T33 | downloaded | bool / False | :274 | 本会话已提交下载，列表显示为灰色（`model.py:160`） | 合并到 `Item.library_state` | 草案 01 §3.2 已定；但“已排队 / 下载中”目前不是媒体库状态（冲突 C3） | app / library |
| T34 | in_download_history | bool / False | :277 | 解析时按 hash_id 或 bvid 查下载记录（`download_history.py:12-86`） | 合并到 `Item.library_state` | 改由 `library.lookup(source_keys)` 批量查询（草案 03 §6.3） | library |
| T35 | dyn_time（属性） | 派生 | :338-346 | 收藏夹 / 稍后再看显示 favtime，历史显示 viewtime，其他显示 pubtime | 移入 前端 | 前端按 `Source.kind` 选择 `times` 中的哪一项作为时间列 | 前端 |

### 2.2 Attribute 位（19）

| # | 位 | 值 | 2.x 位置 | 2.x 语义 | 3.x 处置 | 3.x 落点 | crate |
|---|---|---|---|---|---|---|---|
| A1 | VIDEO_BIT | 1<<0 | tree.py:66 | 投稿视频 | 结构化 | `content_kind = Ugc` | domain |
| A2 | BANGUMI_BIT | 1<<1 | :67 | 番剧 / 影视 | 结构化 | `content_kind = Pgc` | domain |
| A3 | CHEESE_BIT | 1<<2 | :68 | 课堂 | 结构化 | `content_kind = Cheese` | domain |
| A4 | WEEKLY_BIT | 1<<3 | :69 | 每周必看 | 移入 `Source.kind` | `Popular` | domain |
| A5 | COLLECTION_LIST_BIT | 1<<4 | :70 | 合集 / 系列列表 | 移入 `Source.kind` | `CollectionList` | domain |
| A6 | SPACE_BIT | 1<<5 | :71 | 个人空间 | 移入 `Source.kind` | `Space` | domain |
| A7 | FAVLIST_BIT | 1<<6 | :72 | 收藏夹 | 移入 `Source.kind` | `Favlist` | domain |
| A8 | NEED_PARSE_BIT | 1<<7 | :74 | 需要二次解析（缺 cid） | 结构化 | `Item.resolution = Unresolved`（草案 01 §3.4） | domain |
| A9 | NORMAL_BIT | 1<<8 | :76 | 单P | 结构化 | `shape = Single` | domain |
| A10 | PART_BIT | 1<<9 | :77 | 分P | 结构化 | `shape = Part(n)` | domain |
| A11 | COLLECTION_BIT | 1<<10 | :78 | 属于 UGC 合集；合集列表条目也带这一位（`list.py:48`） | 废弃 | 归属由父节点 `Group::Collection` 和 `titles.collection` 表达；命名的“合集”上下文据此派分 | domain / naming |
| A12 | INTERACTIVE_BIT | 1<<11 | :79 | 互动视频节点 | 结构化 | `shape = InteractiveNode` | domain |
| A13 | DOWNLOAD_AS_SINGLE_VIDEO_BIT | 1<<12 | :81 | GUI 右键设置（`tree_view.py:696`），命名时强制套用 `{leaf_title}`（`file_name.py:105`） | 移入 `Task.options` | 下载选项中显式选择内置规则（草案 02 §4.3），不再作为节点属性 | naming / app |
| A14 | WATCH_LATER_BIT | 1<<13 | :83 | 稍后再看 | 移入 `Source.kind` | `WatchLater` | domain |
| A15 | HISTORY_BIT | 1<<14 | :84 | 历史记录 | 移入 `Source.kind` | `History` | domain |
| A16 | TREE_NODE_BIT | 1<<15 | :86 | 分组节点（非条目） | 结构化 | `Node` 分为 `Group::*` 与 `Item` 两类（草案 01 §3.1） | domain |
| A17 | AUDIO_BIT | 1<<16 | :88 | 音频 | 结构化 | `content_kind = Audio` | domain |
| A18 | FAVORITE_WITH_MULTI_PART_VIDEO_BIT | 1<<17 | :90 | 收藏夹中的多P稿件（`favlist.py:66`，`tree_view.py:298`） | 废弃 | 由 `part_count > 1` 派生 | — |
| A19 | LESSON_BIT | 1<<18 | :92 | 会员购商城课程 | 结构化 | `content_kind = Lesson`（命名上下文归入“课程”，与 2.x `file_name.py:209` 一致） | domain |

### 2.3 `to_dict()` 键（25）

`to_dict()` 是 2.x 建任务和计算 hash_id 的唯一输入（`hash_id.py:95-113`、`download_history.py:52`）。3.x 中 `task.create(session, selection, options)` 只接收 NodeId 或选择表达式（草案 01 §6），**`to_dict()` 这层整体废弃**，各键的去向与表 2.1 对应字段相同。

| # | 键 | 2.x 位置 | 对应字段 | 3.x 处置 | 备注 |
|---|---|---|---|---|---|
| K1 | attribute | tree.py:284 | T4 | 拆分（同 T4） | — |
| K2 | episode_id | :285 | T21 | 结构化（同 T21） | 进入 TaskInfo 时被丢弃（EpisodeInfo 无此字段） |
| K3 | episode_number | :286 | T24 | 保留 | — |
| K4 | aid | :287 | T9 | 保留 | — |
| K5 | badge | :288 | T15 | 结构化 | 进入 TaskInfo 时被丢弃，任务因此不知道条目的可用性 |
| K6 | bvid | :289 | T13 | 保留 | — |
| K7 | cid | :290 | T10 | 保留 | — |
| K8 | sid | :291 | T11 | 改名 | — |
| K9 | cover | :292 | T16 | 改名 | — |
| K10 | duration | :293 | T20 | 改名 | — |
| K11 | ep_id | :294 | T14 | 结构化 | — |
| K12 | number | :295 | T19 | 拆分 | 建任务时被编号策略的结果覆盖（`manager.py:167`） |
| K13 | pubtime | :296 | T5 | 结构化 | — |
| K14 | favtime | :297 | T6 | 结构化 | — |
| K15 | viewtime | :298 | T7 | 结构化 | — |
| K16 | part_number | :299 | T23 | 保留 | — |
| K17 | related_titles | :300 | T25 | 结构化 | 建任务时被展平到顶层（`manager.py:165`） |
| K18 | title | :301 | T17 | 保留 | — |
| K19 | url | :302 | T12 | 保留 | — |
| K20 | episode_plot | :303 | T22 | 改名 | — |
| K21 | uploader_info | :306-310 | T26 + T27 | 合并到 `uploader` | 只在 `uploader` 非空时出现，建任务时被展平（`manager.py:166`） |
| K22 | course_id | :314 | T28 | 保留 | K22–K25 只在 `section_id` 非零时出现 |
| K23 | lesson_id | :315 | T29 | 待定 | — |
| K24 | item_id | :316 | T30 | 保留 | — |
| K25 | section_id | :317 | T31 | 改名 | — |

不在 `to_dict()` 中、因而**永远不会进入任务**的字段：`expired`、`author`、`page_count`、`downloaded`、`in_download_history`、`checked`。

### 2.4 `related_titles` 子键（6）

| # | 子键 | 写入方（2.x） | 3.x 处置 | 3.x 落点 |
|---|---|---|---|---|
| R1 | parent_title | video.py:95,167（多P、合集内多P） | 移入 `Item.titles.parent` | 变量 `var:parent_title` |
| R2 | collection_title | video.py:165,198；dynamic.py:151（互动视频存的是**稿件标题**） | 移入 `Item.titles.collection` | 互动视频改用 `Group::InteractiveGraph` 的标题，不再借用合集名 |
| R3 | section_title | video.py:166,199（分节 > 1 才填）；bangumi.py:72；cheese.py:67；lesson.py:96（无章节名时回退为课程名） | 移入 `Item.titles.section` | 合集单分节时也提供（草案 02 §4.2，#319） |
| R4 | season_title | bangumi.py:71；lesson.py:95 | 移入 `Item.titles.season` | — |
| R5 | series_title | cheese.py:66；lesson.py:94 | 移入 `Item.titles.series` | 番剧的 series_title 来自 EpisodeData（表 2.5） |
| R6 | source_title | audio.py:46（歌单名）；popular.py:30（每周必看期名） | 移入 `Source.context.title` | 历史 / 稍后再看的 source_title 来自 EpisodeData（表 2.5） |

### 2.5 EpisodeData 附加字段（25）

这些键由 parser 写进 `EpisodeData.table[episode_id]`，二次解析时通过 `target_episode_data_id` 整份 `update` 继承（`base.py:91-94`、`video.py:222-225`、`bangumi.py:122-125`、`cheese.py:87-90`、`lesson.py:111-114`），建任务时与 `to_dict()` 合流（`manager.py:150,162-168`）。3.x 中按层级落到 `MetadataSnapshot` 或 `Source.context`，**继承改为“同一个 Source 内天然共享”**，不再复制字典。

| # | 键 | 写入方（2.x 文件:行） | 3.x 处置 | 3.x 落点 | crate |
|---|---|---|---|---|---|
| X1 | description | video.py:228；base.py:97；bangumi.py:140；cheese.py:93 | 移入 `MetadataSnapshot` | 同 E24 | domain / api |
| X2 | tid | video.py:230；base.py:99 | 结构化 | `MetadataSnapshot(archive).zone.tid` | domain |
| X3 | tid_v2 | video.py:231；base.py:100 | 合并到 `zone.tid_v2` | — | domain |
| X4 | uploader | video.py:233；base.py:102；bangumi.py:153；cheese.py:99 | 结构化 | `uploader.name` | domain |
| X5 | uploader_uid | video.py:234；base.py:103；bangumi.py:154；cheese.py:100 | 合并到 `uploader.mid` | — | domain |
| X6 | uploader_face | video.py:235；base.py:104；bangumi.py:155；cheese.py:101 | 合并到 `uploader.face_url` | — | domain |
| X7 | series_title | bangumi.py:128 | 移入 `MetadataSnapshot(season).series_title` | 投影到 `Item.titles.series` | domain |
| X8 | season_id | bangumi.py:130；cheese.py:97；lesson.py:117（实为 lessonId） | 结构化 | 同 E31 | domain |
| X9 | media_id | bangumi.py:131 | 移入 `MetadataSnapshot(season).media_id` | 2.x 写入后在建任务时被丢弃（EpisodeInfo 无此字段）；3.x 保留，供 L3 与 TMDB 匹配时作辅助 ID | domain / library |
| X10 | season_number | bangumi.py:133 | 保留 | 同 E32 | domain |
| X11 | areas | bangumi.py:136 | 移入 `MetadataSnapshot(season)` | 同 E22 | domain |
| X12 | premiered | bangumi.py:138；cheese.py:95 | 移入 `MetadataSnapshot(season / course)` | 同 E29 | domain |
| X13 | styles | bangumi.py:142；cheese.py:94；lesson.py:116 | 移入 `MetadataSnapshot` | 同 E33 | domain |
| X14 | poster | bangumi.py:144；cheese.py:92 | 移入 `MetadataSnapshot(season / course)` | 同 E30 | domain |
| X15 | actors | bangumi.py:146 | 移入 `MetadataSnapshot(season)` | 同 E23 | domain |
| X16 | rating | bangumi.py:149（有评分时才写） | 结构化 | 同 E34 | domain |
| X17 | rating_votes | bangumi.py:150 | 合并到 `rating.votes` | — | domain |
| X18 | favorites_name | favlist.py:19 | 移入 `Source.context` | 同 E42 | domain |
| X19 | favorites_id | favlist.py:20 | 移入 `Source.context` | 同 E43 | domain |
| X20 | favorites_owner | favlist.py:21 | 移入 `Source.context` | 同 E44 | domain |
| X21 | favorites_owner_id | favlist.py:22 | 移入 `Source.context` | 同 E45 | domain |
| X22 | space_owner | space.py:20 | 移入 `Source.context` | 同 E46 | domain |
| X23 | space_owner_id | space.py:21 | 移入 `Source.context` | 同 E47 | domain |
| X24 | source_title | history.py:24；watch_later.py:22（均为界面译文的固定标签） | 移入 `Source.context.title` | 改为稳定代码，由前端翻译 | domain / 前端 |
| X25 | collection_title | list.py:24 | 移入 `Item.titles.collection` | 合集列表的标题属于来源，投影到条目 | domain |

### 2.6 2.x 的合流优先级（3.x 需要显式定义）

建任务时的合并顺序（`manager.py:162-168`，后者覆盖前者）：

```
TreeItem.to_dict()  <  EpisodeData（含二次解析时继承来的原条目数据）  <  related_titles  <  uploader_info  <  number（编号策略结果）
```

- 例如：收藏夹条目二次解析后，`favorites_*` 来自继承的 EpisodeData，`description` / `uploader` 来自新的稿件 EpisodeData，`parent_title` 来自新 TreeItem 的 related_titles。
- 3.x 建议把取值优先级写进变量目录（草案 02 §4.1）：**Item > 所在分组（MultiPart / Collection / Section）> MetadataSnapshot > Source.context**，并在 `naming.preview` 的 trace 中显示每个变量的来源层级。

---

## 3. 配置项（`src/util/common/config.py`，109 项）

### 3.0 3.x 配置分组（本文提议）

| 3.x 分组 | 内容 | 主要消费方 |
|---|---|---|
| `schema_version`（顶层） | 配置格式版本 | store |
| `app` | 条款接受版本 | app |
| `parse` | 建议选择、解析历史、翻页间隔、库内状态标记 | app / api |
| `download` | 默认目录、并发、限速、重试、预分配、下载哪几路流 | download |
| `stream` | 画质 / 音质 / 编码优先级 | api |
| `postprocess` | 容器、合并、保留原始流、音频转码、FFmpeg 并行数 | media |
| `attachments.{danmaku, subtitle, cover, chapters, metadata}` | 附加内容开关、格式、样式、嵌入 | media |
| `naming` | 规则绑定、附加文件限定词、路径长度兼容开关（草案 02 §12-6） | naming |
| `library` | 去重策略、检查策略（草案 03 §11） | library |
| `network` | 代理、地区、CDN、UA 覆盖 | api / download / platform |
| `media.ffmpeg` | FFmpeg 来源与路径 | media / platform |
| `update` | 预发布、跳过版本 | app |
| `rpc` | MCP / daemon（P7，3.0 之后） | rpc |
| — | **不进 core 配置**：`UiPrefs`（前端）、`CookieStore` / 凭据库、api 运行时缓存 | 前端 / platform / api |

列说明：“保留设置”指 3.x 是否仍有这个可配置项；“前端”为“是”表示纯 UI 偏好，不进 core 配置；“默认值”写“不变”或调整内容。

### 3.1 Interface（3）

| # | 键 | 行 | 类型 | 2.x 默认 | 含义 | 3.x 处置 | 3.x 落点 | crate | 保留设置 | 前端 | 默认值 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| C1 | Interface.language | config.py:335 | enum Language | AUTO | 界面语言，修改后需重启 | 移入 `UiPrefs.language` | core 不生成文案（ADR-006）；首次运行时由前端把语言传给 core，用于生成附加文件限定词的默认值（草案 02 §12-5） | 前端 | 是 | 是 | 不变；改为免重启切换 |
| C2 | Interface.display_scaling | :336 | enum Scaling | AUTO | Qt 界面缩放，需重启 | 移入 `UiPrefs.zoom` | WebView 缩放 | 前端 | 待定 | 是 | 跟随系统 |
| C3 | Interface.mica_effect | :337 | bool | False | Win11 云母效果 | 移入 `UiPrefs.window_effect` | Tauri 窗口效果（ADR-008，#508） | 前端 | 是 | 是 | 不变 |

### 3.2 Behavior（24）

| # | 键 | 行 | 类型 | 2.x 默认 | 含义 | 3.x 处置 | 3.x 落点 | crate | 保留设置 | 前端 | 默认值 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| C4 | Behavior.parse_list_column | :340 | list[dict] | number 160 / title 350 / badge 90 / duration 90 / dyn_time 130，全部显示 | 解析列表的列、宽度、显隐 | 移入 `UiPrefs.parse_tree_columns` | — | 前端 | 是 | 是 | 调整：badge 列改为“可用性 / 库内状态”列；另有封面视图 |
| C5 | Behavior.parse_list_alternate_row_color | :341 | bool | True | 交替行底色 | 移入 `UiPrefs` | — | 前端 | 待定（U2） | 是 | U2 定 |
| C6 | Behavior.parse_list_show_floating_command_bar | :342 | bool | True | 勾选后显示浮动命令栏 | 移入 `UiPrefs` | — | 前端 | 待定（U2） | 是 | U2 定 |
| C7 | Behavior.parse_list_mark_downloaded | :343 | bool | True | 解析时查下载记录并打勾；关闭可省去查询 | 改名 | `Config.parse.show_library_state` | app / library | 是 | 否 | 不变 |
| C8 | Behavior.monitor_clipboard | :345 | bool | False | 监听剪贴板中的链接 | 移入 `UiPrefs.clipboard_watch` | 剪贴板属于桌面交互 | 前端 | 是 | 是 | 不变 |
| C9 | Behavior.show_download_confirmation_dialog | :346 | bool | False | 剪贴板触发的解析在下载前先确认（`parse.py:807`） | 移入 `UiPrefs` | — | 前端 | 是 | 是 | 不变 |
| C10 | Behavior.auto_select_mode（键名 `auto_select_mode_`） | :347 | enum AutoSelectMode | CONDITIONAL | 解析后的默认勾选：手动 / 全选 / 按条件 | 移入 `Config.parse.suggested_selection.mode` | core 计算 `suggested_selection`（草案 01 §6-1） | app | 是 | 否 | 不变 |
| C11 | Behavior.auto_select_conditions | :348 | dict | `{user_uploads: 0, bangumi: 0, other: 0}` | 投稿：0 仅目标 / 1 整个分P或合集；番剧课程：0 仅目标 / 1 全部正片；其他：0 手动 / 1 全选（`auto_select.py:27-45`） | 结构化 | `suggested_selection.{ugc, pgc_cheese, other}` 改用具名枚举，不再用 0/1 | app | 是 | 否 | 不变 |
| C12 | Behavior.parse_history | :349 | bool | True | 记录解析历史（`parse.py:384`） | 改名 | `Config.parse.history_enabled`；历史条目存 SourceQuery（草案 01 §4.1） | app / store | 是 | 否 | 不变 |
| C13 | Behavior.downloading_list_sort_by | :351 | str 枚举 | created_time | 下载中列表排序字段：created_time / show_title / file_size / progress | 移入 `UiPrefs` | `task.list` 提供排序参数 | 前端 | 是 | 是 | 不变 |
| C14 | Behavior.downloading_list_sort_ascending | :352 | bool | True | 升序 | 移入 `UiPrefs` | — | 前端 | 是 | 是 | 不变 |
| C15 | Behavior.completed_list_sort_by | :353 | str 枚举 | completed_time | 已完成列表排序字段：completed_time / show_title / file_size | 移入 `UiPrefs` | 已完成列表可能由媒体库视图取代（L2） | 前端 | 是 | 是 | 不变 |
| C16 | Behavior.completed_list_sort_ascending | :354 | bool | True | 升序 | 移入 `UiPrefs` | — | 前端 | 是 | 是 | 不变 |
| C17 | Behavior.silent_start | :356 | bool | False | 启动时不显示窗口 | 移入 `UiPrefs` | 依赖托盘（Plan 7.1：托盘属于前端） | 前端 | 待定 | 是 | 不变 |
| C18 | Behavior.remember_window_state | :357 | bool | False | 记住窗口位置与大小 | 移入 `UiPrefs` | tauri-plugin-window-state | 前端 | 是 | 是 | 调整：默认开启 |
| C19 | Behavior.window_state | :358 | dict | x/y/width/height = 0，maximized = False | 窗口几何 | 移入 前端 | 由窗口状态插件自行持久化，不进配置 | 前端 | 是 | 是 | — |
| C20 | Behavior.stay_on_top | :359 | bool | False | 窗口置顶 | 移入 `UiPrefs` | — | 前端 | 是 | 是 | 不变 |
| C21 | Behavior.when_close_window | :360 | enum WhenClose | ALWAYS_ASK | 关闭窗口时：退出 / 最小化到托盘 / 询问 | 移入 `UiPrefs` | — | 前端 | 是 | 是 | 不变 |
| C22 | Behavior.show_download_options_dialog | :362 | bool | True | 下载前弹出下载选项对话框 | 移入 `UiPrefs` | — | 前端 | 是 | 是 | 不变 |
| C23 | Behavior.show_download_as_single_video_dialog | :363 | bool | True | “以单视频下载”的说明对话框 | 废弃 | “以单视频下载”改为下载选项中显式选择的内置规则（草案 02 §4.3），不再需要说明弹窗 | — | 否 | — | — |
| C24 | Behavior.show_notification | :364 | bool | False | 队列全部完成时发系统通知 | 移入 `UiPrefs` | 通知属于前端（Plan 7.1） | 前端 | 是 | 是 | 不变 |
| C25 | Behavior.preallocate_file_space | :365 | bool | True | 下载前预分配磁盘空间 | 改名 | `Config.download.preallocate` | download | 是 | 否 | 不变（网络盘 / FAT 上的行为在 P3 验证） |
| C26 | Behavior.duplicate_download_resolution | :366 | enum CONTINUE / SKIP / ALWAYS_ASK | ALWAYS_ASK | hash_id 命中下载记录时的处理 | 拆分为 `library.on_same_variant` + `on_other_variant` + `on_missing` + `on_unreachable` | 草案 03 §6.2、§11 | library | 是 | 否 | 调整：询问 / 询问 / 重新下载 / 询问 |
| C27 | Behavior.file_conflict_resolution | :367 | enum AUTO_RENAME / OVERWRITE | AUTO_RENAME | 落盘重名时自动改名或覆盖，只作用于主文件（`io/file.py:44`） | 废弃 | 不同 SourceKey 的冲突一律整组改名（草案 02 §6）；同一 SourceKey 的“覆盖”由媒体库策略处理（先移入回收站）。OVERWRITE 是否还需保留见冲突 C5 | naming / library | 否 | — | — |

### 3.3 Download（18）

| # | 键 | 行 | 类型 | 2.x 默认 | 含义 | 3.x 处置 | 3.x 落点 | crate | 保留设置 | 前端 | 默认值 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| C28 | Download.download_path | :370 | str | 系统“下载”目录 | 默认下载目录，建任务时固化 | 改名 | `Config.download.default_dir`；首次使用时自动登记为 LibraryRoot（草案 03 §5.1） | download / library / platform | 是 | 否 | 不变（路径由 platform 计算） |
| C29 | Download.download_thread | :371 | int 1–10 | 4 | 单个任务的分片并发数 | 改名 | `Config.download.connections_per_task`；同时决定下载客户端的连接上限（ADR-003 §2） | download | 是 | 否 | 不变 |
| C30 | Download.download_parallel | :372 | int 1–10 | 1 | 同时下载的任务数 | 改名 | `Config.download.max_concurrent_tasks` | download | 是 | 否 | 待定（P3 吞吐实测后定） |
| C31 | Download.merge_parallel | :376 | int 1–4 | 1 | 同时运行的 FFmpeg 任务数（#490） | 改名 | `Config.postprocess.max_concurrent_ffmpeg` | media / app | 是 | 否 | 不变（1） |
| C32 | Download.speed_limit_enabled | :377 | bool | False | 是否限速 | 合并到 `Config.download.speed_limit` | `Option<速率>`，None 表示不限速 | download | 是 | 否 | 不变（不限速） |
| C33 | Download.speed_limit_rate | :378 | float | 10.0 | 限速值，单位 MiB/s（`downloader.py:558`） | 合并到 `Config.download.speed_limit` | 单位在 schema 中写明，避免 MB / MiB 歧义 | download | 是 | 否 | 不变 |
| C34 | Download.auto_retry_enabled | :383 | bool | True | 任务级自动重试（#469） | 合并到 `Config.download.auto_retry.max_attempts` | 0 表示关闭 | download | 是 | 否 | 不变 |
| C35 | Download.auto_retry_max_count | :384 | int 1–20 | 5 | 最大重试次数 | 合并到 `Config.download.auto_retry.max_attempts` | — | download | 是 | 否 | 不变（5） |
| C36 | Download.video_quality_priority | :386 | list[int] | 127, 126, 125, 122, 120, 116, 112, 100, 80, 64, 32, 16（8K → 360P，含 AI 修复 100） | 画质优先级（B 站 qn） | 结构化 | `Config.stream.video_quality_priority`：改用稳定代码列表（与 `Variant.profile` 同一套代码，见冲突 C8） | api | 是 | 否 | 不变（值改为代码） |
| C37 | Download.audio_quality_priority | :387 | list[int] | 30251, 30250, 30280, 30232, 30216（Hi-Res → 64K） | 音质优先级 | 结构化 | `Config.stream.audio_quality_priority`（稳定代码） | api | 是 | 否 | 不变 |
| C38 | Download.video_codec_priority | :388 | list[int] | 7, 12, 13（AVC → HEVC → AV1） | 编码优先级 | 结构化 | `Config.stream.video_codec_priority`（稳定代码） | api | 是 | 否 | 不变（AVC 优先，兼容性最好） |
| C39 | Download.video_container | :390 | enum | MP4 | 合并容器 | 改名 | `Config.postprocess.container` | media | 是 | 否 | 不变 |
| C40 | Download.m4a_to_mp3 | :391 | bool | False | 纯音频转 MP3 | 结构化 | `Config.postprocess.audio_transcode: None 或 Mp3` | media | 是 | 否 | 不变 |
| C41 | Download.download_video_stream | :403 | bool | True | 下载视频流 | 合并到 `Config.download.streams` | `av / video_only / audio_only / none`；对应 `Variant.profile.kind` | download | 是 | 否 | 不变（av） |
| C42 | Download.download_audio_stream | :404 | bool | True | 下载音频流 | 合并到 `Config.download.streams` | 同上 | download | 是 | 否 | 不变 |
| C43 | Download.merge_video_audio | :405 | bool | True | 合并音视频 | 改名 | `Config.postprocess.merge` | media | 是 | 否 | 不变 |
| C44 | Download.keep_original_files | :406 | bool | False | 合并后保留原始流 | 合并到 `Config.postprocess.keep_original_streams` | `None / Video / Audio / Both` | media / library | 是 | 否 | 不变（None） |
| C45 | Download.keep_original_files_type | :407 | enum OriginalFileType | BOTH | 保留哪一路 | 合并到 `Config.postprocess.keep_original_streams` | — | media | 是 | 否 | 不变 |

### 3.4 Additional（20）

| # | 键 | 行 | 类型 | 2.x 默认 | 含义 | 3.x 处置 | 3.x 落点 | crate | 保留设置 | 前端 | 默认值 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| C46 | Additional.download_danmaku | :410 | bool | False | 下载弹幕 | 改名 | `attachments.danmaku.enabled` | media | 是 | 否 | 不变 |
| C47 | Additional.danmaku_type | :411 | enum DanmakuType | ASS | 弹幕格式 xml / ass / json | 改名 | `attachments.danmaku.format` | media | 是 | 否 | 不变 |
| C48 | Additional.danmaku_style | :412 | dict | 字体“黑体” 36、描边 1.0、显示区域 60%、不透明度 80%、滚动 10s、静止 5s、最小间距 100、分辨率 1280×720 | ASS 弹幕样式 | 结构化 | `attachments.danmaku.ass_style`（带类型的结构体） | media | 是 | 否 | 调整：字体改为按平台的回退列表（macOS / Linux 没有“黑体”） |
| C49 | Additional.danmaku_suffix_mode | :413 | enum DanmakuSuffixMode | DEFAULT | 弹幕文件限定词：默认（界面译文）/ 无 / 自定义 | 合并到 `Config.naming.qualifiers.danmaku` | 一个固定字符串，留空即不加（草案 02 §6，#505） | naming | 是 | 否 | 调整：首次运行按界面语言写入“弹幕”或 `danmaku`，之后固定（草案 02 §12-5） |
| C50 | Additional.custom_danmaku_suffix | :414 | str | "" | 自定义限定词 | 合并到 `Config.naming.qualifiers.danmaku` | — | naming | 是 | 否 | — |
| C51 | Additional.embed_danmaku | :415 | bool | False | 弹幕嵌入为字幕轨 | 改名 | `attachments.danmaku.embed` | media | 是 | 否 | 不变 |
| C52 | Additional.delete_danmaku_after_embed | :416 | bool | False | 嵌入后删除外挂文件 | 结构化 | `attachments.danmaku.keep_sidecar`（取反，默认 true） | media | 是 | 否 | 等价不变 |
| C53 | Additional.download_subtitle | :418 | bool | False | 下载字幕 | 改名 | `attachments.subtitle.enabled` | media | 是 | 否 | 不变 |
| C54 | Additional.subtitle_type | :419 | enum SubtitleType | ASS | 字幕格式 srt / lrc / txt / ass / json | 改名 | `attachments.subtitle.format` | media | 是 | 否 | 不变 |
| C55 | Additional.subtitle_language | :420 | dict | `{download_specified: False, specified_language: []}` | 是否只下载指定语言 | 结构化 | `attachments.subtitle.languages: All 或 Only([...])`，语言用稳定代码 | media / api | 是 | 否 | 不变（All） |
| C56 | Additional.subtitle_style | :421 | dict | 字体“黑体” 36、颜色、边距、分辨率 1280×720、对齐 2 | ASS 字幕样式 | 结构化 | `attachments.subtitle.ass_style` | media | 是 | 否 | 调整：同 C48 |
| C57 | Additional.embed_subtitle | :422 | bool | False | 嵌入字幕 | 改名 | `attachments.subtitle.embed` | media | 是 | 否 | 不变 |
| C58 | Additional.delete_subtitle_after_embed | :423 | bool | False | 嵌入后删除外挂 | 结构化 | `attachments.subtitle.keep_sidecar`（取反） | media | 是 | 否 | 等价不变 |
| C59 | Additional.download_cover | :425 | bool | False | 下载封面 | 改名 | `attachments.cover.enabled` | media | 是 | 否 | 不变 |
| C60 | Additional.cover_type | :426 | enum CoverType | JPG | 封面格式 jpg / png / avif / webp | 改名 | `attachments.cover.format` | media | 是 | 否 | 不变 |
| C61 | Additional.attach_cover | :427 | bool | False | 封面嵌入主文件（#493） | 改名 | `attachments.cover.embed` | media | 是 | 否 | 不变 |
| C62 | Additional.delete_cover_after_attach | :428 | bool | False | 嵌入后删除外挂封面 | 结构化 | `attachments.cover.keep_sidecar`（取反） | media | 是 | 否 | 等价不变 |
| C63 | Additional.embed_chapter | :430 | bool | False | 嵌入章节 | 改名 | `attachments.chapters.embed` | media | 是 | 否 | 不变 |
| C64 | Additional.download_metadata | :432 | bool | False | 输出元数据 | 改名 | `attachments.metadata.enabled` | media | 是 | 否 | 不变 |
| C65 | Additional.metadata_type | :433 | enum MetadataType | NFO | 元数据格式 nfo / json，二选一 | 结构化 | `attachments.metadata.formats`（集合） | media | 是 | 否 | 调整：允许同时输出 NFO 与 JSON；默认仍为 `[nfo]` |

### 3.5 File Naming（2）

| # | 键 | 行 | 类型 | 2.x 默认 | 含义 | 3.x 处置 | 3.x 落点 | crate | 保留设置 | 前端 | 默认值 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| C66 | File Naming.naming_rule_list | :436 | list[dict{id, name, type, rule, default}] | 12 条默认规则（`config.py:167-252`） | 命名规则表，`str.format` 语法 | 移入 `NamingRule` 集合 + `naming.bindings` | 以 AST 持久化（草案 02 §2、§10）；存放位置（配置文件还是单独的规则文件）待定 | naming / store | 是 | 否 | 调整：采用草案 02 §9 的默认规则（合集规则省去单P同名目录、补零改用 `pad`） |
| C67 | File Naming.numbering_type | :437 | enum NumberingType | CONTINUOUS | `{number}` 的来源：指定起始号 / 解析列表序号 / 全局递增 | 拆分为 `NamingRule.options.numbering` + 待定的任务级计数 | 草案 02 只覆盖 order / index_in_group / episode_number 三选一；CONTINUOUS 与 FROM_SPECIFIED 没有对应（冲突 C2） | naming / app | 待定 | 否 | 待定 |

### 3.6 Advanced（13）

| # | 键 | 行 | 类型 | 2.x 默认 | 含义 | 3.x 处置 | 3.x 落点 | crate | 保留设置 | 前端 | 默认值 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| C68 | Advanced.prefer_cdn_server_provider（键名 `prefer_cdn_server_provider_`） | :440 | bool | True | 替换为镜像 host 的链接优先，B 站原始调度链接兜底（`cdn.py:91-95`） | 改名 | `Config.network.cdn.prefer_mirror_hosts` | download | 是 | 否 | 不变 |
| C69 | Advanced.area | :441 | enum Area | CN | 网络所在地区，决定使用国内还是海外 CDN 列表 | 改名 | `Config.network.region` | download / api | 是 | 否 | 调整：首次运行时询问或探测；配合 #486 的自动切换 |
| C70 | Advanced.cn_cdn_server_list | :442 | list[{host, provider}] | 8 个（华为 3、腾讯 3、阿里 2） | 国内镜像 host | 结构化 | 内置数据表随版本更新 + `Config.network.cdn.custom_hosts.cn`（只存用户的增删） | download | 是（仅覆盖值） | 否 | 调整：默认列表不再写入用户配置 |
| C71 | Advanced.ov_cdn_server_list | :443 | list[{host, provider}] | 2 个（阿里、腾讯海外） | 海外镜像 host | 结构化 | 同上，`custom_hosts.ov` | download | 是（仅覆盖值） | 否 | 同上 |
| C72 | Advanced.ffmpeg_source | :445 | enum FFmpegSource | BUNDLED | FFmpeg 来源：随包 / 系统 / 自定义，需重启 | 改名 | `Config.media.ffmpeg.source`，ffprobe 跟随（ADR-005 §3） | media / platform | 是 | 否 | 不变；改为免重启 |
| C73 | Advanced.custom_ffmpeg_path | :446 | str | "" | 自定义 FFmpeg 路径，需重启 | 合并到 `Config.media.ffmpeg.source` | `Custom { path }` | media | 是 | 否 | — |
| C74 | Advanced.proxy_mode | :448 | enum ProxyMode | SYSTEM | 代理：禁用 / 跟随系统 / 手动，需重启 | 改名 | `Config.network.proxy.mode` | api / download / platform | 是 | 否 | 不变；改为免重启（重建客户端） |
| C75 | Advanced.proxy_type | :449 | enum ProxyType | HTTP | 代理协议（枚举里只剩 HTTP） | 废弃 | ADR-003 已定只做 HTTP 代理 | — | 否 | — | — |
| C76 | Advanced.proxy_server | :450 | str | "" | 代理主机 | 合并到 `Config.network.proxy.url` | `http://host:port` | api | 是 | 否 | — |
| C77 | Advanced.proxy_port | :451 | int | 80 | 代理端口 | 合并到 `Config.network.proxy.url` | — | api | 是 | 否 | 调整：不设默认端口 |
| C78 | Advanced.proxy_uname | :452 | str | "" | 代理用户名 | 合并到 `Config.network.proxy.auth.username` | — | api | 是 | 否 | — |
| C79 | Advanced.proxy_password | :453 | str（**明文**） | "" | 代理密码 | 移入 凭据库 | platform secret，与 Cookie 同等保护 | platform | 是 | 否 | — |
| C80 | Advanced.user_agent | :455 | str | Edge 147 的 UA 字符串 | 请求 UA；也参与 buvid_fp 的计算（`cookie.py:53`） | 结构化 | 内置 UA 随版本更新 + `Config.network.user_agent_override`（默认空） | api | 是（仅覆盖值） | 否 | 调整：默认值不写入配置 |

### 3.7 MCP（3）

| # | 键 | 行 | 类型 | 2.x 默认 | 含义 | 3.x 处置 | 3.x 落点 | crate | 保留设置 | 前端 | 默认值 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| C81 | MCP.mcp_enabled | :460 | bool | False | 在环回地址上开 MCP HTTP 端点 | 移入 `Config.rpc` | P7（3.0 不带 MCP，Plan P0-4） | rpc | 待定（3.0 之后） | 否 | 届时仍默认关闭 |
| C82 | MCP.mcp_port | :461 | int 1024–65535 | 23330 | 端口 | 移入 `Config.rpc.port` | — | rpc | 待定 | 否 | 调整：不能沿用 23330，否则与同时安装的 2.x 冲突（ADR-002 要求可以并存） |
| C83 | MCP.mcp_token | :463 | Secret | "" | 访问令牌 | 移入 凭据库 | — | platform / rpc | 待定 | 否 | — |

### 3.8 Update（1）

| # | 键 | 行 | 类型 | 2.x 默认 | 含义 | 3.x 处置 | 3.x 落点 | crate | 保留设置 | 前端 | 默认值 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| C84 | Update.include_prerelease | :466 | bool | False | 检查更新时包含预发布版本 | 保留 | `Config.update.include_prerelease`（verhub，ADR-005） | app | 是 | 否 | 不变 |

### 3.9 Cookie（16）

> 3.x 中 Cookie 一律交给 `CookieStore`（ADR-003 §2）：按账号隔离；敏感项进系统凭据库（ADR-002 §1，服务名 `com.scottsloan.bili23.next`）；设备指纹类可以存普通存储。**整组都不再作为“配置项”**，不出现在 `config.schema` 中。

| # | 键 | 行 | 类型 | 2.x 默认 | 含义 | 3.x 处置 | 3.x 落点 | crate | 保留设置 | 前端 | 默认值 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| C85 | Cookie.img_key | :469 | str | "" | wbi 签名密钥缓存 | 移入 api 运行时缓存 | 内存或 cache.db，带过期时间 | api | 否 | 否 | — |
| C86 | Cookie.sub_key | :470 | str | "" | wbi 签名密钥缓存 | 移入 api 运行时缓存 | 同上 | api | 否 | 否 | — |
| C87 | Cookie.bili_jct | :475 | Secret | "" | CSRF 令牌 | 移入 `CookieStore`（凭据库） | 按账号 | api / platform | 否 | 否 | — |
| C88 | Cookie.DedeUserID | :476 | Secret | "" | 用户 mid | 移入 `CookieStore`（凭据库） | 同上 | api / platform | 否 | 否 | — |
| C89 | Cookie.DedeUserID__ckMd5 | :477 | Secret | "" | mid 校验值 | 移入 `CookieStore`（凭据库） | 同上 | api / platform | 否 | 否 | — |
| C90 | Cookie.SESSDATA | :478 | Secret | "" | 登录会话 | 移入 `CookieStore`（凭据库） | 同上 | api / platform | 否 | 否 | — |
| C91 | Cookie.uuid | :480 | str | "" | `_uuid` 设备 Cookie（`cookie.py:198`） | 移入 `CookieStore` | 设备指纹，非敏感 | api / store | 否 | 否 | — |
| C92 | Cookie.b_lsid | :481 | str | "" | 设备 Cookie | 移入 `CookieStore` | 同上 | api / store | 否 | 否 | — |
| C93 | Cookie.b_nut | :482 | str | "" | 设备 Cookie（生成时间戳） | 移入 `CookieStore` | 同上 | api / store | 否 | 否 | — |
| C94 | Cookie.bili_ticket | :483 | str | "" | 风控 ticket | 移入 `CookieStore` | 同上 | api / store | 否 | 否 | — |
| C95 | Cookie.bili_ticket_expires | :484 | int | 0 | ticket 过期时间 | 合并到 `CookieStore` 条目的过期时间 | — | api | 否 | 否 | — |
| C96 | Cookie.buvid_fp | :485 | str | "" | 浏览器指纹 | 移入 `CookieStore` | — | api / store | 否 | 否 | — |
| C97 | Cookie.buvid3 | :486 | str | "" | 设备 ID | 移入 `CookieStore` | — | api / store | 否 | 否 | — |
| C98 | Cookie.buvid4 | :487 | str | "" | 设备 ID | 移入 `CookieStore` | — | api / store | 否 | 否 | — |
| C99 | Cookie.buvid_expires | :488 | int | 0 | buvid 过期时间 | 合并到 `CookieStore` 条目的过期时间 | — | api | 否 | 否 | — |
| C100 | Cookie.is_login | :490 | bool | False | 登录标志 | 废弃 | 由 `login.status` 从 CookieStore 派生，不单独存储（避免与真实 Cookie 不一致） | — | 否 | 否 | — |

### 3.10 Application（3）

| # | 键 | 行 | 类型 | 2.x 默认 | 含义 | 3.x 处置 | 3.x 落点 | crate | 保留设置 | 前端 | 默认值 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| C101 | Application.config_version | :332 | int | 2200 | 配置格式版本，驱动导入期的 `patch_config` | 改名 | 顶层 `schema_version`，只向前迁移、迁移前备份（ADR-002 §5） | store | 是（非用户设置） | 否 | 调整：从 1 起 |
| C102 | Application.accepted_terms | :493 | bool | False | 已接受使用条款 | 结构化 | `Config.app.accepted_terms_version`（记录接受的是哪一版条款；CLI 同样适用，ADR-000） | app | 是 | 否 | — |
| C103 | Application.skip_version | :494 | str | "" | 用户选择跳过的版本 | 保留 | `Config.update.skip_version` | app | 是 | 否 | 不变 |

### 3.11 Misc（6）

| # | 键 | 行 | 类型 | 2.x 默认 | 含义 | 3.x 处置 | 3.x 落点 | crate | 保留设置 | 前端 | 默认值 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| C104 | Misc.show_auto_parse_dialog | :497 | bool | False | 解析到分页内容时自动弹出“自动解析”对话框 | 移入 `UiPrefs` | 连续加载的交互由 U2 重新设计 | 前端 | 待定 | 是 | — |
| C105 | Misc.auto_add_to_download_list | :498 | bool | False | 自动解析时每加载一页就直接建任务（`dynamic.py:112`） | 移入 操作参数 | `parse.load_range` / `load_all` 的参数（草案 01 §4.2），不再是全局开关 | app | 否（改为参数） | 否 | — |
| C106 | Misc.auto_parse_interval | :499 | float | 2.0 | 自动翻页的请求间隔（秒） | 改名 | `Config.parse.page_interval_secs`（草案 01 §4.2） | app / api | 是 | 否 | 不变（2 秒） |
| C107 | Misc.auto_parse_teaching_tip_shown（键名 `..._shown_`） | :501 | bool | False | 引导气泡是否已显示 | 移入 `UiPrefs.onboarding` | — | 前端 | 是 | 是 | — |
| C108 | Misc.tutorial_dialog_shown | :503 | bool | False | 新手教程是否已显示 | 移入 `UiPrefs.onboarding` | — | 前端 | 是 | 是 | — |
| C109 | Misc.select_area_dialog_shown | :504 | bool | False | 首次运行的地区选择是否已显示 | 移入 `UiPrefs.onboarding` | 与 C69 的首次询问配合 | 前端 | 是 | 是 | — |

### 3.12 配置项去向汇总

| 去向 | 条数 | 条目 |
|---|---|---|
| 前端 `UiPrefs`（或窗口插件） | 23 | C1–C6、C8、C9、C13–C22、C24、C104、C107–C109 |
| 凭据库 / CookieStore / api 缓存 | 17 | C79、C83、C85–C99 |
| 废弃 | 4 | C23、C27、C75、C100 |
| 改为操作参数 | 1 | C105 |
| 留在 core 配置（含合并、拆分、待定） | 64 | 其余条目；合并后约 50–55 个 3.x 键（推断） |

---

## 4. 重点发现（不超过 15 条）

1. 【事实】`InfoBase.from_dict` 只接收已声明的字段（`info.py:11-16`），合流 dict 中的 `badge`、`episode_id`、`media_id`、`page_count`、`expired` 在建任务时被**静默丢弃**。番剧 parser 专门写入的 `media_id`（`bangumi.py:131`）从未落盘；任务也因此不知道条目的可用性。3.x 的 DTO 应该“未知字段即报错”或显式标注忽略原因。
2. 【事实】存在死字段：`TreeItem.author`（`tree.py:251`）没有任何 parser 写入；`EpisodeInfo.new_ep_status`（`info.py:94`）没有写入方，NFO 中的连载状态分支（`metadata_nfo.py:174`）永不触发。两者均废弃。
3. 【事实】`badge` 一个字符串混合了至少四个维度：可用性（“充电专属”“付费”“试看”、历史中的“已失效”）、内容类型（收藏夹 `ogv.type_name`、空间的“课程”）、形态（收藏夹的“分P”）、合作标记（空间的“合作”）；其中“已失效”还是界面译文（`history.py:44`）。3.x 拆成 `availability` + `flags` + `content_kind` / `shape`，原文只作展示。
4. 【事实】`ep_id` 一字段多义：空间列表存的是 season_id（`space.py:30`），课堂二次解析又把 `ep_id` 当 season_id 用（`reparse_worker.py:86`）；收藏夹存的是 `medias[].id`（`favlist.py:30`，【推断】UGC 条目时为 aid）。`season_id` 在会员购中也被写成 lessonId（`lesson.py:117`）。3.x 统一使用带类型的 ID。
5. 【事实】时间字段单位不统一：`created_time` 为毫秒（`manager.py:89`），`completed_time` 为秒（`merger.py:367`），`pubtime` 等为秒；而且一律用 0 表示缺失。与草案 02 “`*_ts` 统一为秒、缺失为 None”的方向一致，3.x 的 DTO 时间类型应从 domain 层统一。
6. 【事实】建任务时的数据合流有隐式优先级：TreeItem < EpisodeData（含继承）< related_titles < uploader_info < 编号结果（`manager.py:162-168`）。3.x 没有这次“合流”，但变量取值仍需显式定义层级优先级（建议 Item > 分组 > MetadataSnapshot > Source.context，§2.6）。
7. 【事实】`number` 有三种含义：分组节点上的类型标签、条目上的显示序号（每页从 1 开始，二次解析时继承）、任务里的编号策略结果（可能是进程级全局计数，也可能是文本）。草案 01 / 02 的 `order` / `index_in_group` / `episode_number` 已覆盖前两种，第三种中的“全局递增 / 指定起始号”没有去处（冲突 C2）。
8. 【事实】多个字段把**界面译文**写进了持久化数据或文件名：`Episode.video_quality` / `audio_quality`（`manager.py:653,658`）、`Download.info_label` / `status_label`（`downloader.py:673,820,1479`）、`styles` 中追加的“Bilibili {类别}”（`bangumi.py:142`）、历史 / 稍后再看的 `source_title`。3.x 一律存稳定代码，文案交给前端（ADR-006 规则 2）。
9. 【事实】Options / Naming 段“None = 回落全局设置”的语义只为兼容旧任务（`info.py:152-165`、`options.py:87-111`）。3.x 没有旧任务，`Task.options` 和 `Task.naming` 应在建任务时完整生成，字段不使用 Option，省掉一整类“读时回落”的分支。
10. 【事实】`proxy_password` 是普通 ConfigItem，明文落盘（`config.py:453`）；而登录 Cookie 和 `mcp_token` 用的是 SecretConfigItem。3.x 的代理密码应和 Cookie 同等保护，放进凭据库。
11. 【事实】CDN 列表、命名规则、UA 的默认值在首次运行时整份复制进用户配置，之后只能靠 `patch_config` 的版本门禁更新（`config.py:328-331`）；还有三个键靠在键名后加下划线来强制重置（`auto_select_mode_`、`prefer_cdn_server_provider_`、`auto_parse_teaching_tip_shown_`）。3.x 应把“内置数据”和“用户覆盖”分开：配置只存覆盖值，升级靠 `schema_version` 迁移。
12. 【推断】109 项配置中，23 项是纯前端偏好、17 项是凭据或缓存、4 项可以废弃、1 项改为操作参数；留在 core 配置里的 64 项合并后约为 50–55 个键。`config.schema` 驱动设置页时（ADR-006 待定事项），前端偏好需要另有持久化位置（冲突 C9）。
13. 【事实】2.x 的 JSON 元数据就是 `asdict(EpisodeInfo)` 去掉空值（`metadata.py:77-83`）：键名与表 1.3 完全一致，值为 0、空串、空列表的键不会出现，`attribute` 是位标记。“接管已有文件”识别 2.x JSON 时（草案 03 §9 优先级 2）可以直接把表 1.3 当作解析规格，按表 2.2 解读 `attribute`。
14. 【事实】会员购课程的 `course_id`、`item_id` 都取自课程级数据（`lesson.py:81,83`），同一课程的所有小节都相同；能区分小节的只有 `section_id`（以及可能的 `lesson_id`）。2.x 的 hash_id 用的是四元组（`hash_id.py:59-65`），所以 3.x 的 SourceKey 必须包含 `section_id`（冲突 C1）。
15. 【事实】`favorites_*`、`space_owner*`、历史 / 稍后再看的 `source_title` 都属于“来源上下文”，2.x 靠 EpisodeData 在二次解析时整份复制来传递（`reparse_worker.py:92-98`）。这是 #498 元数据串用的结构性根源之一。3.x 把它们挂在 `Source` 上，同一来源下的条目天然共享，不需要复制。

---

## 5. 与现有文档的冲突

| # | 涉及文档 | 冲突或缺口 | 依据（2.x） | 建议 |
|---|---|---|---|---|
| C1 | 草案 01 §3.3（SourceKey 表） | 会员购示意为 `bili:lesson:{course_id}:{item_id}`，但这两个 ID 都是课程级的，无法区分同一课程的不同小节 | `lesson.py:81-84`；`hash_id.py:59-65` 用四元组 | 改为 `bili:lesson:{course_id}:{section_id}`（`lesson_id` 是否加入在 P2 确认）；草案 01 §12-5 的待定项可据此缩小范围 |
| C2 | 草案 02 §4.2（`number` 拆分） | 编号策略只在 `order` / `index_in_group` / `episode_number` 三者间选择；2.x 的 `numbering_type` 默认值是 CONTINUOUS（跨解析的全局递增计数），另有 FROM_SPECIFIED（用户指定起始号），两者都没有对应 | `config.py:437`；`manager.py:255-311`；`runtime.py:82-83` | 评审决定：废弃（理由：计数在进程重启后归零，结果不稳定），或作为 app 层的任务级计数器保留并写进 `Task.naming` 快照 |
| C3 | 草案 01 §3.2（`library_state` 替代 `downloaded`） | 2.x 的 `downloaded` 表示“本会话已提交下载 / 已在队列中”，这不是媒体库状态；草案 03 §3 的汇总状态里没有“排队中 / 下载中” | `tree.py:273-274`；`tree.py:204-205`；`model.py:160` | 在节点上另加 `task_state` 摘要（来自任务域事件），或者在 `library_state` 中加入 `Queued` / `InProgress`（来自草案 03 §7 的 pending 预留） |
| C4 | 草案 01 §3.2（展示字段 `time`） | 写成单个“类型 + 时间”，但收藏夹、稍后再看的条目同时有发布时间和收藏 / 加入时间，草案 02 的变量 `pub_time`、`fav_time`、`last_watched_time` 需要同时取到 | `favlist.py:33-34`；`watch_later.py:35-36`；`file_name.py:136-143` | 改为 `times { published, added, watched }`，显示哪一个由前端按 `Source.kind` 决定 |
| C5 | 草案 02 §6（产物组冲突） | 只定义了“整组改名”；2.x 的 `file_conflict_resolution` 还提供 OVERWRITE 选项 | `config.py:367`；`io/file.py:44` | 确认 OVERWRITE 废弃：不同 SourceKey 不允许覆盖，同一 SourceKey 由媒体库的“覆盖（先移入回收站）”策略处理 |
| C6 | 草案 01 §3.2、草案 02 §4.2（`episode_number`） | 草案只定义为“番剧正片集号，不含预告”；2.x 中课堂是跨章节流水号，会员购是 sectionIndex，语义各不相同 | `cheese.py:62`；`lesson.py:91`；`bangumi.py:107-111` | 在变量目录中按 `content_kind` 分别定义 `episode_number`，或者课堂 / 会员购改用 `order` / `index_in_section` |
| C7 | 草案 01 §2、§3.2（UP 主放在 MetadataSnapshot） | 音频歌单中每首歌的作者不同，也没有稿件级快照；2.x 的音频 `uploader` 是条目级字段 | `audio.py:49`；`config.py:249` 默认规则用到 `{uploader}` | `Item` 上增加可选的 `uploader`，覆盖快照中的值 |
| C8 | 草案 02 §4.2 与草案 03 §2（稳定代码） | 两份草案给的码表示例不一致：草案 02 用 `Hi-Res`，草案 03 用 `DV`、`Dolby`、`192K`；2.x 的内部键又是 `DOLBY_VISION`、`4K_SDR`、`HI_RES`、`DOLBY_ATMOS`、`AI` | `common/data/media_info.py:1-26` | 在 `bili23-domain` 中定一张唯一的画质 / 音质 / 编码码表，变量值、`Variant.profile`、配置优先级（C36–C38）共用 |
| C9 | ADR-006 §2（`config.get/set/schema`）与 ADR-008（前端持有视图状态） | 两者都没有说明前端偏好（本文 23 项）持久化在哪里：是放进 core 配置中一个对 core 不透明的 `[ui]` 段，还是由 GUI 自己存储（例如 Tauri store） | — | 在 P5 之前补一条决定；CLI 不需要这些项，倾向由 GUI 自己存储 |
| C10 | 草案 01 §3.3（UGC 未展开 `bili:ugc:{aid}`） | 收藏夹条目在 2.x 中可能没有 aid（只给 bvid 和 `medias[].id`），历史记录条目也只保证有 bvid | `favlist.py:24-38`；`history.py:26-40` | 确认各列表接口都能拿到 aid（或由 bvid 换算），否则未展开条目的键需要允许用 bvid |

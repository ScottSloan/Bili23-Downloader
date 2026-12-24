# 设计草案 03：媒体库 L1（媒体清单、文件状态、去重、重定位）

| 项 | 内容 |
|---|---|
| 状态 | 草案 v0.3：P3 实现（`bili23-library`）后定稿 W8 三项，见文末修订记录 |
| 日期 | 2026-11-28 |
| 关联 | Plan 7.4-C、7.6、6.1（#507）、6.2（补充 9）；ADR-002（数据目录）、ADR-003（`library.db`、单写者）、ADR-006（`library.*`、退出码 9）；草案 01（SourceKey、解析列表中的库内状态）、草案 02（产物组、冲突改名） |
| 输入 | 2.x 去重、产物与元数据调研（`hash_id.py`、`task/db.py`、`task/info.py`、`merger.py`、`additional/*`、`item_delegate.py`、`metadata*.py`），证据以"2.x 文件:行号"标注 |

> 本文只描述模型、状态机和接口，不涉及实现代码。L2（媒体库浏览与 B 站元数据）和 L3（TMDB 刮削）只在需要时提及，以保证 L1 的模型能继续扩展到它们。
>
> **2026-12-01 文档核对**：正文中标有【实现差异，见文末】的段落与实现不一致，以文末"与实现的差异"一节与源码为准（P3 结束时核对，P4 与 #564 之后更新）；P5 / P6 开工前请先读那一节。

---

## 1. 2.x 的现状与 3.x 的目标

| # | 2.x【事实】 | 3.x L1 的目标 |
|---|---|---|
| 1 | 去重依据是 `hash_id = md5(按属性位选出的一组 ID)`，**不包含清晰度、编码、是否仅音频**。同一个 cid 换一档清晰度再下，也会被判为重复（`hash_id.py:21-93`） | 分成**条目级**和**变体级**两层去重 |
| 2 | "下载记录"其实就是 task.db 中已完成的任务。2.x **从不检查文件还在不在**，唯一一次存在性判断发生在点"打开文件位置"时（`item_delegate.py:34`） | 记录文件，并维护文件状态：**存在 / 缺失 / 无法访问 / 已变更** |
| 3 | 路径存成 `download_path/folder/相对名` 的绝对形式，没有任何重映射能力 | 存成"**库根目录 + 相对路径**"，支持批量重新指定根目录 |
| 4 | 已完成的任务点"重新下载"时，会把成品当作临时文件**删除**（`manager.py:614-627`） | **绝不隐式删除用户文件**。删除只能由用户显式操作，默认移入回收站 |
| 5 | 产物记录不全：嵌入后已删除的封面和 ASS 仍留在记录里；`tvshow.nfo` 和 `poster.jpg` 被多个任务共用，却只记在第一个任务上；附加文件不跟随主文件改名，还会覆盖他人的同名文件 | FileEntry 与条目是**多对多**关系；已嵌入的内容不作为独立文件登记；配合草案 02 的产物组，冲突时整组一起改名 |
| 6 | 只下附加文件的任务没有主文件，所以"打开文件位置"一直报错（#507，`fe86147e` 已修复） | 按文件角色的优先级定位，并且只交出状态为"存在"的文件 |
| 7 | 2.x 生成的 NFO 中只有 bvid、ep_id、season_id，JSON 中有完整的 ID，弹幕 XML 中有 `<chatid>`（即 cid）；媒体容器中没有写入任何来源 ID | 3.x 自己的产物都写入 SourceKey，方便日后重新识别；同时为"接管已有文件"（P2-11）准备好识别规则 |

---

## 2. 实体模型（存放在 `library.db`，ADR-003）

```
LibraryRoot 1 ─── * FileEntry * ─── * (MediaItem | MediaGroup)   通过 FileLink 关联
MediaGroup  1 ─── * MediaItem 1 ─── * Variant 1 ─── * FileEntry
```

| 实体 | 关键字段（示意） | 说明 |
|---|---|---|
| **LibraryRoot** | `root_id`、`path`（当前绝对路径）、`volume_hint`（见 5.2）、`label`、`last_reachable_at`、`path_history` | 下载目录会自动登记为根目录。可以有多个根目录，例如用户换过下载位置 |
| **MediaGroup** | 【实现差异，见文末】`group_key`：`bili:pgc:season:{id}`、`bili:ugc:collection:{id}`、`bili:ugc:archive:{aid}`（多P稿件）、`bili:cheese:season:{id}`、`bili:lesson:course:{id}`；`title` 快照 | 承载组级共享的文件，例如 `tvshow.nfo`、`poster.jpg`。L2 的海报墙就按组展示 |
| **MediaItem** | `item_id`、`source_key`（**唯一**，定义与草案 01 相同）、`content_kind`、`title` 快照、`groups[]`、`first_added_at`、`meta_ref`（L2 使用） | 一个来源条目对应一条记录，不管下载过几次 |
| **Variant** | `variant_id`、`item_id`、`profile`（见下表）、`task_id`、`completed_at`、`embedded[]`（已嵌入主文件的内容，例如封面、字幕、章节）、`superseded_by?` | 一次成功交付的"版本"。同一条目可以有多个 Variant |
| **FileEntry** | `file_id`、`root_id`、`rel_path`、`role`（见下表）、`size`、`mtime`、`quick_hash`、`full_hash?`、`state`、`last_checked_at` | 一个实际的磁盘文件 |
| **FileLink** | `file_id` → `variant_id` 或 `group_id` | 多对多关联；共享文件可以关联到多个变体或组 |

**Variant.profile**（变体的身份，以规范化后的形式比较）：

| 字段 | 取值示例 | 说明 |
|---|---|---|
| `kind` | `av`（音视频）/ `audio_only` / `video_only` / `attachments_only` | `attachments_only` 对应只下载附加内容的任务（#507 的场景） |
| `video` | 清晰度代码、编码代码，使用 `bili23-domain` 中统一的代码表（与草案 02 第 4.2 节共用，R1） | 取**实际选定的流**，而不是建任务时的偏好（2.x 也是取流后才改写，`video_info.py:125-126`） |
| `audio` | 音质代码，使用同一张代码表 | — |
| `container` | `mp4` / `mkv` / `m4a` / `mp3` / `flv` | — |
| `original_files` | 是否保留了原始音视频流 | 保留时，一个变体会对应 1 到 3 个主文件 |

**FileEntry.role**：

| 分类 | 角色 |
|---|---|
| 主文件 | `Main`、`OriginalVideo`、`OriginalAudio` |
| 附加文件 | `Danmaku{format}`、`Subtitle{lang, format}`、`Cover`、`Nfo`、`InfoJson` |
| 组级文件 | `TvshowNfo`、`Poster`（以及 L2 的其他图片） |

中间文件（下载中的临时流、合并中间件、章节中间文件）**不登记**到媒体库，由任务域管理（ADR-003 的 `tasks.db`）。

---

## 3. 文件状态机

| 状态 | 判定条件 | 界面表现 |
|---|---|---|
| **Present**（存在） | 根目录可达，文件存在，大小和修改时间与记录一致 | 正常 |
| **Changed**（已变更） | 文件存在，但大小或修改时间与记录不一致，并且快速哈希也不一致 | 提示"文件已被修改或替换"，可以选择接受新状态 |
| **Missing**（缺失） | 根目录**可达**，但文件不存在 | 提示"已移动或删除"，可以选择查找、重新指定目录或重新下载 |
| **Unreachable**（无法访问） | 根目录或所在卷不可达：移动盘未接入、网络共享离线、权限不足、检查超时 | 提示"所在位置当前不可用"，**不算作缺失**，保留上次检查成功时的状态 |
| **Unknown**（未检查） | 刚登记，或者距上次检查已超过有效期 | 不阻塞，按需触发检查 |

状态转换：
- Present → Missing / Changed / Unreachable：由检查或文件监听触发。
- Missing → Present：重定位成功，或者用户把文件放回原处。
- Unreachable → 原状态：根目录恢复可达后重新检查。
- 只有修改时间变了而快速哈希一致时（例如复制后时间戳改变），**直接更新记录**，保持 Present。

**条目和变体的汇总状态**（供解析列表的"库内状态"和 L2 使用）：

| 汇总状态 | 条件 |
|---|---|
| Complete | 某个变体的全部主文件都是 Present |
| Partial | 有主文件缺失，或者附加文件缺失 |
| Missing | 所有变体的主文件都缺失 |
| Unreachable | 全部文件都位于不可达的根目录下 |

`attachments_only` 变体按附加文件计算汇总状态。

---

## 4. 检查策略（不能拖慢启动，不能被网络盘卡住）

| 机制 | 做法 |
|---|---|
| 根目录可达性 | **先检查根目录**：在阻塞线程池中执行 stat，并设置超时（默认 3 秒）。超时或报错就把整个根目录标记为 Unreachable【实现差异，见文末】，跳过其下所有文件。离线的 SMB 路径在 Windows 上 stat 可能卡几十秒，这一步是必需的 |
| 按需检查 | 解析列表显示库内状态，或用户打开媒体库视图时，只对**可见条目**的主文件做 stat。结果有有效期（默认 10 分钟），期内不重复检查 |
| 后台检查 | 【P6 已实现，见文末】可选开启，低优先级，限制并发数，按根目录轮流执行，暂停下载期间也可以运行。默认关闭 |
| 文件监听 | 【P6 已实现，见文末】可选开启，按根目录设置，使用 `notify`。网络盘上监听不可靠，默认只对本地盘开启 |
| 完整校验 | 用户手动发起，对主文件计算完整哈希（BLAKE3），作为长操作执行，可以取消 |

**快速哈希**：把文件大小，以及开头、中间、结尾各 1 MiB 的内容，一起算 xxh3-128。网络盘上也很便宜，足以识别"同一个文件"。2.x 记录的 md5 是原始流的，不能代表成品（调研第 6 节）。

---

## 5. 根目录与重定位

### 5.1 存储方式

- 每个文件存成"`root_id` + 相对路径"。界面上显示的完整路径，实时由根目录的当前路径拼接而成。
- 下载时，如果目标目录不在任何已有根目录之下，自动以下载目录**新建**一个根目录；如果嵌套在已有根目录之下，就沿用那个根目录。

### 5.2 卷识别（ADR-004 规定放在 platform 层）

`volume_hint` 记录根目录所在卷的标识，用于两种场景：一是判断"盘符变了，但还是同一块盘"，二是区分"未接入"和"已删除"。

| 平台 | 标识来源 |
|---|---|
| Windows | 卷 GUID 或卷序列号，以及盘符 |
| macOS | 设备号加 `f_mntfromname`，以及 `/Volumes/<名称>`（v0.3 修订第 3 条：libc 绑定没有暴露 `f_fsid`） |
| Linux | 文件系统 UUID（来自 mountinfo），以及挂载点 |
| 网络共享 | UNC 路径或挂载点字符串 |

如果发现某个卷换了挂载位置（例如移动盘的盘符从 E: 变成了 F:），**提示用户**一键更新根目录路径，不自动修改。【P6 已实现，见文末】

### 5.3 批量重新指定根目录

`library.relocate_root(root, new_path)` 的流程：

1. **抽样验证**：抽取 N 个文件（默认 20 个，文件少时全量），检查它们在新路径下是否存在，大小和快速哈希是否一致。
2. 达到阈值（默认 90%）时，展示验证结果，由用户确认后提交。
3. 提交时只修改根目录的路径，旧路径记入 `path_history`，**可以撤销**。
4. 提交后，对该根目录下的文件按需重新检查。

### 5.4 查找移动过的文件

`library.find_moved(scope, search_dir)`：
- 在用户指定的目录中，按"大小 + 快速哈希"建立索引，再与状态为 Missing 的文件逐个匹配，同时参考文件名主干（stem）。
- 匹配成功后，更新该文件的根目录和相对路径；如果它不在任何根目录之下，就新建一个根目录。
- 作为长操作执行，可以取消，并有进度报告。

---

## 6. 下载前查重（取代 2.x 的 `duplicate_download_resolution`）

### 6.1 两个检查点

| 检查点 | 依据 | 原因 |
|---|---|---|
| 建任务时（`task.create`）【实现差异，见文末】 | SourceKey，加上用户的**偏好**变体 | 此时还不知道最终能拿到哪个流，只能按偏好做初判 |
| 选定码流后、写入第一个字节之前 | SourceKey，加上**实际**变体 | 按实际变体做最终判定。【R2 修订】策略是"跳过"或"下载为新变体"时，直接按策略执行。策略是"询问"时（例如实际拿到的变体与偏好不同，又命中了"已有其他变体"），该任务进入 `AwaitingDecision` 状态，并发出 `TaskStateChanged` 事件；同一批中所有需要询问的任务，汇总后由用户通过 `task.resolve_conflicts` 一次性回答。等待期间该任务不写入文件，其他任务照常下载。`--non-interactive` 模式下，"询问"自动按"跳过"处理 |

### 6.2 命中情形与默认策略

| 情形 | 默认策略（可配置）【实现差异，见文末】 | 可选策略 |
|---|---|---|
| 库中没有这个条目 | 直接下载 | — |
| 已有**相同变体**，且文件存在 | **询问**（与 2.x 的默认值一致） | 跳过 / 仍然下载（另存一份，按产物组规则改名）/ 覆盖（先移入回收站再写入） |
| 已有**其他变体**（例如之前下的是 1080P，现在要 4K） | 询问 | 下载为新变体 / 替换（新变体完成后，可以选择把旧变体移入回收站）/ 跳过 |
| 曾经下载过，但文件**缺失** | 重新下载 | 先查找文件（5.4）【实现差异，见文末】/ 跳过 |
| 文件位于**不可达**的根目录 | 询问 | 仍然下载（写入当前下载目录）/ 跳过 |

- **"询问"可以批量处理**：多个条目同时命中时，汇总在一个对话框里展示，按情形分组，可以统一选择，也可以逐条调整，并附带"以后都这样处理"的选项。2.x 是一个一个排队弹窗的（`parse.py:815-848`）。
- **CLI**【实现差异，见文末】：使用 `--on-exists skip|redownload|new-variant|replace`。没有指定时，命中"相同变体且存在"就跳过，并以**退出码 9** 结束（ADR-006）。`--non-interactive` 模式下绝不询问。
- 被跳过的条目在任务列表中标记为"已存在，已跳过"，用户可以看到原因。

### 6.3 解析列表中的库内状态

- 【实现差异，见文末】解析会话的条目按 SourceKey **批量**调用 `library.lookup`，得到汇总状态，显示为徽标，例如"已下载 · 1080P"、"文件缺失"、"磁盘未接入"。
- 未展开的稿件（键为 `bili:ugc:{aid}`）汇总它的全部分P："已下载 3/5 个分P"。这替代了 2.x 按 bvid 统计 cid 个数的做法（`db.py:400-427`）。
- 选择表达式 `not-in-library`（草案 01）排除状态为 Complete 的条目。

---

## 7. 与任务域的衔接（**幂等登记**）

- `tasks.db` 和 `library.db` 是两个独立的库（ADR-003）。SQLite 在 WAL 模式下**无法保证跨库事务的原子性**，所以不使用跨库事务，改为**幂等登记**：
  1. 任务完成、最终路径和全部产物都已落盘后，以 `task_id` 为幂等键，向媒体库登记 Variant 和各个 FileEntry。
  2. 登记成功后，再把任务标记为"已入库"。
  3. 启动时扫描"已完成但未入库"的任务，补做登记。
- **最终路径在写入第一个字节之前就确定了**（草案 02 第 7.2 节）。此时只做"预留"：在媒体库中记一条 pending 记录，用于产物组的冲突检测，防止两个任务同时写同一个基名。任务失败或取消时，释放这条预留。
- **合并失败的任务**：中间文件和原始流继续由任务域管理，可以重试合并，**不登记**进媒体库。只有用户选择"保留原始文件，放弃合并"时【实现差异，见文末】，才以 `video_only` / `audio_only` 变体登记。

---

## 8. 文件操作的安全原则

1. **删除记录不等于删除文件**。`library.remove_records` 默认只删记录。
2. 删除文件必须由用户显式确认，**默认移入系统回收站**，失败时不降级为永久删除，而是报错。永久删除需要用户另外选择。
3. "重新下载"**从不删除**现有文件：要么另存一份，要么按"覆盖"策略先把旧文件移入回收站。这直接修正 2.x 误删成品的问题。
4. 共享文件（`tvshow.nfo`、`poster.jpg`）只有在它关联的**最后一个**条目或组也被删除时，才允许删除。
5. **打开文件位置**：按角色的优先级 `Main` > `OriginalVideo` / `OriginalAudio` > `Cover` > 其他，选出第一个 Present 的文件，交给 `platform::reveal`。都不存在时，打开所在目录；目录也不存在时，提示具体原因（缺失、不可达）。这一条是 #507 的回归保护。

---

## 9. 让日后的重新识别更可靠：3.x 产物写入 SourceKey

| 产物 | 写入方式 |
|---|---|
| NFO | `<uniqueid type="bili23">{source_key}</uniqueid>`，同时保留 `bvid`、`ep_id`、`season_id` 等常规 uniqueid，兼容其他工具 |
| JSON 元数据 | 顶层加上 `source_key` 字段和 `schema_version` |
| 媒体容器 | 写入自定义元数据标签，例如 `BILI23_SOURCE_KEY`（已定·W8-1：MKV 全局 tag；MP4 / M4A 用 `mdta` 自由键，不占用 `comment`；MP3 写 ID3 `TXXX`；见 §13 第 2 项） |
| 弹幕 XML | 保持原有格式（其中的 `<chatid>` 就是 cid） |

即使文件被改名，也能通过读取这些信息找回对应的来源条目。

**接管已有文件**【已定·纳入 3.0】：识别规则和登记逻辑在 L1（P3）实现，界面放在 L2（P6）：只读扫描用户指定的目录，按以下优先级识别：

| 优先级 | 依据 | 识别能力 |
|---|---|---|
| 1 | 3.x 自己写入的 SourceKey | 完整 |
| 2 | 2.x 的 JSON 元数据（`*.Metadata.json` / `*.元数据.json` 等多种语言的限定词） | 完整的 ID |
| 3 | NFO 的 uniqueid 加上弹幕 XML 的 chatid | bvid 加 cid 可以确定分P 条目 |
| 4 | 只有 NFO 的 bvid | 对应到稿件级（`bili:ugc:{aid}`），并标记为"分P未确定" |

识别出的文件登记为 Variant。其中的 profile 从媒体文件本身探测得出（ffprobe，ADR-005），探测不到的字段标记为"未知"（L1 只从扩展名推断，见 v0.3 修订第 5 条；ffprobe 补全在 L2）。

---

## 10. API 草案（`library.*`，对应 ADR-006）

| 接口 | 类型 | 说明 |
|---|---|---|
| `library.lookup(source_keys[])` | Query | 批量返回汇总状态和变体摘要（性能目标：1000 个键在 50ms 以内） |
| `library.item(item_id \| source_key)` | Query | 条目详情：变体、文件、各文件的状态 |
| `library.list(filter, page)` | Query | 列表、筛选、分页（L2 的主要入口，L1 也用来做管理视图） |
| `library.check(scope)` | Command，长操作 | 【实现差异，见文末】 scope 可以是条目、根目录或全部 |
| `library.verify_full(scope)` | Command，长操作 | 完整哈希校验 |
| `library.roots.list` / `rename` | Query / Command | — |
| `library.relocate_root(root, new_path)` | Command | 两阶段：先返回抽样验证报告，用户确认后再调用 `commit` |
| `library.undo_relocate(root)` | Command | — |
| `library.find_moved(scope, search_dir)` | Command，长操作 | — |
| `library.accept_changed(file_ids)` | Command | 接受"已变更"文件的新状态 |
| `library.remove_records(ids, files: none \| trash \| permanent)` | Command | 默认 `none`，只删记录 |
| `library.reveal(item_id \| file_id)` | Command | 打开文件位置 |
| `library.adopt(dir, options)` | Command，长操作 | 接管已有文件（3.0 提供；界面在 L2） |

**事件**：

| 事件 | 触发时机 |
|---|---|
| `LibraryItemChanged{ item_ids }` | 条目或其变体发生变化 |
| `FileStateChanged{ file_ids, state }` | 文件状态变化 |
| `RootReachabilityChanged{ root_id, reachable }` | 根目录变为可达或不可达 |
| `OperationProgress` / `OperationFinished` | 检查、扫描、查找等长操作的进度与结束 |

解析会话会订阅 `LibraryItemChanged`【实现差异，见文末】，以便更新条目的库内状态（草案 01 中的 `NodesUpdated`）。

---

## 11. 配置项（草案）

【实现差异，见文末】查重策略的四项对应配置 `library.dedup.same_variant / other_variant / missing / unreachable`（P4 加入，默认值见 `DedupPolicy::default()`）；检查有效期、根目录超时、重定位抽样等仍写死在 `LibraryConfig::default()`（`crates/library/src/lib.rs`），没有配置键。

| 配置项 | 默认值 |
|---|---|
| 相同变体已存在时 | 询问 |
| 已有其他变体时 | 询问 |
| 文件缺失时 | 重新下载 |
| 文件位于不可达根目录时 | 询问 |
| 按需检查的有效期 | 10 分钟 |
| 根目录检查超时 | 3 秒 |
| 后台检查 | 关闭（P6） |
| 文件监听 | 仅本地盘开启（P6） |
| 删除文件的方式 | 移入回收站 |

---

## 12. 验收要点（P3；与 Plan 6.1 和调研中的 Top 10 对应）

1. 同一个来源条目下载两档清晰度，得到两个 Variant，各自的文件分开记录；再次按 1080P 下载时，判定为"相同变体"。
2. 只下载附加内容的任务，登记为 `attachments_only` 变体，"打开文件位置"能定位到附加文件（#507）。
3. 保留原始文件时，一个变体对应多个主文件；合并失败的任务不登记进媒体库，可以重试合并。
4. 多个条目共享 `tvshow.nfo` 和 `poster.jpg`：删除其中一个条目的记录或文件时，不会删掉共享文件。
5. 已嵌入主文件的封面和字幕不登记为独立文件，所以不会被误判为"缺失"。
6. 用户改名或移动文件后，`find_moved` 能按"大小 + 快速哈希"找回；用户替换了文件内容时，状态为 Changed。
7. 把根目录整体移到另一块盘后，`relocate_root` 抽样验证通过，提交后全部文件恢复为 Present，并且可以撤销。
8. 拔掉移动盘或断开网络共享：相关条目显示为 Unreachable 而不是 Missing；检查不会卡住界面，3 秒内超时。
9. "重新下载"和"删除记录"都不会删除用户文件；删除文件时默认移入回收站。
10. 产物组冲突：两个不同条目渲染出同一个基名时，整组统一改名为 `(1)`，主文件和附加文件依然对得上（草案 02 第 6 节）。
11. 1 万个条目、5 万个文件的规模下：`lookup` 满足性能目标；后台检查不影响下载吞吐。

---

## 13. 待定事项

| # | 问题 | 建议 |
|---|---|---|
| 1 | ~~是否提供"接管已有文件"~~ | 【已定】纳入 3.0：识别规则和登记逻辑在 L1 实现，界面放在 L2 |
| 2 | ~~媒体容器中写入 SourceKey 的具体标签名与写法~~ | 【已定·W8-1，P3】统一键名 `BILI23_SOURCE_KEY`：MKV 全局 tag；MP4 / M4A 用 `-movflags +use_metadata_tags` 写 `mdta` 自由键，不占用 `comment`；MP3 写 ID3 `TXXX`；FLAC 写 Vorbis comment；裸 E-AC-3 没有元数据，不写。随包 ffprobe 9.0.1 能读回（`crates/media/tests/ffmpeg_products.rs` 的 SourceKey 场景） |
| 3 | ~~各命中情形的默认策略~~ | 【已定】采用第 11 节表中的默认值：相同变体询问、其他变体询问、文件缺失时重新下载、根目录不可达时询问 |
| 4 | ~~回收站在 Linux 上的实现与网络盘上的行为~~ | 【已定·W8-2，P3】`trash` crate（Windows 回收站、macOS 废纸篓、Linux freedesktop Trash，含挂载点上的 `.Trash-$uid`），封装在 `bili23-platform::trash`；不支持回收站的位置返回 `IO_TRASH_UNSUPPORTED`，由调用方提示"改为永久删除 / 取消"，**不自动降级**。三平台真实回收站原在 CI 的 `library-realfs` job 中验证；ADR-009 起改为发布前在本机运行 `cargo xtask pre-release`，只覆盖本机平台（macOS / Linux 有实机时再验证，推迟事项总表 MAN-04） |
| 5 | ~~媒体库数据库的备份策略~~ | 【已定·W8-3，P3】每次 schema 迁移前用 SQLite 在线备份 API 备份 `library.db.v{旧版本}.{时间}.bak`；每周首次启动时滚动备份一份到数据目录 `backups/`，保留最近 4 份；备份失败不阻止启动，只发 sticky 通知。`tasks.db` 只做迁移前备份 |

---

## v0.3 修订记录（2026-11-30，P3 实现时）

| # | 修订 | 原因 |
|---|---|---|
| 1 | §13 第 2、4、5 项定稿（W8-1～W8-3） | P3 执行清单 3.1 节，2026-11-30 确认 |
| 2 | §4 的"文件监听"与"后台检查"推迟到 P6（L2 界面需要时再做），L1 只做按需检查与手动全量检查 | P3 执行清单 Q13 |
| 3 | §5.2 卷识别：macOS 用设备号加 `f_mntfromname`（libc 绑定没有暴露 `f_fsid`）；Windows 用卷 GUID / 序列号加盘符；Linux 用 mountinfo 的 UUID 与挂载点 | `crates/platform/src/volume.rs` |
| 4 | §5.2"盘符变了提示一键更新根目录"推迟到 L2（P6） | 需要界面 |
| 5 | §9 接管已有文件：L1 只从扩展名推断变体，画质与编码记为未知，等媒体信息检查（ffprobe，L2）补上 | `crates/library/src/adopt.rs` |
| 6 | §6.1 第 1 检查点：只有策略为"跳过"时在建任务时生效；"询问"留到第 2 检查点按实际变体判断，避免按偏好误判 | `crates/app/src/pipeline.rs` |
| 7 | §7"预留"：以 `task_id` 预留产物组的最终基名，与磁盘上任何已有产物或其他任务的预留冲突时整组改名；登记成功即释放预留 | 同上；`crates/library/src/lib.rs` 的 `reserve` |

## 与实现的差异（2026-12-01 文档核对；P4 之后更新）

> 对照 P3 结束时的源码核对后追加，P4（#562）与 CLI 易用性补丁（#564）之后再核对一次（第 7、8 行为新增，第 1、3 行补充）。正文中标有"【实现差异，见文末】"的地方以本节为准。编号见 [推迟事项总表](../deferred-items.md)。

| # | 正文 | 实现（源码） | 去向 |
|---|---|---|---|
| 1 | §6.2 默认策略"可配置"；"覆盖（先移入回收站再写入）""替换（……把旧变体移入回收站）"；CLI `--on-exists skip\|redownload\|new-variant\|replace`；`--non-interactive` 绝不询问 | 只有策略枚举与判定函数（`bili23_library::dedup`）。没有 `library.*` 配置键；流水线写死 `DedupPolicy::default()` 与 `interactive = true`，`CreateOptions` 没有策略与非交互开关；选择 `overwrite` / `replace` / `new_variant` / `download_anyway` 时一律继续下载，由产物组预留改名为 `(1)`，从不调用回收站（P3 时 `crates/app/src/pipeline.rs` 的查重第 2 检查点）。`DedupAction` 的代码是 `proceed / skip / ask / download_anyway / new_variant / replace / overwrite`，没有 `redownload` | P4-11；退出码与非交互见 P4-07（W21-a）；**P4 已处理**：配置 `[library.dedup]`、`CreateOptions.dedup / non_interactive`、覆盖与替换经回收站退役旧变体（失败只警告、不降级）、CLI `--on-exists`（`skip` / `download_anyway` / `new_variant` / `overwrite` / `replace`，ADR-006"P4 落地的细节"）。不给 `--on-exists` 时按配置（默认"询问"）：交互终端中按情形分组询问，非交互时按跳过处理、退出码 9（`docs/cli.md`），不是正文所说的"没有指定就跳过并退出 9" |
| 2 | §6.3、§10：解析会话按 SourceKey 批量查库内状态并显示徽标，订阅 `LibraryItemChanged` 更新节点 | **P5 已实现**（见草案 01 §13 第 3 项）。"已下载 3/5 个分P"只在分P总数已知时判定为完整；目前只有收藏夹给出总数，其他列表显示"已下载 N 个分P" | P5-18（已完成） |
| 3 | §2 MediaGroup 的五种 `group_key` | P3 只登记番剧季 `bili:pgc:season:{id}`，合集、多P稿件、课程的组在 L2 补全（`crates/app/src/pipeline.rs` 的 `groups_of`）；课堂的 `tvshow.nfo` 目前以无组登记 | P6-07 |
| 4 | §4 根目录超时或报错即 Unreachable | 实现更细：超时或报错后再看卷，卷还在且是登记时的那个卷，就判定根目录被删、其下文件为 Missing；卷不在或判断不了，才是 Unreachable（`crates/library/src/check.rs:3-5`） | P6 界面文案照此写 |
| 5 | §7"保留原始文件，放弃合并"后以 `video_only` / `audio_only` 登记 | 没有找到对应的用例入口（待确认） | P6-07 |
| 6 | §10 用例名 | 以代码为准（`crates/app/src/library_ops.rs`）：`library_check(scope, force)`；两阶段重定位是 `library_relocate_preview` / `library_relocate_commit`；`library_roots` / `library_rename_root`；`library_adopt(dir)` 没有 options，返回 `OperationId`，结果在 `operation.finished` 的载荷中；`library_reveal` 的参数 `RevealTarget` 与返回值 `RevealOutcome` 仍在 `bili23-library` 中（P4-01）；媒体库的行 ID 是裸 `i64`（P4-09） | P4 的 `library` 子命令以代码为准；**P4 已处理**：`bili23 library` 子命令按代码的用例名；`library_reveal` 的参数与返回值、`library_adopt` 的结果已移到 domain；行 ID 保持 `i64`（W21-b） |
| 7 | §6.1 第 1 检查点：建任务时按 SourceKey 加偏好初判 | #564 起，同一来源键已有没结束的任务时，`task.create` 直接复用它（列在 `CreateReport.reused`），不经过第 1 检查点；复用的任务沿用当时的选项，本次给的 `dedup` 不生效（ADR-006 文末"文档核对注记（P4 之后）"第 3 条） | 已实现（#564） |
| 8 | §6.2"缺失"一行的可选策略"先查找文件（5.4）" | 已实现（2026-12-23）：第 2 检查点在任务的保存位置里查找一次（`App::find_missing_files`），找到的按新的情形重新判定，找不到就照常下载。只查保存位置，不查其他根目录 | P5-25（已完成） |
| 9 | §2 `Variant.profile` 的 `container`、`original_files` | 已按实际产物登记（2026-12-23）：不合并时主文件是视频，音频以 `original_audio` 登记，`container` 留空、`original_files` 为真，与合并的版本互为"其他变体"；要保留原始流而库中的变体没有保留时，也不算相同变体 | — |

### P6 补全的部分（2026-12-23）

> 上表第 3、5 行（分组、放弃合并）由本节取代。第 4 行所说的界面文案已照实现写。

| 正文 | 实现（源码） |
|---|---|
| §2 五种 `group_key` | 番剧、合集、多P稿件、课堂、会员购课程都登记；课堂的 `tvshow.nfo` 归到课程的组。P3 起误记在 `bili:pgc:season:` 下的课程，升级时移到自己的组（`library.db` v2） |
| §2 `meta_ref` | 条目与作品的元数据快照存在 `library.db`（封面、UP 主、简介、发布时间、时长、集号等）；下载完成时登记，旧条目从任务记录补录，不联网 |
| §4 按需检查 | 程序启动后和每次打开媒体库页时，先看各文件夹是否接入（`library.check_roots`，不受有效期限制，接入情况变了才更新其下的文件）；页面里停留在可见范围内的条目再各自检查，10 分钟内不重复 |
| §4 后台检查 | `library.background_check`，默认关；按根目录轮流、低并发，只在图形界面运行时工作（`crates/app/src/library_watch.rs`） |
| §4 文件监听 | `library.watch`，默认开；**没有按根目录单独设置**。只监听固定安装的本地磁盘，网络盘与可移动盘不监听。Windows 上监听期间不能改被监听文件夹的上级，所以监听的是最靠近盘符（或用户目录）的那一层，只处理库内已有的文件；不自动收编，也不自动跟随改名。每 30 秒核对一次被监听的还是不是原来那个文件夹：被删除、改名时更新状态，重新出现或换成另一个时重新监听 |
| §5.2 盘符变化 | 根目录不可达、它的卷接在别的位置时，`RootView.moved_to` 给出现在的路径，界面提供一键改用（仍走两阶段重定位的抽样核对，可撤销）。根目录路径存在但卷标识不符时判为"未接入"，不再误判为"缺失" |
| §7 放弃合并 | `task.keep_streams`：合并失败的任务直接保留已下载的视频和音频，登记为未合并的变体，不重新下载 |
| §9 容器标签、ffprobe 补全 | 收编时读视频文件里的 `BILI23_SOURCE_KEY`；画质、编码、音质由 ffprobe 推断，变体带 `inferred` 标记，分不出的档位记较低的一档 |
| §10 用例 | 新增 `library.works / work / select / refresh / media_info`、`library.check_roots`、`library.remove_root`；契约见 ADR-006"P6 落地的细节"。审查后新增 `library.remove_preview / still_listed` |
| §8 删除文件 | 连同文件一起移除前先核对：文件夹没有接入、盘符被另一块盘占用、文件与登记时不一致，都不删，记录也保留并报告原因。被改过的要用户先接受改动。查重时的"覆盖"只核对文件夹是否接入，不核对内容：用户可能正是因为文件坏了才重新下载，旧文件也会进回收站 |
| §8 共享文件 | 番剧、课程开启 NFO 时，在 `tvshow.nfo` 旁写 `poster.jpg`，登记到组；已存在时不覆盖 |

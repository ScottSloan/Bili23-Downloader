# R6 待确认项复核与 Windows 标识占用核实

| 项 | 内容 |
|---|---|
| 日期 | 2026-11-28 |
| 范围 | Plan 6.4 中的 #494、#486、#509/#507；Plan 9.4 标识占用表与 ADR-002 的本机（Windows）核实 |
| 依据 | 2.x 仓库 `D:\Projects\Python\Bili23_Downloader_V2.2`，开发分支 `refactor/quality-baseline`（`492b87eb`；2026-12-04 起 3.x 的对照基准是 v2.22.0，§3.4 的核对结果见文末）；对比基线用 `origin/main`（`50594cd1`）和 tag `v2.21.0`；GitHub 只读查询（`gh issue view` / `gh pr view` / `gh api repos/...`） |
| 约束 | 全程只读：没有修改 2.x 仓库，没有做 git 写操作，没有在 GitHub 上发表评论或改状态，没有调用 B 站接口，没有启动 2.x，也没有读取 `config.json` 等文件的内容 |

> 文中的行号对应 `refactor/quality-baseline` 的工作区，另有标注的除外。"【证据】"指代码、命令输出或 issue 原文，"【推断】"指没能在本机复现的判断。
>
> **注意**：2.x 仓库本地的 `main` 分支停在 `057fe23f`（2026-09-04），已经过时；Plan 5.1 写的 `50594cd1` 是 `origin/main`。下文与 main 有关的比对都以 `origin/main` 为准，评审时请勿使用本地 `main`。

---

## 结论速览

| # | 结论 | 对 3.x 文档的影响 |
|---|---|---|
| #494 | **2.22 已满足**。issue 要的是像 tubeup 那样输出扁平的 `tags` 字符串数组（附图可以确认），"类别"指的是"标签这一类信息"，不是 tag_type。评论里追加的"简介"，2.22 也已补齐。PR #503 正文写有 `Closes #494`，合入 main 后会自动关闭 | Plan 6.4 删除 #494 这一行；6.1 的验收要点保持"元数据包含 tags"，再补一条 description。3.x 元数据 schema 建议见 §1.5 |
| #486 | **在 2.x 上没有修复，根因未经复现**。代码证据表明，"地区"只决定把下载地址改写到哪几个镜像，不影响 playurl 请求本身；全部候选失败后**没有跨地区回退**。截图里"9 个候选覆盖 9 个节点"的算术也说明，B 站原始链接经过滤后只剩 1 条 | Plan 6.2 中 #486 的 P3 验收要细化成 §2.5 的 7 条；6.4 里"2.22.x 修不修"给出两个选项（§2.6） |
| #509 / #507 | 两个修复提交都只在开发分支上，提交正文都写有 `Closes #N`，而且都包含在 PR #503 的提交列表中。**无论用 merge、rebase 还是默认设置的 squash 合入 main，都会自动关闭**；唯一的例外是 squash 时手工删掉了提交说明 | Plan 6.4 中这一行改为"发布后按 §3.4 核对" |
| 本机标识 | 本机**没有安装过 2.x 的安装包版本**（三个注册表视图里都查不到卸载项），但 `%APPDATA%\Bili23 Downloader\` 存在（属于源码运行或便携版留下的数据）；`%LOCALAPPDATA%` 下没有相关目录；凭据管理器里没有相关条目；3.x 的目录**不存在** | 9.4 有 **6 处不一致或遗漏**，最重要的一处：**1.x 与 2.x 共用同一个 Inno AppId 和同一个 Linux 包名**（详见 §4.3） |

---

## 1. #494「希望能在元数据中添加标签的类别」

### 1.1 issue 原文【证据】

- 状态：OPEN，标签 `需求建议(enhancement)`，2026-11-05 创建，作者不是维护者。
- 正文："在对视频下载的 json 文件中，并未出现包含视频标签的键值对，所以在此请求增加下载包含视频标签的键值对的功能。……tubeup 似乎通过某种方式得到了标签信息。"
- 附图 1：B 站网页视频简介下方的标签栏（人物 / 剧本 / 写作 / 编剧 / 大师课）。
- 附图 2：tubeup（yt-dlp）输出的 JSON 中有 `tags: ["发现《GETCHA!》", "VRChat_VRC", "VR", "可爱", "MMD", "VRChat"]`，是**扁平的字符串数组**，没有类型字段。
- 唯一一条评论（作者本人）："对了元数据里面也没有简介的部分，希望添加进去"。

**解读**：标题里的"标签的类别"指的是"标签这一类数据（键）"，不是要求区分 tag_type（话题、频道、BGM）。附图 2 就是用户期望的格式。

### 1.2 2.21（origin/main）为什么没有 tags【证据】

`origin/main:src/util/parse/additional/metadata.py:23-30`：`_get_video_tags()` 只在 `case MetadataType.NFO` 分支里调用，JSON 分支直接 `asdict(Episode)`。所以 2.21 的 NFO 里有 `<tag>`，JSON 里却没有 tags。这和 issue 描述的现象一致。

### 1.3 2.22（开发分支）的实现【证据】

| 位置 | 内容 |
|---|---|
| `src/util/parse/additional/metadata.py:26` | 投稿视频（`VIDEO_BIT` 且有 bvid）不论导出格式，都会先取简介和标签 |
| `metadata.py:50-53` | 标签获取失败（HTTPError / RuntimeError / ValueError）只记一条 warning，元数据照常写出，**tags 键直接缺失** |
| `metadata.py:95-107` | 请求 `https://api.bilibili.com/x/web-interface/view/detail/tag?bvid=...`，**只取每个元素的 `tag_name`**，过滤掉空值和非字符串，写入 `Episode.tags: list[str]` |
| `metadata.py:77-83` | JSON = `asdict(Episode)` 去掉空值（`None/""/[]/{}/0`）；因此没有标签时也没有 tags 键 |
| `src/util/download/task/info.py:93` | `tags: list[str]` |
| `src/util/parse/additional/file/metadata_nfo.py:26,111` | NFO 输出 `<tag>`（已做 XML 转义） |
| `metadata.py:29-48` | 简介：合集条目按当前 BV 重新查询（#498）；普通投稿缺简介时补查；查询失败留空（JSON 中因此没有 description 键） |
| `test/test_collection_metadata.py:88-90` | 回归测试断言 `json["tags"] == ["A & B", "<标签>"]`（注释标明对应 #494） |
| PR #500（已合入开发分支） | 正文："JSON 和 NFO 使用同一套标签获取逻辑，JSON 将标签写入 `tags`" |
| PR #503 正文 | 含 `Closes #494`（`closingIssuesReferences` = 488, 490, 493, 494, 497, 498, 499） |

**有没有"类别"字段**：没有。2.22 丢弃了接口返回的其他字段（包括 `tag_id` 和 tag_type 一类的类型字段），只保留名字。另外，`Episode` 里有分区 `tid` / `tid_v2`（`src/util/parse/episode/video.py:230-231`、`episode/base.py:99-100`），JSON 中会输出这两个**数字 ID**，但没有分区名称。

### 1.4 结论

- **已满足**：用户要求的就是附图 2 那种扁平字符串数组，2.22 的 JSON `tags` 与之一致；评论里要的简介，2.22 也会写入 `description`（为空时省略）。
- 不算缺陷、但值得记录的局限：
  1. 标签获取失败与"本来就没有标签"在 JSON 中无法区分（这两种情况都没有 tags 键）；
  2. 只有投稿视频有 tags，番剧、课程走 `styles` → NFO `<genre>`；
  3. 话题、BGM 一类的标签也会混在同一个数组里（【推断】：接口返回的元素中带类型字段，常见取值有 `old_channel` / `topic` / `bgm` 等，本次按约束没有调用接口核实，取值以 P1 阶段的录制样本为准）；
  4. 分区只有数字 ID，没有名称。
- PR #503 合入 main 时会自动关闭 #494，不需要额外处理。如果维护者想说明"类型（话题/BGM）未区分"，可以在关闭后补一条说明（由维护者决定，本次没有发表任何评论）。

### 1.5 3.x 元数据中的表达（建议）

原则：**兼容生态优先，富信息放到并列字段里**。

| 字段 | 类型 | 说明 |
|---|---|---|
| `tags` | `string[]` | 与 2.x、yt-dlp/tubeup 同形，按接口返回顺序排列，去重。媒体服务器刮削和用户脚本最常用的就是这个字段 |
| `tag_details` | `[{ id: u64, name: string, kind: "normal" \| "topic" \| "bgm" \| "channel" \| "unknown", raw_type: string? }]` | 可选。`kind` 是 core 归一化后的枚举；`raw_type` 原样保留接口字段，避免将来 B 站新增取值时丢失信息 |
| `tags_status` | `"ok" \| "empty" \| "unavailable"` | 区分"没有标签"和"获取失败（风控或网络）"，媒体库可以据此标记"可刷新" |
| `category` | `{ id: u32, name: string?, id_v2: u32?, name_v2: string? }` | 分区。2.x 只有数字 ID。【推断】稿件详情接口带有分区名称字段，名称在 P1 用录制样本确认 |
| `description` | `string` | 与 2.x 同名；空字符串和缺失的处理规则写进 schema（建议一律输出键，值为空字符串） |

- NFO：`<tag>` 只写 `tags`；分区名称可以写成 `<genre>`（需要可配置，因为有的刮削器会把 genre 当作类型筛选）。
- 验收（P3 元数据）：① 有标签的样本 JSON `tags` 非空且为字符串数组；② 模拟标签接口 412 时 `tags_status = "unavailable"`，主产物不受影响（与 #488 的降级原则一致）；③ 含 `<`、`&` 的标签在 NFO 中合法。
- 需要修订的 3.x 文档：Plan 6.4 删除 #494 这一行；6.1 中 #494 的验收要点改为"JSON 含 `tags: string[]` 与 `description`；标签获取失败不影响主产物"；设计草案里的元数据 schema 加入上表字段。

---

## 2. #486「网页上能播放，但下载提示无法解析下载地址；CDN 切到"其他地区"就正常」

### 2.1 issue 原文【证据】

- 状态：OPEN，标签 `故障(bug)`，2026-10-26，版本 2.21.0，Windows 11，"网络为广东联网"。
- 现象：同一个播放列表、同一个 UP 主，大部分视频能下载，少数视频"一直"提示无法解析下载地址；把 CDN 地区切到"其他地区"后就正常。
- 错误日志栏**为空**；截图文字是："下载失败 / 无法解析下载地址 / 无法获取有效的下载链接（9 个候选覆盖 9 个 CDN 节点，均已探测失败）"。
- 该文案与 `v2.21.0:src/util/network/download_url.py:145` 一致，可以确认是 2.21 的滑动窗口探测版本（分层时间预算已在 2.21 之前移除，所以"预算截断兜底层"这一旧根因可以排除）。

### 2.2 2.x 的地区与候选逻辑【证据】

| 环节 | 位置 | 行为 |
|---|---|---|
| 取流 | `src/util/download/downloader/parse_worker.py:166-182`；`src/util/parse/parser/base.py:143-155` | playurl 的参数只有 bvid/cid/qn/fnver/fnval/fourk，**与地区设置无关** |
| 收集 URL | `src/util/download/parse/query_worker.py:30-42` | 收集 `baseUrl/base_url/backupUrl/backup_url/url` |
| 过滤 | `src/util/network/cdn.py:123-155` | 按主机名黑名单过滤：`mcdn`、`pcdn`、`szbdyd.com`、`mountaintoys.cn`、`upos-sz-mirror14b`、两个 P2P 域名；全部被过滤时退回原始列表（`cdn.py:82-87`） |
| 改写 | `cdn.py:163-184, 207-212` | **地区唯一的作用**：CN 时把每条原始 URL 的 host 改写成 8 个国内镜像（`config.py:255-288`：华为 08c/hw/hwb、腾讯 cos/cosb/coso1、阿里 ali/alib）；OV 时改写成 2 个（`config.py:300-309`：aliov、cosov）。会员购课程链接不改写（`cdn.py:157-161`） |
| 排序 | `cdn.py:91-103` | `prefer_cdn_server_provider` 默认为 True（`config.py:440`），此时改写后的链接排在前面，**原始链接作为兜底排在后面**；冷却中的节点移到所在层的末尾（`cdn.py:105-120`） |
| 探测 | `download_url.py:88-151, 154-229` | 滑动窗口，并发 4，单请求超时 5s，`retries=0`；同一节点只请求一次（`failed_hosts`）；HEAD，遇到 405 或拿不到大小时改用 `Range: bytes=0-0` GET；PoolTimeout 视为"无结论"，补测一轮 |
| 判定大小 | `download_url.py:288-305` | **Content-Type 为空或含 text/json 时一律判为 0**，然后取 Content-Range 总长或 Content-Length |
| 健康度 | `download_url.py:210-216`；`cdn.py:18-19, 36-48` | 除 PoolTimeout 外的**所有**失败（包括 HTTP 403/404 和"文件大小无效"）都计入节点失败；连续 2 次失败后冷却 180s（只降低优先级，不剔除） |
| 全部失败 | `download_url.py:137-151` | 日志只记录前 8 条原因（`reasons[:8]`），抛出 RuntimeError；**没有跨地区回退** |
| 任务重试 | `parse_worker.py:27-28, 69-114` | 最多 2 次，间隔 3s；重试会重新请求 playurl，但**地区不变** |
| 选流 | `src/util/download/parse/video_info.py:143-169, 224-235` | 只选一个"画质 × 编码"的流去探测；这个流的候选全部失败后，**不会换同画质的其他编码再试** |
| 地区检测 | `src/util/network/area.py:23, 48, 50-83`；`gui/interface/main_window.py:419-420, 538-570` | 只在首次启动时调用 zone 接口一次：86/852/853/886 归为 CN，其余归为 OV；之后只能由用户手动切换 |

### 2.3 截图数字的推算【证据 + 推断】

- CN 模式下，候选数 = 过滤后剩余的原始 URL 数 n × 8 个镜像 + n 条原始 URL（去重后）。"9 个候选、9 个节点"只有一个解：**n = 1，且这条原始 URL 的 host 不是 8 个国内镜像之一**（否则去重后只剩 8 个）。
- 由此推断，这次 playurl 返回的 base/backup 中，只有 1 条通过了黑名单，其余是 mcdn/pcdn/mirror14b 一类的节点（也可能接口本来就只给了 1 条）。不可能是"全部被过滤、退回原始列表"的情况：那样 n ≥ 2，候选数至少是 18。
- 切到 OV 后，候选 = aliov + cosov + 同一条原始 URL，共 3 个。原始 URL 在 CN 模式下已经失败，所以**OV 模式下成功的大概率是 aliov 或 cosov**【推断】。2.x 探测成功时不记录胜出的 host（`download_url.py:129-130, 218-225`），所以这一点无法从日志确认。

### 2.4 可能根因

| 编号 | 假设 | 性质 | 支持 | 反对或疑点 |
|---|---|---|---|---|
| H1 | **个别文件在国内镜像桶上不可用**（改写后返回 403/404），海外镜像能回源取到；唯一剩下的原始 URL 又是一个探测不通的节点 | 推断（**最可能**） | 只影响"少数视频"且每次都失败，说明问题按文件出现，不是网络整体不通；代码里已有同类先例：会员购课程"只有部分节点有这份数据"（`cdn.py:157-161`） | 缺少每个节点的 HTTP 状态码（日志栏为空） |
| H2 | 原始 URL 所在的节点（例如运营商边缘缓存或未被拉黑的 P2P 类节点）对 HEAD/Range 的响应不带 Content-Type 或状态异常，被 `_extract_file_size` 判为"文件大小无效" | 推断 | `download_url.py:288-292` 对 Content-Type 的要求比"能下载"更严格 | 只能解释原始 URL 为什么失败，解释不了 8 个国内镜像为什么也失败；需要配合 H1 |
| H3 | 签名参数与源站存储类型绑定（URL 中的 `os=`、`og=` 等），改写 host 后部分镜像拒绝 | 推断（H1 的一种具体形式） | 海外列表中的 Akamai 改写后一律 403（`config.py:290-298` 的注释）是同类现象 | 国内镜像对大多数视频改写后都能用 |
| H4 | 地区或运营商网络对国内镜像域名整体不通 | 推断（**可能性低**） | — | 用户说大部分视频正常，与节点整体不通相矛盾 |

代码层面的放大因素（都是【证据】，但它们本身不是根因）：

1. **没有跨地区回退**（`download_url.py:137-151`）：明明有可用的海外镜像，也不会去试；
2. **任务重试时地区不变**（`parse_worker.py:69-114`）：重试会走同一条失败路径；
3. **不换编码**（`video_info.py:143-169`）：同画质的 AVC/HEVC/AV1 往往存放在不同对象中，换一个编码可能就能下载【推断】；
4. **对象级失败计入节点健康度**（`download_url.py:210-216`）：同一列表中出现几个 H1 类视频，就会让健康的国内镜像冷却 180s，之后的任务虽然不会因此失败，但顺序和耗时都会受影响；
5. **诊断信息不全**：日志只记录 8 条原因（`download_url.py:142`），9 个候选时会丢 1 条；成功时不记录胜出节点；用户看到的提示里没有任何状态码。

### 2.5 3.x 需要写进 P3 验收的行为（建议替换 Plan 6.2 中 #486 这一行的验收描述）

1. **地区只表示优先顺序，不再划分候选集合**：候选 = 原始 URL + 首选地区镜像 + 另一地区镜像（排在最后）。或者等价实现：首选集合全部失败后，自动用另一地区的镜像再探测一轮。无论哪种实现，**都不需要用户手动切换地区**。
2. **逐级回退链**：首选地区 → 另一地区 → 重新请求一次 playurl（拿新的 URL 集合）→（可配置，默认开启）同画质的其他编码 → 失败。每一级都记一条结构化事件（`fallback_stage`）。
3. **失败分类**：分为节点级（DNS/连接/TLS/超时）、对象级（403/404/416、大小无效）、无结论（连接池排队）三类。**只有节点级失败计入 HostHealth**；对象级失败只在当前任务、当前文件内跳过。
4. **判定放宽**：只要是 200/206 且带 Content-Length 或 Content-Range，就认为可下载；只有明确是 `text/html`、`json` 时才拒绝，Content-Type 缺失不算失败。
5. **可诊断**：错误结构列出**全部**节点及原因（不截断）、使用的地区、已经走到哪一级回退；成功时在 info 级别记录胜出节点及所在层级；诊断导出（`doctor`）里包含最近 N 次的探测摘要（URL 查询参数脱敏）。
6. **用假 CDN 做测试**（不访问 B 站）：
   - 用例 A：国内镜像对对象 X 返回 403、海外镜像返回 206，任务成功，事件中有 `fallback_stage = other_area`，HostHealth 不记录国内镜像失败；
   - 用例 B：全部返回 403，报错中列出所有节点，总耗时有明确上限；
   - 用例 C：原始 URL 返回 206 但没有 Content-Type，判为成功；
   - 用例 D：预览链路（2.x 中对应 `parse/preview/worker.py:85`）的行为与 A–C 一致。
7. **2.x 复现**（P3 开始前完成，作为设计输入）：请维护者向报告者索取一个 BV 号和 `app.log` 中"全部候选链接探测失败"那一行（包含各节点原因），并确认切换到 OV 后是哪个节点胜出。本次按约束没有在 GitHub 上留言。

### 2.6 关于"2.22.x 修不修"（Plan 6.4）

- 选项 A（成本低）：在 2.22.x 中，全部候选失败后把另一地区的镜像追加到候选末尾再探测一轮（改动集中在 `cdn.py` 和 `download_url.py`），同时补全日志（不截断原因、记录胜出节点）。这样至少能拿到根因数据。
- 选项 B：2.x 不修，只在 issue 下补一条"临时办法：切换到其他地区"，作为 3.x 的设计输入保留。
- 本报告不替维护者做选择；无论选哪个，§2.5 第 7 条的根因数据都应该在 P3 之前拿到。

---

## 3. #509 与 #507：修复提交与自动关闭

### 3.1 提交事实【证据】

| 提交 | 内容 | 所在分支（`git branch -a --contains`） | 是否在 `origin/main` 中 | 正文中的关键字 |
|---|---|---|---|---|
| `27bd63cd`（2026-11-28 10:17） | 经代理下载时，隧道握手失败的连接不再永久占住连接池 | `refactor/quality-baseline`、`origin/refactor/quality-baseline` | 否（`merge-base --is-ancestor` 返回 false） | `Closes #509` |
| `fe86147e`（2026-11-27 22:11） | 只下载附加文件的任务，打开文件位置时不再误报文件不存在 | 同上 | 否 | `Closes #507` |

- 在 `origin/main..refactor/quality-baseline` 的 33 个提交中，只有这两个提交带关闭关键字（用 `git log` 加 grep 检查 close/fix/resolve）。
- PR #503（`refactor/quality-baseline` → `main`，OPEN，MERGEABLE，33 个提交）的提交列表**包含** `fe86147e` 和 `27bd63cd`。
- PR #503 正文中的关闭关键字只有 #488、#490、#493、#494、#497、#498、#499，**没有 #507、#509**（正文里的更新日志同样漏了这两条，Plan 5.2 已经提到过）。
- 当前状态：#507 OPEN；#509 OPEN（没有标签）；#505 已手动关闭；#485 已关闭。PR #506 正文只写了"相关issue：…/505"，不是关闭关键字；而且它合入的是非默认分支，就算写了关键字也不会生效。

### 3.2 仓库合并设置【证据】（`gh api repos/ScottSloan/Bili23-Downloader`）

`default_branch = main`；merge、squash、rebase 三种方式都允许；`squash_merge_commit_message = COMMIT_MESSAGES`；`merge_commit_message = PR_TITLE`。上一次开发分支合入 main（PR #480，`50594cd1`）用的是 merge commit。

### 3.3 结论

GitHub 的规则是：提交说明里的关闭关键字，在**该提交进入默认分支时**生效；PR 正文里的关键字，在 PR 合入默认分支时生效。

| 合并方式 | #507 / #509 是否自动关闭 | 原因 |
|---|---|---|
| merge commit（沿用 #480 的做法） | **会** | 原提交随合并进入 main |
| rebase merge | **会** | 提交的 SHA 会变，但说明保持不变 |
| squash（默认生成的说明） | **会** | 仓库设置为 `COMMIT_MESSAGES`，squash 提交的正文会拼接所有提交的说明，包括这两个 `Closes` |
| squash 并且手工改写了说明 | **不会** | 关键字被删掉了 |

另外，#494 等 7 个 issue 由 PR 正文关闭，不受合并方式影响。#486、#501、#495 等没有被引用，合并后保持打开，这是预期结果。

### 3.4 发布后需要人工核对的事项

1. `gh issue view 507 509 494 488 490 493 497 498 499 -R ScottSloan/Bili23-Downloader --json number,state,stateReason,closedAt`：9 个 issue 都应为 CLOSED / COMPLETED。
2. 在 #507、#509 的时间线中确认是"closed this as completed in <commit>"，而不是手动关闭的；如果没有自动关闭（例如 squash 时改了说明），由维护者手动关闭，并注明修复版本 v2.22.0。
3. 核对 PR #503 正文、CHANGELOG 和 Release Notes 三者一致：补上 #507、#509、弹幕后缀（#505/#506）、加密存储；日期统一（CHANGELOG 写的是 12-01，PR 写的是 12-15）。
4. #486 保持打开，并按 §2.6 的选择补充说明；#498 评论中"一键刷新元数据"的请求，确认是否另开 issue 跟踪（3.x 由媒体库承接，P6）。
5. 如果 #494 关闭后用户追问"类型（话题/BGM）"，引用 §1.5 说明 3.x 的计划。
6. 发布后删除已合入的 `ci/mac-sign` 分支（Plan 5.1 已列为"可删除"）。

需要修订的 3.x 文档：Plan 6.4 中 #509/#507 一行改为"提交正文含 Closes，随 PR #503 进入 main 时自动关闭；发布后按 R6 §3.4 核对"；6.1 表格不变。

---

## 4. 本机 Windows 标识核实（只读）

### 4.1 命令与结果【证据】

| 检查 | 命令（摘要） | 结果 |
|---|---|---|
| 卸载项 HKCU | `reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{B096F0C1-D105-4EF9-86E1-5E87DA884EA4}_is1"` | 错误：系统找不到指定的注册表项或值（exit 1） |
| 卸载项 HKLM（64 位视图） | 同上，换成 `HKLM\Software\...` | 找不到（exit 1） |
| 卸载项 HKLM（32 位视图） | `HKLM\Software\WOW6432Node\...\Uninstall\{B096...}_is1` | 找不到（exit 1） |
| 按名称搜索卸载项 | 对上面三个 `Uninstall` 根键执行 `reg query <根键> /s /f "Bili23" /d` | 都是 0 个匹配 |
| HKCU 下的键名 | `reg query "HKCU\Software" /s /k /f "Bili23"`，以及 `/f "scottsloan"` | 都是 0 个匹配 |
| `%APPDATA%\Bili23 Downloader\` | `ls`（只列名称） | **存在**。一级条目：`config.json`、`crashdumps/`、`history.db`（+`-shm`、`-wal`）、`locks/`、`logs/`、`task.db`（+`-shm`、`-wal`）、`thumbnail.db`（+`-shm`、`-wal`）。`locks/` 里只有 `instance.lock`。**没有** 1.x 的 `user.json` |
| `%APPDATA%` 下的其他相关目录 | `ls %APPDATA% \| grep -iE "bili\|23\|scott"` | 只有 `Bili23 Downloader/` |
| `%LOCALAPPDATA%` | `ls %LOCALAPPDATA% \| grep -iE "bili\|23\|scott"`；`%LOCALAPPDATA%\Programs` | **没有相关目录** |
| 安装目录、快捷方式 | `Program Files`、`Program Files (x86)`、开始菜单（用户级和全局）、桌面 | 都没有 Bili23 相关条目 |
| 凭据管理器 | `cmdkey /list`，只用 grep 筛选"目标"行中的 bili/23/scott | 共 7 个目标，**没有**与 Bili23 相关的条目（没有输出任何凭据内容） |
| 3.x 目录 | `ls "%APPDATA%\com.scottsloan.bili23.next"`、`ls "%LOCALAPPDATA%\com.scottsloan.bili23.next"` | **都不存在**（符合预期） |

**解读**：这台机器是开发机，2.x 通过源码或便携版运行过（数据目录存在且最近有写入），但从没执行过 Inno 安装包。所以本机**无法验证** NSIS 钩子"检测到 2.x 并调用卸载程序"这条正向路径，只验证了反向路径：没有安装时不提示。正向路径需要在干净的虚拟机或 runner 上，先装 2.22 安装包再验证。

### 4.2 代码侧标识来源【证据】

| 标识 | 位置 |
|---|---|
| 数据目录 | `src/main.py:88-90`、`src/util/common/config.py:819-820`：**在导入期**取 `QStandardPaths.AppDataLocation`，此时还没有调用 `setApplicationName`（`main.py:521-524` 的注释明确要求必须这样），所以取到的是 Roaming 根目录，再手工拼接 `"Bili23 Downloader"`。`stdio_bridge.config_path()`（`src/util/mcp/stdio_bridge.py:34, 99-114`）按同样的规则推导 |
| 单实例 | `main.py:347-350`：`instance.lock`、`bili23_downloader_single_instance`、`APP_MUTEX_NAME = "B096F0C1-D105-4EF9-86E1-5E87DA884EA4"`（`main.py:382, 626-637` 调用 `CreateMutexW`） |
| 凭据 | `src/util/common/secret/__init__.py:13-17, 40`：Windows 用 DPAPI，密文写在 `config.json` 里（不进凭据管理器）；Linux 用 Secret Service，属性为 `{"application": "Bili23 Downloader", "name": <字段名>}`（`secret_service.py:266-269`）；macOS 用钥匙串，service 为 `Bili23 Downloader`、account 为字段名（`keychain.py:33-41`）。测试中的服务名是 `"Bili23 Downloader (pytest)"`（`test/conftest.py:52`） |
| Windows 安装 | `assets/setup.iss:5, 10, 15, 24, 25, 41, 45`：AppName `Bili23 Downloader`、exe `Bili23.exe`、AppId `{B096F0C1-…}`、`AppMutex` 与运行时 Mutex 同名、`{autopf}\Bili23 Downloader`、**以 64 位模式安装、需要管理员权限**（`PrivilegesRequired=lowest` 被注释掉） |
| Windows 其他产物 | `.github/workflows/publish.yml:205`（便携 zip）、`:277`（Win7 安装包，同一份 setup.iss） |
| macOS | `publish.yml:738-767`：`Bili23-Downloader.app`（**带连字符**）、`CFBundleIdentifier = com.scottsloan.bili23`、`CFBundleName = Bili23 Downloader`、**没有 CFBundleDisplayName**、`LSUIElement = true`；dmg 为 `Bili23-Downloader_<ver>_macos_<arch>.dmg`（`:841`） |
| Linux | `publish.yml:401`（deb `Package: bili23-downloader`）、`:506`（rpm `Name: bili23-downloader`）、`:391-393`（`/opt/Bili23-Downloader`）、`:387, 433`（deb 入口 `/usr/local/bin`）、`:479`（rpm 入口 `/usr/bin`）、`:432, 438`（`Name=Bili23 Downloader`、`StartupWMClass=bili23-downloader`）、`:570`（AppImage 的 desktop 文件）；`assets/com.scottsloan.bili23.metainfo.xml:8, 36, 47`；`src/main.py:526`（`setDesktopFileName("bili23-downloader")`） |
| 1.x（`origin/classic`） | `src/utils/config.py:597-603`（三个平台的数据目录）；`setup.iss:4, 10, 21, 30, 33, 42`（**与 2.x 相同的 AppId、exe、Mutex、安装目录、64 位模式**）；`.github/workflows/build_release.yml`（Windows 产物是 zip；Linux deb 的 `Package: bili23-downloader`，安装到 `/opt/bili23-downloader`（**小写**），入口 `/usr/bin/bili23-downloader`，desktop 文件 `bili23-downloader.desktop`） |

### 4.3 与 Plan 9.4 标识表逐项比对

| 行 | 9.4 现在的写法 | 核实结果 | 判定 |
|---|---|---|---|
| 数据目录（Windows） | 1.x、2.x 都是 `%APPDATA%\Bili23 Downloader` | 本机存在；代码一致 | 一致 |
| 数据目录（macOS、Linux） | 1.x：`~/.config/…`；2.x：`~/.local/share/…` | 代码一致（本机无法实测，见 §5） | 一致，待实测 |
| 9.4 表下方的注释 | "与 Qt 的 `AppDataLocation + applicationName` 一致" | 实际是导入期在**没有** applicationName 时取 AppDataLocation，再手工拼接 `Bili23 Downloader` | **措辞不准确**（①） |
| 凭据服务名 | 2.x 为 `Bili23 Downloader`（Secret Service / Keychain）；Windows 用 DPAPI | 本机凭据管理器中确实没有条目；Linux 用的属性名是 `application`/`name`，不是 keyring 库的 service/username 约定 | 一致；建议补充属性名（②，用于检查清单） |
| 单实例 | "Windows 命名 Mutex" | 名称是 `B096F0C1-D105-4EF9-86E1-5E87DA884EA4`（与 Inno AppMutex 同名） | **遗漏名称**（③） |
| Windows 安装，1.x 列 | "—" | 1.x 使用**同一个** AppId、安装目录、`Bili23.exe` 和 Mutex | **不一致**（④）：对 Windows 来说，1.x 和 2.x 是同一个产品，3.x 的检测也会命中 1.x |
| Windows 安装，2.x 列 | AppId、`{autopf}\Bili23 Downloader` | 一致；但没写 exe 名 `Bili23.exe`、卸载项所在位置（管理员 + 64 位模式 → `HKLM` 64 位视图），也没写 2.x 还有便携 zip 和 Win7 安装包 | **遗漏**（⑤）：NSIS 钩子需要明确查哪些视图；便携版用户没有卸载项，检测不到 |
| macOS，2.x 列 | `Bili23 Downloader.app` | 实际是 `Bili23-Downloader.app`（带连字符）；没有 CFBundleDisplayName；`LSUIElement=true` | **不一致**（⑥）。结论不受影响（3.x 的 `Bili23 Downloader Next.app` 与它也不重名），但"同名会覆盖"这条理由的前提需要更正 |
| Linux 包，1.x 列 | "—" | 1.x deb 同样叫 `bili23-downloader`，安装到 `/opt/bili23-downloader`（小写），入口 `/usr/bin` | **不一致**（④'）：检测依据要加上小写路径 |
| Linux 包，2.x 列 | `bili23-downloader`、`/opt/Bili23-Downloader`、`/usr/bin` 或 `/usr/local/bin` | 一致（deb 用 `/usr/local/bin`，rpm 用 `/usr/bin`） | 一致 |
| Linux desktop、WM_CLASS、图标、metainfo | 2.x 列的写法 | 一致；另外还有 AppImage 产物（没有包管理器记录） | 一致；建议补充 AppImage |
| 3.x 数据目录 | `%APPDATA%\com.scottsloan.bili23.next` | 本机不存在；`%LOCALAPPDATA%` 下也不存在 | 无冲突 |
| 3.x 缓存与日志（ADR-002 §2） | `%LOCALAPPDATA%\<id>\`，日志在 `logs\` 下 | 2.x 在 `%LOCALAPPDATA%` 下没有任何东西，不冲突；但【推断】Tauri 在 Windows 上默认把 WebView2 的用户数据放在 `%LOCALAPPDATA%\<identifier>\EBWebView`，与 core 的缓存根目录是同一个 | **ADR 遗漏**（⑦）：需要在 P5 实测确认 |

### 4.4 对 3.x 文档的修订建议

- **Plan 9.4 标识表**
  - "Windows 安装"行：1.x 列改为"与 2.x 相同（AppId `{B096…}`、`{autopf}\Bili23 Downloader`、`Bili23.exe`、AppMutex 同名）"；2.x 列补上 exe 名 `Bili23.exe`，以及"安装包要求管理员权限、以 64 位模式安装，卸载项位于 `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{B096…}_is1`（64 位视图）；另有便携 zip 与 Win7 安装包"。
  - "单实例"行：补上 Mutex 名 `B096F0C1-D105-4EF9-86E1-5E87DA884EA4`。
  - "macOS"行：2.x 改为 `Bili23-Downloader.app`（CFBundleName 为 `Bili23 Downloader`，没有 CFBundleDisplayName）。
  - "Linux 包"行：1.x 列改为 deb `bili23-downloader`、`/opt/bili23-downloader`、`/usr/bin/bili23-downloader`；2.x 列补上 AppImage。
  - 表下方的注释改为："2.x 数据目录 = 导入期（尚未设置 applicationName 时）的 `QStandardPaths.AppDataLocation` + 固定子目录 `Bili23 Downloader`；`stdio_bridge.config_path()` 按同一规则推导。Windows 已于 2026-11-28 在开发机上核实（R6）。"
- **Plan 9.4「检测到 2.x 时提示卸载」与 ADR-002 §4**
  - Windows 检测依据：按顺序查 `HKLM` 64 位视图 → `HKLM\WOW6432Node` → `HKCU` 下的 `{B096…}_is1`（NSIS 中需要 `SetRegView 64`）；读取 `DisplayVersion`，以便在提示中说明是 1.x 还是 2.x；卸载程序取 `UninstallString`（2.x 是管理员安装，调用时会弹出 UAC）。
  - 文案从"检测到 2.x"改为"检测到旧版 Bili23 Downloader（版本 x.y）"。
  - 明确写出已知漏检：便携版、源码运行、AppImage 用户没有安装记录，检测不到。由于只是提示，可以接受。
  - Linux 检测依据加上 `/opt/bili23-downloader`（1.x）。
- **ADR-002 背景**：把"凭据：服务名 `Bili23 Downloader`"改为"Linux/macOS 密钥库服务名 `Bili23 Downloader`（Linux 属性为 `application`/`name`）；Windows 用 DPAPI 存在配置文件里，不进凭据管理器（R6 已在本机核实）"；把"macOS 应用包 `Bili23 Downloader.app`"改为 `Bili23-Downloader.app`。
- **ADR-002 §2**：加一条"WebView2 用户数据目录（Tauri 默认是 `%LOCALAPPDATA%\<id>\EBWebView`）也在缓存根目录下，清理缓存时不能删它；P5 实测确认实际位置，如有需要，通过配置把它移到单独的子目录"。
- **ADR-002「验证方式」**：加上"Windows 正向路径（装有 2.22 安装包时 NSIS 钩子会提示）只能在干净的虚拟机或 runner 上验证；开发机上没有卸载项（R6）"。

---

## 5. macOS / Linux 核实检查清单（在 GitHub runner 或志愿者机器上执行）

> 目的：逐项核实 9.4 和 ADR-002 中 2.x 一列的写法，并确认 3.x 的目录尚不存在。**所有命令都不输出凭据内容**。runner 上需要先安装 2.22 的正式产物，并启动一次（runner 上可以启动；志愿者机器上如果已经装有 2.x，则不需要再启动）。结果写进 porting-ledger。

### 5.1 macOS（`macos-latest` arm64 与 `macos-15-intel` 各跑一次）

```bash
# 0. 安装（仅 runner）：挂载 2.22 dmg，复制到 /Applications
hdiutil attach "Bili23-Downloader_2.22.0_macos_arm64.dmg" -nobrowse -mountpoint /Volumes/b23
cp -R "/Volumes/b23/Bili23-Downloader.app" /Applications/ && hdiutil detach /Volumes/b23

# 1. 应用包名与 Bundle ID（期望：Bili23-Downloader.app / com.scottsloan.bili23 / CFBundleName=Bili23 Downloader / 无 CFBundleDisplayName）
ls -d /Applications/*Bili23*.app
mdfind "kMDItemCFBundleIdentifier == 'com.scottsloan.bili23'"
/usr/libexec/PlistBuddy -c "Print :CFBundleIdentifier" "/Applications/Bili23-Downloader.app/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Print :CFBundleName" "/Applications/Bili23-Downloader.app/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Print :CFBundleDisplayName" "/Applications/Bili23-Downloader.app/Contents/Info.plist" 2>&1   # 期望报 Does Not Exist

# 2. 启动一次再退出（仅 runner），以便生成数据目录
open -a "/Applications/Bili23-Downloader.app"; sleep 20; osascript -e 'quit app "Bili23-Downloader"' || pkill -f "Bili23-Downloader.app"

# 3. 数据目录（期望：存在 ~/Library/Application Support/Bili23 Downloader，只列名称）
ls -1 "$HOME/Library/Application Support/Bili23 Downloader"
ls -1 "$HOME/Library/Application Support/Bili23 Downloader/locks"          # 期望 instance.lock
ls -d "$HOME/Library/Caches/"*[Bb]ili23* "$HOME/Library/Logs/"*[Bb]ili23* 2>&1   # 期望不存在

# 4. 钥匙串条目（只看属性，不加 -w/-g，不会输出密码；没有登录过时期望 "could not be found"）
security find-generic-password -s "Bili23 Downloader" 2>&1 | grep -E '"svce"|"acct"|could not be found'

# 5. 3.x 目录（期望全部不存在）
ls -d "$HOME/Library/Application Support/com.scottsloan.bili23.next" \
      "$HOME/Library/Caches/com.scottsloan.bili23.next" \
      "$HOME/Library/Logs/com.scottsloan.bili23.next" 2>&1
mdfind "kMDItemCFBundleIdentifier == 'com.scottsloan.bili23.next'"
```

### 5.2 Linux（`ubuntu-latest` x64 + ubuntu arm64 runner；再加一个 Fedora 容器或志愿者机器验证 rpm）

```bash
# 0. 安装（仅 runner）
sudo apt-get install -y ./Bili23-Downloader_2.22.0_linux_x64.deb          # Fedora: sudo dnf install ./...rpm

# 1. 包与安装位置（期望：包名 bili23-downloader；/opt/Bili23-Downloader；deb 入口 /usr/local/bin，rpm 入口 /usr/bin）
dpkg -s bili23-downloader 2>/dev/null | grep -E '^(Package|Version|Status):' || rpm -q bili23-downloader
dpkg -L bili23-downloader 2>/dev/null | grep -E '^/(opt|usr/(local/)?bin)/' | head || rpm -ql bili23-downloader | grep -E '^/(opt|usr/bin)/' | head
ls -d /opt/Bili23-Downloader /opt/bili23-downloader 2>&1                   # 后者是 1.x 路径，期望不存在
command -v bili23-downloader

# 2. desktop / 图标 / metainfo（期望：Name=Bili23 Downloader，StartupWMClass=bili23-downloader，Icon=bili23-downloader）
grep -E '^(Name|Exec|Icon|StartupWMClass)=' /usr/share/applications/bili23-downloader.desktop
ls /usr/share/icons/hicolor/scalable/apps/bili23-downloader.svg /usr/share/metainfo/com.scottsloan.bili23.metainfo.xml
grep -oE '<id>[^<]+</id>' /usr/share/metainfo/com.scottsloan.bili23.metainfo.xml

# 3. 启动一次再退出（仅 runner，需要 xvfb）；顺便核对 WM_CLASS
xvfb-run -a bash -c 'bili23-downloader & sleep 20; xprop -root _NET_CLIENT_LIST >/dev/null 2>&1; \
  for w in $(xdotool search --classname bili23-downloader 2>/dev/null); do xprop -id $w WM_CLASS; done; pkill -f bili23-downloader'

# 4. 数据目录（期望：~/.local/share/Bili23 Downloader 存在；~/.config/Bili23 Downloader 只有 1.x 用户才有）
echo "XDG_DATA_HOME=${XDG_DATA_HOME:-<unset>}"
ls -1 "${XDG_DATA_HOME:-$HOME/.local/share}/Bili23 Downloader"
ls -1 "${XDG_DATA_HOME:-$HOME/.local/share}/Bili23 Downloader/locks"
ls -d "$HOME/.config/Bili23 Downloader" 2>&1
stat -c '%a %n' "${XDG_DATA_HOME:-$HOME/.local/share}/Bili23 Downloader/config.json"   # 期望 600（只看权限，不读内容）

# 5. Secret Service 条目（只输出属性行，过滤掉 secret 行；没有 keyring 守护进程的 runner 上，期望 2.x 退回明文、条目为空）
secret-tool search --all application "Bili23 Downloader" 2>&1 | grep -E '^(\[|label|attribute\.)'

# 6. 3.x 目录（期望全部不存在）
ls -d "${XDG_CONFIG_HOME:-$HOME/.config}/com.scottsloan.bili23.next" \
      "${XDG_DATA_HOME:-$HOME/.local/share}/com.scottsloan.bili23.next" \
      "${XDG_CACHE_HOME:-$HOME/.cache}/com.scottsloan.bili23.next" 2>&1
ls /usr/share/applications/com.scottsloan.bili23.next.desktop 2>&1
dpkg -s bili23 2>&1 | head -1; rpm -q bili23 2>&1                        # 3.x 包名，期望未安装
```

### 5.3 Windows 正向路径（补本机缺的那部分；在 `windows-latest` runner 或干净的虚拟机上执行）

```powershell
# 静默安装 2.22（管理员）
Start-Process .\Bili23-Downloader_2.22.0_windows_x64.exe -ArgumentList '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART' -Wait
# 期望只有 HKLM 64 位视图中存在；读 DisplayName/DisplayVersion/UninstallString/InstallLocation
foreach ($p in 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall',
               'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall',
               'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall') {
  $k = Join-Path $p '{B096F0C1-D105-4EF9-86E1-5E87DA884EA4}_is1'
  if (Test-Path $k) { Get-ItemProperty $k | Select-Object PSPath,DisplayName,DisplayVersion,UninstallString,InstallLocation } else { "absent: $k" }
}
Test-Path "$env:ProgramFiles\Bili23 Downloader\Bili23.exe"
Get-ChildItem "$env:ProgramData\Microsoft\Windows\Start Menu\Programs" -Filter '*Bili23*'
# 启动一次后再看数据目录（只列名称）和凭据管理器（只看目标名）
Get-ChildItem "$env:APPDATA\Bili23 Downloader" -Name
cmdkey /list | Select-String -Pattern 'Bili23|scottsloan'
Test-Path "$env:APPDATA\com.scottsloan.bili23.next", "$env:LOCALAPPDATA\com.scottsloan.bili23.next"
```

---

## 附：本次没有做的事

- 没有调用 B 站接口：tag_type 的取值、分区名称字段、#486 的复现都留到 P1/P3 用录制样本或由维护者完成。
- 没有在 GitHub 上留言：§2.5 第 7 条、§3.4 中需要在 issue 下补充说明的事项，都由维护者执行。
- 没有读取 `config.json`、日志和数据库的内容；`cmdkey` 只筛选了目标名。

## 后续注记（2026-12-04，2.x #569）

> 本报告是 P0 前的只读调研，正文保留原样。2.x 在冻结点之后的 `7637ac8e`（PR #569，Discussion #561）找到了一类"全部候选探测失败"的根因，3.x 随之对齐（porting-ledger 第 22 行，有意差异 D22 修订、D24、D25）。以本节为准：

1. §2.2 中"探测：HEAD，遇到 405 或拿不到大小时改用 `Range: bytes=0-0` GET"：#569 起 2.x 只发一次 Range GET。根因【事实，来自 2.x 提交说明】是 upos-sz-mirrorcosov 对 HEAD 回 567、对 Range GET 回 206，而海外默认列表只有 aliov、cosov 两个节点。#486（国内）是否同一根因仍未确认（等 E4）【推断：可能部分相关，H2 中"对 HEAD/Range 的响应状态异常"一条与之吻合】。
2. §2.5 第 1 条"地区只表示优先顺序"：#569 起 2.x 与 3.x 都不再区分地区，候选 = 原始地址（在前）+ 合并后的镜像表（兜底）；第 2 条回退链的前两级相应改为"原始地址 → 镜像"；第 6 条用例 A 改为"原始地址与前两个镜像返回 403、最后一个镜像返回 206"，回退级别为 `mirror`（`crates/download/tests/fetch.rs` 的 `r6_case_a_mirror_wins_and_object_failures_do_not_cool_nodes`）。

## v2.22.0 发布后的核对（2026-12-04）

> 按 §3.4 用 `gh` 只读核对，没有在 GitHub 上评论或关闭任何 issue。

1. §3.4 第 1 条：#488、#490、#493、#494、#497、#498、#499、#507、#509 都是 CLOSED / COMPLETED，关闭时间为 2026-12-04 11:43（UTC），即 PR #503 合入 main 的时刻。
2. §3.4 第 2 条：#507、#509 的时间线是随提交自动关闭（分别为 `fe86147e`、`27bd63cd`），不是手动关闭；§3.3 的结论成立。
3. §3.4 第 3 条：PR #503 正文、Release v2.22.0 的说明与 CHANGELOG 2.22.0 一节的条目逐条一致，日期统一为 2026-12-04。另有两处小出入，2.x 不再发版，只记录不处理：`pyproject.toml` 的 `version` 在 tag 上仍是 `2.20.0`（程序显示的版本号取自 `src/util/common/config.py:326` 的 `app_version = "2.22.0"`）；CHANGELOG 没有写 `51bd0389`（darkdetect 不支持的系统上主题监听崩溃）。
4. §3.4 第 4 条：#486 仍为打开。v2.22.0 是 2.x 的最后一个版本，不在 2.x 修复；3.x 的 CDN 回退见 §2.5 与文末"后续注记"（#569）。
5. §3.4 第 6 条：远端已没有 `ci/mac-sign` 分支；开发分支 `refactor/quality-baseline` 也已在合并后删除。

# 设计草案 01：多解析会话（ParseSession）

| 项 | 内容 |
|---|---|
| 状态 | 草案 v0.3：已按 P2 的实现与 W6、W7 的结论更新（2026-11-30）；v0.2 为 2026-11-28 的评审结论 |
| 日期 | 2026-11-28（v0.3：2026-11-30） |
| 关联 | Plan 7.4-A、6.2（补充 6、#497 前半、#489、#501、TODO.md 筛选）；ADR-004（`bili23-domain` / `bili23-api` / `bili23-app`）、ADR-006（Command / Query / Event）、ADR-008（前端职责） |
| 输入 | 2.x 解析链路调研（tree.py、parser/*、episode/*、parse_list/*、auto_parse、batch_parse），证据以"2.x 文件:行号"标注 |

> 本文档只描述领域模型、接口语义和边界情况，不涉及实现代码。字段名都是示意，最终以 P1/P2 的 DTO 定稿为准。
>
> **2026-12-01 文档核对**：正文中标有【实现差异，见 §13】的段落与实现不一致，以 §13 与源码为准（P3 结束时核对，P4 与 #564 之后更新）；P5 开工前请先读 §13。
>
> **v0.3 的改动**（P2，2026-11-30）：
> - W6、W7 的结论写入 §5、§9、§12（【已定·P2】）；
> - SourceKey 增加 `bili:ugc:bv:{bvid}` 兜底形式，会员购课程不加入 `lesson_id`（§3.3）；
> - 目标的类型定稿为 `TargetKey`（`Cid` / `EpId` / `Bvid` / `SectionId`），状态为 `TargetState`（`None` / `Pending` / `Located{node_ids}` / `Unresolvable`），挂在来源的摘要上（§5）；
> - §10 的 API 标注了 P2 的实现状态与定稿的 DTO 名称；`parse.replace_source`、`parse.explore_interactive` 推迟（`parse.explore_interactive` 已在 P3 实现，PR #542；`parse.replace_source` 随筛选 backlog 推迟到 3.1 及以后）。

---

## 1. 要解决的问题

| # | 2.x 的现状【事实】 | 3.x 的目标 |
|---|---|---|
| 1 | 只有一个解析结果。新解析或翻页时**整棵树被替换**（2.x `gui/interface/parse.py:175,228`） | **多个会话并存**，GUI 用多标签呈现，各会话互不覆盖 |
| 2 | `EpisodeData` 是全局的 uuid → dict 表，要靠 `parsing()` 计数器防止被并发清空；批量解析时曾经串用元数据（#498，`21829991`） | **每个会话、每个来源各自持有不可变的元数据快照**，没有全局表 |
| 3 | 节点的性质靠 19 个属性位组合表达，分组节点和叶子共用一个类型；不同类型中 `ep_id` 的含义不一致（space 中存的是 season_id）（`tree.py:65-92`，`space.py`） | 节点种类、内容类型、来源类型分成**各自独立的显式字段**；ID 带类型，不再一个字段多种含义 |
| 4 | 目标定位与"待定位"状态挂在视图上。自动分页时根节点重建会清掉待定位记录，目标就丢了（推断，`episode/dynamic.py:40` 加 `tree_view.py:415`） | 目标定位是**来源的状态**，不随视图重建而丢失；解决 #497 前半 |
| 5 | 每页序号都从 1 开始，与"1,3-5"这样的选择表达式冲突；页码不编码进链接 | **序号在整个来源内全局连续**；分页状态是来源的一部分 |
| 6 | 解析列表是纯树表，没有封面列，封面只能通过右键查看（`parse_list/model.py:75-96`） | 树视图与封面卡片视图**共用同一份数据**；core 提供封面缩略图 |
| 7 | 付费、会员、预告、失效等状态只是一个 `badge` 字符串；只有 history 会标记失效 | 可用性与标记**结构化** |
| 8 | 需要二次解析的条目（列表项没有 cid）在建任务时才展开，展开后的子项继承原条目的序号和属性位（`reparse_worker.py:49-97`） | 引入显式的"未展开"状态，按需展开，展开后节点 ID 保持稳定 |

---

## 2. 核心概念

```
ParseSession（一个标签页）
 ├─ Source #1（一条输入：链接 + 查询参数）
 │   ├─ 分页游标、加载状态、目标定位
 │   ├─ 元数据快照（按稿件 / 季 / 课程分别存放）
 │   └─ 节点树（分组节点 + 条目节点）
 ├─ Source #2 …（批量解析时一个会话包含多个来源）
 └─ 会话级状态：标题、创建时间、是否休眠
```

| 概念 | 定义 | 生命周期 |
|---|---|---|
| **ParseSession** | 用户的一次解析上下文，对应 GUI 的一个标签页，或 CLI 的一次 `parse` 调用 | 创建 → 活跃 ⇄ 休眠 → 关闭 |
| **Source** | 会话中的一条输入。由**规范化后的链接**和**查询参数**（关键词、筛选、排序）组成 | 添加 → 加载中 → 已加载（可以继续翻页 / 刷新）/ 失败 |
| **Node** | 来源下的树节点，分为**分组节点**和**条目节点**两种 | 随来源加载而追加；刷新时按稳定 ID 合并 |
| **MetadataSnapshot** | 稿件级、季级、课程级的元数据（简介、UP 主、标签、分区、season 信息、海报等），**不可变**，由 Node 引用 | 与 Source 同生共死；刷新时生成新快照，不修改旧快照 |
| **Target** | 从链接中解析出的"用户实际指向的条目"，例如 p=、ep_id、bvid、section_id | 属于 Source 的状态；定位成功、待定位、不可定位三种状态之一 |

**批量解析放进同一个会话**【已定·2026-11-28】：一次批量输入的多条链接，各自是一个 Source，在同一个标签页里按来源分组显示。每个 Source 的数据完全隔离，从结构上杜绝 #498 那种元数据串用。

---

## 3. 节点模型

### 3.1 节点种类（替代 2.x 的 TREE_NODE 位加 `number` 字段承担的类型标签）

| 种类 | 用途 | 2.x 对应 |
|---|---|---|
| `Group::Root` | 来源的根节点：投稿、番剧季、课程、合集列表、个人空间、收藏夹、每周必看、稍后再看、历史记录、歌单 | 各 parser 的顶层节点 |
| `Group::Collection` | UGC 合集（ugc_season） | COLLECTION |
| `Group::Section` | 合集或番剧中的章节（番剧的"正片 / PV / 花絮"、课程章节） | section 节点 |
| `Group::MultiPart` | 多P稿件（包括合集中的多P稿件） | 分P节点 |
| `Group::InteractiveGraph` | 互动视频的剧情图 | 互动视频根节点 |
| `Item` | 条目，即可以下载的最小单元 | 叶子 |

### 3.2 条目节点的字段（示意）

| 字段组 | 内容 | 说明 |
|---|---|---|
| 标识 | `node_id`、`source_key`（见 3.3）、`parent_id`、`order`（来源内的全局序号） | `order` 从 1 开始，在整个来源内连续，跨页也不重置 |
| 内容类型 | `content_kind`：Ugc / Pgc / Cheese / Lesson / Audio | 替代 VIDEO / BANGUMI / CHEESE / LESSON / AUDIO 位 |
| 形态 | `shape`：Single / Part(n) / InteractiveNode | 替代 NORMAL / PART / INTERACTIVE 位 |
| 来源类型 | 记录在 Source 上，不放在节点上：Direct / Space / Favlist / WatchLater / History / Popular / CollectionList / Batch【实现差异，见 §13】 | 替代 SPACE / FAVLIST / WATCH_LATER / HISTORY / WEEKLY / COLLECTION_LIST 位 |
| 展示 | `title`、`cover_url`、`duration_secs`、`times { published, added, watched }`（【R1 修订】三种时间分开存放：收藏夹、稍后再看的条目同时有发布时间和收藏 / 加入时间，命名变量需要同时取到；界面上显示哪一个，由前端按来源类型决定）、`episode_number`（含义按内容类型定义，见草案 02 第 4.2 节）、`part_number`、`uploader?`（条目级 UP 主，可选，会覆盖元数据快照中的值；用于歌单这类每首作者不同的来源，R1） | 来自 2.x 的 `related_titles`，改为结构化，用作命名变量的数据源 |
| 层级标题 | `titles`：collection / section / season / series / parent / source | 与命名变量目录对应（见草案 02） |
| 可用性 | `availability`：Available / Expired / NeedsLogin / PaidOnly / VipOnly / ChargeOnly / RegionLocked / Unknown | 结构化。原始 badge 文本只用于展示 |
| 标记 | `flags`：Preview（预告）、Trial（试看）、Cooperation（合作）等【实现差异，见 §13】 | 预告不参与集号编排（2.x `bangumi.py:103-111`） |
| 展开状态 | `resolution`：Resolved / Unresolved（缺 cid，需要二次解析） | 见 3.4 |
| 元数据引用 | `meta_ref` → MetadataSnapshot | 多个分P共用一份稿件元数据，但该快照**只属于这个 Source** |
| 库内状态 | 【实现差异，见 §13】`library_state`：NotInLibrary / Complete / Partial / Missing / Unreachable，以及变体摘要（例如"1080P"）。这是媒体库 L1 的汇总状态（见草案 03 第 3 节） | 替代 2.x 的 `in_download_history` 与 `downloaded` |
| 任务状态 | 【实现差异，见 §13】`task_state`：None / Queued / Downloading / Failed / Done-this-session（来自任务域的事件） | 【R1】2.x 的 `downloaded` 字段表示"本会话已提交、已在队列中"，这不是媒体库状态，所以单独列出，和 `library_state` 一起显示 |

### 3.3 SourceKey 与 NodeId

- **SourceKey**（条目的业务身份，与媒体库 L1 共用一套定义，见草案 03）：

  | 内容类型 | SourceKey | 说明 |
  |---|---|---|
  | UGC 单P / 分P | `bili:ugc:{aid}:{cid}` | aid 与 bvid 一一对应，以 aid 为主；同时保存 bvid，供展示和链接使用 |
  | UGC 未展开 | `bili:ugc:{aid}` | 稿件级。展开后由分P的键取代，原节点转为 `Group::MultiPart`，或者直接变成单P条目。【R1】收藏夹、历史记录等列表的条目可能只有 bvid 而没有 aid，这时按公开算法把 bvid 在本地换算成 aid，键的形式保持统一。【已定·P2】换算覆盖 aid 的全部取值范围（`< 2^51`，fixtures 中全部 `(aid, bvid)` 对与属性测试验证，`crates/api/src/bvid.rs`）；只有 bvid 本身不合法、换算失败时，才用 `bili:ugc:bv:{bvid}`（domain 的 `SourceKey::UgcBvid`） |
  | 番剧 | `bili:pgc:ep:{ep_id}` | — |
  | 课堂 | `bili:cheese:ep:{ep_id}` | — |
  | 会员购课程 | `bili:lesson:{course_id}:{section_id}` | 【R1 修订】`course_id` 和 `item_id` 都是课程级 ID，无法区分小节，所以必须带上 `section_id`。【已定·P2，W7-5】不加入 `lesson_id`，`lesson_id` 记在元数据快照中；以后的录制如果显示同一课程下 `section_id` 会重复，再改为加入 |
  | 音频 | `bili:audio:{sid}` | — |
  | 互动视频节点 | `bili:ugc:{aid}:{cid}` | 互动视频按 cid 去重（2.x `dynamic.py:138-160`），所以无需另立一种键 |

- **NodeId**：
  - 条目节点：`hash(session_id, source_id, source_key)`；
  - 分组节点：`hash(source_id, 分组种类, 业务 ID 或标题路径)`。
  - 因此**同一条目在刷新后、在"未展开 → 已展开"之后，ID 都保持不变**（展开时原稿件节点转为分组节点，其 ID 不变）。前端保存的选中状态不会丢。
  - 同一会话里，同一个 SourceKey 可以出现在不同的 Source 中（例如批量输入了重复链接）。它们的 NodeId 不同，但 core 会额外发出"会话内重复"标记，建任务时去重。【实现差异，见 §13】

### 3.4 二次解析（Unresolved → Resolved）

列表类来源（空间、收藏夹、合集列表、稍后再看、历史）返回的条目，有的缺少 cid 或分P信息，标为 `Unresolved`。展开有三种触发方式：

1. **用户展开或勾选时**：按需展开，可以合并成批量请求，有速率上限；
2. **建任务时**：`task.create` 会把选中但尚未展开的条目全部展开，2.x 也是这个时机；【实现差异，见 §13】
3. **后台空闲时**：可选，有速率上限，默认关闭，避免触发风控。【实现差异，见 §13】

展开结果：
- 单P稿件就地变成 Resolved 条目；
- 多P稿件变成 `Group::MultiPart` 加若干分P条目；
- 稿件属于合集时，**不自动展开整个合集**。整个合集展开属于 #501 的范围，作为来源上的一个可选项，默认关闭。

---

## 4. 来源、分页与查询

### 4.1 SourceQuery（可序列化，和链接互相转换）

| 字段 | 说明 |
|---|---|
| `url` | 规范化后的链接。b23 短链、festival 活动页等跳转在添加时就解析完毕，结果和原始链接一起记录 |
| `keyword` | 2.x 已经支持（`search_url.py`） |
| `filters` | 分区、排序、类型、时间范围、时长范围、是否已看（TODO.md 中列出的各接口参数），按来源类型给出可用项 |
| `expand_policy` | `TargetOnly`（批量模式默认：只保留目标稿件，分P稿件保留全部分P）/ `Natural`（单链接默认：按接口返回的结构，例如列出整个合集）/ `ExpandToCollection`（#501 预留，默认关闭）【实现差异，见 §13】 |

- 查询**整体作为来源的身份**，翻页状态不包含在内。改变关键词或筛选条件，等于在同一个标签页里"替换来源"。会话历史中保存的是 SourceQuery，而不仅仅是 URL。
- 与链接互相转换的规则沿用 2.x 的思路（`search_url.py`），并扩展到筛选参数，供"复制链接"和 CLI 使用。

### 4.2 分页游标

| 来源类型 | 分页方式（2.x 事实） |
|---|---|
| 个人空间、收藏夹 | 每页 40 条 |
| 合集列表、系列 | 每页 30 条 |
| 稍后再看、历史记录 | 每页 20 条 |
| 番剧、课堂、每周必看 | 不分页 |
| 歌单 | 2.x 只取前 100 首。3.x 改为分页取全 |

游标状态包括 `page_size`、`total_items` / `total_pages`（如果接口提供）、`loaded_pages`（集合）、`exhausted`。对应四个操作：

| 操作 | 语义 | 对应 2.x |
|---|---|---|
| `parse.load_page(source, n)` | 加载指定页，**追加**到树中，不替换已有内容 | 翻页（2.x 是整树替换） |
| `parse.load_more(source)` | 加载下一页（GUI 滚动到底部时触发） | — |
| `parse.load_range(source, a..=b, interval)` | 连续加载一段页码，作为长操作执行，可以取消 | 自动解析分页 |
| `parse.load_all(source, interval, cap)` | 加载全部页，有上限保护 | #489"一键下载全部页"的前置条件 |

- 节点按页码顺序插入，`order` 全局连续，所以"1,3-5"这样的选择表达式在跨页时含义不变。
- 页之间的请求间隔可以配置（沿用 2.x 的 `auto_parse_interval`，默认 2 秒），由 core 统一节流。
- **GUI 可以选择"按页显示"还是"连续滚动"**。这只是视图层面的选择，数据都是同一份。

### 4.3 加载状态与部分失败

- 每个来源和每一页都有独立的状态：Loading / Loaded / Failed{CoreError}。
- 某一页失败不影响已加载的内容，可以单独重试；批量模式下一条链接失败也不影响其他链接。
- 风控错误（`RISK_*`）直接暂停整个会话的后续加载，提示用户稍后再试，**不自动重试**。

---

## 5. 目标定位（解决 #497 前半）

1. 添加来源时，从链接中解析出 Target：

   | 链接类型 | Target |
   |---|---|
   | 视频，带 p= | 对应的 cid |
   | 视频，不带 p= | 稿件本身。分P稿件时，指向**整个稿件**，而不是只指向第一P |
   | 番剧 / 课堂 | ep_id |
   | 会员购课程 | section_id |
   | 列表播放页 | bvid |
   | 网页版稍后再看，带 `bvid=`（v2.22.0 新增，2.x #525；2026-12-04 实现） | bvid |

2. 来源加载完成后，在节点树中查找匹配的条目：
   - **找到**：发出 `TargetLocated{ node_ids }` 事件。分P稿件的情况下，`node_ids` 包含它的全部分P。
   - **还没加载到**（目标在后面的页）：Target 处于 `Pending` 状态，之后每次追加页面时继续查找。这个状态存在 Source 上，**视图重建不会丢**。
   - **确定不存在**（全部页已加载完，或接口返回不在列表中）：发出 `TargetUnresolvable`，前端提示用户。
3. 能推算出目标所在页时（比如列表接口返回了目标的位置），core 可以直接加载那一页，而不必从第一页翻起。【已定·P2，W7-3】逐个接口确认的结论：投稿详情（P01）的 `ugc_season` 一次返回整个合集，目标直接定位，不需要翻页；列表播放页（P18 / P19）、空间、收藏夹没有"按 bvid 查位置"的接口，**顺序加载直到命中**，上限 20 页（配置 `parse.auto_locate_max_pages`），超过则保持 `Pending` 并发出带 `{"pagination_suggested": {"total_pages": …}}` 的 `SourceStateChanged`；番剧、课堂、每周必看不分页。以后发现有定位接口再加。
4. 目标的**勾选**属于"建议选择"（见第 6 节），由前端在定位成功后应用；同时 GUI 把目标条目滚动到可见位置并高亮。【P2 落地】来源摘要（`SourceSummary`）带 `target: TargetState` 与 `suggested: [NodeId]`，前端取快照时直接读取，不依赖是否收到过 `TargetLocated` 事件。

**3.x 验收用例**：
- BV1NhWk6xEgR（属于合集，本身是多P稿件）：定位到该稿件，勾选它的全部分P，并滚动到可见位置。
- BV1XrHy6BERF（属于合集，单P）：定位并勾选这一条。
- 以上两条链接一起批量解析时，`TargetOnly` 生效，只保留这两个稿件，不展开它们所在的合集（2.22 `21829991` 的回归保护）。

【P2 落地】以上用例都已用真实录制回放验证（`crates/app/tests/sessions.rs` 的 `issue_497_with_recordings`；批量部分另与 2.22 的批量解析黄金样例逐条比对）。BV1NhWk6xEgR 恰好在它所属合集的第 2 页，因此"目标在后续页"也用列表播放页 `list/476537935?sid=8537223&bvid=BV1NhWk6xEgR` 覆盖了。

---

## 6. 选择

按 ADR-008，**选中状态由前端持有**。core 负责三件事：

1. **建议选择 `suggested_selection`**：来源加载完成时一并给出，由目标定位结果加上默认勾选策略（沿用 2.x 的 `auto_select_mode` / `auto_select_conditions`）计算得出。【实现差异，见 §13】例如：番剧默认选中"正片"章节；投稿默认全选，或者只选目标。
2. **选择表达式 `selection.resolve(session, expr)`**：CLI 的 `--select` 和 GUI 的"批量选择"共用一套语法，表达式在 core 中展开为 NodeId 列表。语法草案如下：

   | 表达式 | 含义 |
   |---|---|
   | `all` | 来源内全部条目，包括尚未加载的页。【实现差异，见 §13】建任务时 core 会先加载完剩余页，对应 #489"一键下载全部" |
   | `loaded` | 已加载的全部条目 |
   | `target` | 目标条目 |
   | `1,3-5,8-` | 按来源内全局序号选择 |
   | `main` | 番剧正片 |
   | `section:2`、`section:"花絮"` | 按章节选择 |
   | `page:1-3` | 按页码选择 |
   | `!3`、`!section:PV` | 排除 |
   | `available` | 去掉不可用的条目（失效、无权限等） |
   | `not-in-library` | 去掉媒体库中已经"存在"的条目（见草案 03）【实现差异，见 §13】 |

   多个子句用空格分隔，表示取交集，例如 `main available not-in-library`。批量模式下可以用 `source:2` 限定到某一个来源。
3. **三态计算**（全选、部分选中、未选中）由前端根据树结构完成。core 在快照中提供每个分组下的条目数，方便前端计算，但不持有选中状态。

建任务的接口是 `task.create(session, selection, options)`。【实现差异，见 §13】其中 `selection` 可以是 NodeId 列表，也可以是表达式。当表达式中包含 `all` 这种"尚未加载"的部分时，core 会作为一个可取消的长操作，先把剩余页加载完，再展开、创建任务。

---

## 7. 视图数据：树视图与封面卡片视图

两种视图使用同一份会话快照，core 提供两种投影：

| 投影 | 内容 | 用途 |
|---|---|---|
| 树投影 | 节点的父子结构，以及每个分组的条目数 | 经典树状视图（保留 2.x 的使用习惯） |
| 平铺投影 | 按 `order` 排列的条目序列，中间插入**分组标题项**（合集 / 章节 / 分P / 页）【实现差异，见 §13】 | 封面卡片网格。分组标题可以吸顶，对应 #489"合集标题始终可见" |

- **封面**：
  - 条目自带 `cover_url`（会员购课程没有封面，用占位图）。
  - 缩略图由 core 的封面缓存提供：`cover.thumbnail(url, size_class)`，返回本地文件路径，供 Tauri 的 asset 协议加载。
  - 缓存键是 `hash(url) + 尺寸档位`（沿用 2.x 的思路，`cover/manager.py:16-18`），尺寸只分小、中、大几档，避免同一张图存出很多尺寸。
  - 磁盘缓存设上限，按 LRU 回收，存放在 `cache.db` 或缓存目录中（ADR-002、ADR-003）。
  - 收藏夹封面需要先查出真实 URL。2.x 的双键设计（`d98f76a5`）在 3.x 中简化为：先通过接口拿到封面 URL，再统一走 URL 缓存。
- **虚拟列表**：快照支持按区间读取（`parse.session_snapshot(session, range)`），前端只请求可见区域的数据，满足 1000 条以上的流畅度要求。

---

## 8. 特殊内容

| 内容 | 设计 |
|---|---|
| 互动视频 | 由 `Group::InteractiveGraph` 加上平铺的剧情条目组成。剧情图可能有环，按 cid 去重。探查方式是"用户确认后增量探查"，作为长操作执行，可以中途停止，已探查到的节点保留。节点时长为 0，界面显示为"未知" |
| 番剧 | 层级为 季 → 章节（"正片"以及接口返回的其他章节）→ 集。没有 bvid/cid 的章节（例如"UP主陪你看"）过滤掉，并记录原因。集号只给正片中的非预告集。目标 ep 可以位于非正片章节 |
| 合集 | 合集只有一个章节时省去章节层，有多个章节时保留。按目标过滤后，**空章节节点要移除**，不留下空分组（2.x 在这里会残留空分组，推断，`tree.py:141-150`） |
| 会员购课程 | 章节名为空时不建章节层。2.x 直接丢弃未更新的小节，3.x 改为保留，并标记为 `availability = Unknown`、"未更新"，在界面上可见但不可选 |
| 跳转类链接 | b23 短链、festival 活动页在添加来源时就解析成最终链接。会话中保留原始链接，便于溯源 |
| 一条链接同时是列表和视频 | 例如列表播放页 `list/{mid}?sid&bvid`：来源是合集或系列列表，Target 是其中的 bvid |

---

## 9. 会话生命周期与资源

| 状态 | 含义 |
|---|---|
| 活跃 | 数据完整保留在内存中 |
| 休眠 | 长时间没有访问时，释放节点明细，只保留 SourceQuery、游标和摘要；下次访问时重新加载。如果数据还在短期缓存内，则不必重新请求 |
| 关闭 | 释放全部数据；如果该会话有正在进行的长操作，先取消 |

- 不设硬性的标签数量上限。【已定·P2，W6】P2 按空闲时间触发休眠（默认 30 分钟无访问，配置 `parse.dormant_after_minutes`）【实现差异，见 §13】；按**总内存预算**触发留到 P5 实测后确定。
- 重启后恢复会话【已定·P2，W6】：**默认不恢复**，配置 `parse.restore_sessions = true` 时开启。开启后退出时只保存各会话的 SourceQuery、已加载页码和标签顺序（数据目录下的 `state/sessions.json`），不保存节点数据，启动后重新解析。

---

## 10. API 草案（对应 ADR-006 的 `parse.*` 与 `selection.*`）

| 接口 | 类型 | 说明 |
|---|---|---|
| `parse.open_session(title?)` | Command | 返回 `session_id`【实现差异，见 §13】 |
| `parse.add_sources(session, inputs[], policy)` | Command，长操作 | 一次可以添加一个或多个来源（批量）。返回 `source_id` 列表和 `operation_id` |
| `parse.replace_source(session, source, query)` | Command | 修改关键词或筛选条件后替换来源。**P2 未实现**，随列表筛选与排序的 backlog 推迟 |
| `parse.load_page` / `load_more` / `load_range` / `load_all` | Command，长操作 | 见 4.2 |
| `parse.resolve_nodes(session, node_ids)` | Command | 按需二次解析 |
| `parse.explore_interactive(session, node, budget)` | Command，长操作 | 互动视频增量探查。**P3 已实现**（PR #542，至多 500 个节点，见 ADR-006"P3 落地的细节"）；P2 时解析到互动视频只把来源标为"可以探查" |
| `parse.refresh(session, source?)` | Command | 重新拉取数据，按稳定 ID 合并 |
| `parse.close_session(session)` | Command | — |
| `parse.list_sessions()` | Query | 返回各会话的摘要（标题、来源数、条目数、状态） |
| `parse.session_snapshot(session, projection, range?)` | Query | 树投影或平铺投影（`Projection::Tree` / `Items`），支持按区间读取；附带 `seq`（ADR-006"先取快照、再接增量"）。返回 `SessionSnapshot{seq, dormant, sources: [SourceSummary], nodes: [NodeView], total_nodes, range_start}` |
| `parse.node_detail(session, node)` | Query | 节点详情，以及它引用的元数据快照 |
| `selection.resolve(session, expr \| node_ids)` | Query | 【实现差异，见 §13】 返回展开后的 NodeId 列表，以及仍待加载或待展开的部分 |
| `cover.thumbnail(url, size_class)` | Query | 返回本地缓存路径。【P2 落地】尺寸档位用 BFS 图床的服务端缩放后缀，缓存在 `cache/covers/`，总量上限 256 MB，按最近访问回收 |
| `cover.favorite(media_id)` | Query | 【P2 新增】收藏夹封面：先查真实 URL，未设置封面时取第一个视频的封面，空收藏夹也会查询（2.22 `d98f76a5`） |

**事件**（scope 中带 `session_id`；前端按标签页订阅）：

| 事件 | 触发时机 |
|---|---|
| `SourceAdded` / `SourceStateChanged` | 【实现差异，见 §13】来源添加，或来源 / 页面的加载状态变化。【R2】`SourceStateChanged` 的子状态包括：链接发生重定向（附带最终链接）、等待 wbi 密钥、互动视频需要用户确认是否探查、建议自动加载全部分页（附带总页数） |
| `NodesAppended{ source, page?, nodes[] }` | 追加节点（翻页、展开、互动视频探查） |
| `NodesUpdated{ node_ids, fields }` | 节点展开、可用性变化、媒体库状态变化【实现差异，见 §13】 |
| `TargetLocated` / `TargetPending` / `TargetUnresolvable` | 目标定位的结果 |
| `PaginationChanged` | 游标变化 |
| `OperationProgress` / `OperationFinished` | 长操作的进度与结束（ADR-006）。payload 只包含结构化字段 `done` / `total` / `unit` / `current` / `stage`，**不带文案** |
| `SessionDormant` / `SessionClosed` | 会话休眠或关闭 |
| `Resync` | 【P2 新增】订阅的 `from_seq` 已掉出缓冲区（每个会话 1024 条），应重新取快照（ADR-006"P2 落地的细节"） |

---

## 11. 验收要点（P2 / P5）

1. 两个标签页同时解析，各自只收到自己的事件，数据互不影响。关闭其中一个标签页，不影响另一个。
2. 批量解析中，各来源的元数据互相隔离（#498 / `21829991` 的回归保护），批量模式只保留目标稿件（第 5 节的验收用例）。
3. 单链接解析能定位并勾选目标，覆盖多P、合集内多P、目标在后续页、自动连续加载这四种情况（#497 前半）。
4. 跨页加载后序号依然连续，选择表达式结果正确；`all` 能触发加载剩余页后再建任务（#489）。
5. 列表类来源中未展开的条目，在展开前后 NodeId 不变，前端的选中状态不丢。
6. 1000 条以上的来源：按区间读取快照，加载与渲染满足 U2 设定的帧率目标。
7. 风控错误会暂停会话的后续加载，不自动重试；部分页失败时可以单独重试。
8. 番剧、互动视频、会员购课程、跳转类链接、合集列表的结构，与 2.22 的规范化树结构差分一致（ADR-001"必须等价"），或差异已登记（例如空章节被移除）。

---

## 12. 待定事项

| # | 问题 | 建议 |
|---|---|---|
| 1 | ~~批量解析时每条链接单独一个标签，还是合并到一个标签~~ | 【已定】合并到一个标签，按来源分组；提供"拆分到新标签"的操作 |
| 2 | ~~重启后是否恢复会话（P2-12）~~ | 【已定·P2，W6】默认不恢复，可选开启；只恢复查询、已加载页码和标签顺序，不恢复数据；不设标签上限（§9） |
| 3 | ~~能否直接加载目标所在页~~ | 【已定·P2，W7-3】只有投稿详情能直接定位；列表类顺序加载直到命中，上限 20 页（§5 第 3 条） |
| 4 | ~~`order` 在番剧、合集多章节中，是全局连续，还是按章节各自编号~~ | 【已定·P2，W7-4】来源内全局连续，跨页、跨章节都不重置；`section:` 子句提供章节内的作用域，界面可以按章节内编号显示 |
| 5 | ~~会员购课程的 SourceKey 由哪些 ID 组成~~ | 【已定·P2，W7-5】`course_id` + `section_id`，不加入 `lesson_id`（§3.3） |
| 6 | ~~后台空闲时是否默认自动展开未展开的条目~~ | 【已定·P2，W7-6】默认关闭（配置 `parse.background_resolve = false`）；打开后受全局请求节流约束 |

---

## 13. 与实现的差异（2026-12-01 文档核对；P4 之后更新）

> 对照 P3 结束时的源码核对后追加，P4（#562）与 CLI 易用性补丁（#564）之后再核对一次（第 11～13 行为新增，第 1、3、4、9、10 行更正了正文章节号与源码位置）。正文中标有"【实现差异，见 §13】"的地方以本节为准。编号见 [推迟事项总表](../deferred-items.md)。

| # | 正文 | 实现（源码） | 去向 |
|---|---|---|---|
| 1 | §3.4 第 2 条、§6：`task.create` 会展开未展开的条目；`selection` 可以是表达式，含 `all` 时 core 先加载剩余页 | `App::task_create(session, node_ids, opts)` 只接受**已展开**的 NodeId，未展开的报 `ARG_INVALID`（`crates/app/src/pipeline.rs` 的 `App::task_create`）；`resolve_selection` 只返回 `needs_loading` / `unresolved`，不替调用方加载或展开（`crates/app/src/selection.rs`）。目前由调用方编排"表达式 → 加载剩余页 → `resolve_nodes` → 建任务" | P4-10（W21-c）；**P4 已处理**：编排做成用例 `selection.prepare`（求值 → 加载剩余页 → 展开 → 再求值），CLI `download` 与 GUI 共用；`task.create` 仍只接受已展开的节点（ADR-006"P4 落地的细节"） |
| 2 | §3.3：会话内重复的条目建任务时去重 | 节点上有 `duplicate_in_session` 标记，但 `task_create` 按 NodeId 逐个建任务，不去重；第二个任务会被预留为 `(1)` | P4-10（W21-c）；**P4 已处理**：`task.create` 同一批中来源键相同的只建第一个，其余在 `CreateReport.duplicates` 中 |
| 3 | §3.2 节点字段 `library_state`、`task_state`；§10 `NodesUpdated` 带媒体库状态变化 | **P5 已实现**（`crates/app/src/item_states.rs`）：由宿主用 `App::track_item_states` 启用，CLI 不启用。两个字段没有值时省略，不设 NotInLibrary / None 取值；任务状态直接用 `TaskState`，只含没有结束的任务，没有 Done-this-session；还没有展开的稿件按分P汇总 | P5-18（已完成） |
| 4 | §3.4 第 3 条：后台空闲时可选自动展开（`parse.background_resolve`） | 已实现（2026-12-23，`crates/app/src/background.rs`）：由 GUI 宿主定时调用，每 3 秒最多展开一个；只处理 10 分钟内用过、没有其他操作的会话，有风控提示时不做，失败的条目不再自动重试。CLI 不做 | — |
| 5 | §6 第 1 条：建议选择沿用 2.x 的 `auto_select_mode` / `auto_select_conditions` | 已实现（2026-12-23），但只有一个设置 `parse.default_selection`：`target`（默认；没有目标时全选，目标待定或不可定位时为空）、`main`（全部，番剧只选正片）、`all`、`none`，不按内容类型分别设置 | P5-20 |
| 6 | §6 选择表达式的语义 | 以 `crates/app/src/selection.rs` 文件头的表为准：非番剧条目一律算作 `main`；`not-in-library` 只排除 Complete（还没有展开的稿件按分P汇总判断，2026-12-23），查不了库时不过滤并在结果中标记 `library_unavailable`；只有排除子句时从 `loaded` 开始排除；`!not-in-library` 表示只保留已入库的 | P4 的 `--select` 帮助文本照此写；**P4 已处理**：`bili23 parse --select` / `download --select` 的帮助照此写 |
| 7 | §7 平铺投影中插入分组标题项 | `Projection::Items` 只有条目（`crates/domain/src/session.rs:43-48`），前端要按 `parent_id` 自行插入标题 | P5-20 |
| 8 | §9 按空闲时间休眠、重启后恢复 | `App::sweep_dormant()` 与 `App::restore_sessions()` 要由宿主主动调用（定时清扫、启动时恢复），core 内部没有定时器；只有保存会在 `shutdown` 时自动进行 | P5-20；P4 的 CLI 是短进程，不需要 |
| 9 | §10 API 签名 | 以代码为准（`SessionSnapshot` 另有 `session_id`、`title`，字段见 `bili23_domain::SessionSnapshot`）：`open_session(title, policy)`；`add_sources(session, inputs)`；`load_range(session, source, from, to)`、`load_all(session, source, cap)`，请求间隔取自配置；`resolve_selection(session, expr)` 只收表达式 | P4 的 JSON 契约以代码为准；**P4 已处理**：CLI 按代码的签名调用 |
| 10 | §10 `SourceStateChanged` 的子状态（重定向、等待 wbi 密钥）；§4.3 风控"暂停整个会话的后续加载" | 实际只发 `interactive_explorable` 与 `pagination_suggested`，重定向只放在 `SourceSummary.redirects`；风控暂停是全局的 `risk_paused`，只拦自动加载，手动加载照常（ADR-006"P2 落地的细节"） | P5-20 |
| 11 | §3.3：会话内重复按 SourceKey 去重；再次对同一节点 `task.create` 由查重决定 | #564 起，同一来源键已有没结束的任务（排队、运行、暂停、失败、等待决定）时，`task.create` 不新建，直接复用它（暂停的继续、失败的重试），列在 `CreateReport.reused`；复用的任务沿用当时的选项与断点，本次给的偏好、`extras`、`dedup` 不生效，也不经过查重（ADR-006 文末"文档核对注记（P4 之后）"第 3 条） | 已实现（#564） |
| 12 | §3.2 来源类型"记录在 Source 上，不放在节点上"，取值含 `Batch`；`flags` | 取值以 `SourceKind` 为准：Direct / Space / Favlist / WatchLater / History / Popular / CollectionList / AudioMenu，没有 `Batch`；条目自带 `source` 字段（`ParsedItem.source`，经 `ItemView` 展开），节点上也有。`ItemFlags`（预告、试看、合作、充电、联合投稿）只定义了类型，没有挂到任何节点或条目 DTO 上（`crates/domain/src/content.rs`） | `flags` 归入 P5-20 |
| 13 | §4.1 `expand_policy` 的 `ExpandToCollection` | `ExpandPolicy` 只有 `Natural` 与 `TargetOnly`（`crates/domain/src/session.rs`） | 收藏夹展开合集（#501）见 L31-02 |

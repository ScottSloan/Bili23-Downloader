# 调研 R2：2.x signal_bus 信号 → 3.x Event / Command 映射

| 项 | 内容 |
|---|---|
| 状态 | 调研稿 v0.1 |
| 日期 | 2026-11-28 |
| 关联 | Plan 第 4 节"线程、异步、信号槽、事件循环"产出物；ADR-006（Command / Query / Event、事件封套、节流、错误码）、ADR-008（前端职责边界）；草案 01（`parse.*`）、草案 03（`library.*`） |
| 输入 | 2.x 仓库 `Bili23_Downloader_V2.2`，分支 `refactor/quality-baseline`（只读）。文中"文件:行号"均相对 `src/`，以该分支当时的检出（冻结点 `492b87eb`）为准。2026-12-04 起 3.x 的对照基准是 v2.22.0（`bef5a5ec`，2.x 的最后一个版本），`492b87eb..v2.22.0` 的改动见 porting-ledger 第 22～29 行；该分支已于 v2.22.0 发布后删除 |

> 本文只给映射结论与接口语义，不涉及实现代码。事件名、字段名都是示意，最终以 P1/P2 的 DTO 定稿为准。

---

## 0. 说明与图例

### 0.1 范围

1. `util/common/signal_bus.py` 中的**全部 35 个信号**：ToastNotification 3、Parse 12、Download 13、Login 4、Update 2、Interface 1；外加总线自身的"主窗口就绪前缓存"机制。
2. signal_bus 之外的主要跨层通信：各 worker 自带的信号、QRunnable 经 `QMetaObject.invokeMethod` 的回调、`util/thread/dispatcher.py` 主线程派发、少量组件内的"后台线程 → GUI"信号。
3. 每一项给出 3.x 处置；toast、登录、下载进度三个专题另设第 2 节。

### 0.2 处置图例

| 代号 | 含义 | 送达语义 |
|---|---|---|
| **E-S** | Event，**状态迁移类** | 不丢、不合并；允许**批量**（一条事件携带多项变化），但批内顺序与 seq 顺序一致 |
| **E-P** | Event，**进度类** | core 内按 key（任务 / 操作）合并为最新值，限频；订阅方慢时可丢中间值，**末值必达** |
| **E-A** | Event，**聚合值类**（本文提议新增的第三类，见第 5 节） | 语义是"某个汇总量的最新值"（计数、配置版本），可合并，末值必达；与快照中的同名字段一致 |
| **N** | `Notice` 事件（本文提议新增，见 2.1） | 不合并；core 可在时间窗内按 `group_key` 聚合计数；`sticky` 的通知保留到被前端确认 |
| **C** | 映射为 Command 的返回值（结果 DTO 或 `CoreError`） | 请求 / 响应，天然有关联 |
| **Q** | 映射为 Query 的返回值 | 同上 |
| **F** | 变为前端内部状态（纯 UI，不进 core） | — |
| **I** | core 内部机制，不对外暴露 | — |
| **X** | 废弃 | 附理由 |

### 0.3 命名约定

- 事件名沿用草案 01 / 03 的 PascalCase 写法（`SourceAdded`、`OperationProgress`）。命令与查询沿用 ADR-006 的点分小写写法（`task.create`）。二者在封套 `kind` 中的规范字符串形式尚未定，见第 5 节第 8 条。
- 标【既有】的名字已在 ADR-006 / 草案 01 / 草案 03 中出现；标【新增】的名字汇总在第 3 节。
- 证据标注：【事实】指直接读代码得出；【推断】指据代码推理、未经运行验证。

### 0.4 计数口径

`signal_bus.py:9-80` 声明的 Signal 共 35 个，与 ADR-006"35 个 Qt Signal"一致。其中 `download.start_next_task` 在全仓库**没有任何发射点和连接点**（死信号）。其余 34 个都有发射点和连接点。

---

## 1. 映射总表

### 1.1 ToastNotification（3 个）

| # | 信号 | 签名 | 发射点 | 连接点 / 消费者 | 2.x 语义 | 3.x 处置 |
|---|---|---|---|---|---|---|
| T1 | `toast.show` | `(ToastNotificationCategory, title: str, content: str)` | 共 21 处，util 层 7 处、GUI 层 14 处，逐条清单见 2.1.2 | `gui/interface/main_window.py:176` → `show_toast_notification`（:453，顶部、3 秒、不可关闭） | 短提示 | **N / 拆分**：按 2.1.2 的分类，分别转为状态事件里的 `error`、Command 返回的 `CoreError`、`Notice`【新增】，或前端内部提示 |
| T2 | `toast.show_long_message` | 同上 | 共 16 处，util 层 11 处（含 `util/auth/base.py:56` 经 `emit_signal` 发出的 1 处）、GUI 层 5 处 | `main_window.py:177` → `show_toast_notification_long_message`（:468，右下、5 秒、可关闭） | 长文本（常附异常或 stderr） | 同 T1。2.x 的"长 / 短"只是展示形态，3.x 由前端按 `code` 决定，core 不区分 |
| T3 | `toast.sys_show` | 同上 | `util/download/downloader/manager.py:73`（唯一一处） | `main_window.py:138` → `gui/component/sys_tray.py:42` `show_message` | 全部下载结束后的系统托盘通知；触发链在 GUI：`list_view.py:170-172` 判断"下载中计数归零且 `config.show_notification` 开启" | **E-S**：`TaskQueueDrained`【新增】。是否弹系统通知、用什么文案，由前端根据配置决定（ADR-008：托盘、通知属于前端） |

### 1.2 Parse（12 个）

| # | 信号 | 签名 | 发射点 | 连接点 / 消费者 | 2.x 语义 | 3.x 处置 |
|---|---|---|---|---|---|---|
| P1 | `parse.update_parse_list` | `(title: str, category_name: str, root_node: TreeItem, current_episode_data: dict)` | `util/parse/episode/base.py:67`（各 episode parser 解析完成时，整树一次性交出） | `gui/interface/parse.py:186` → `on_update_parse_list`（:381）：整树替换解析列表，并异步写解析历史 | 整树替换；`root_node` 是**可变对象**，发出后归 GUI 线程所有（`base.py:62-64` 注释）；`current_episode_data` 用于目标定位 | **E-S**：拆成 `SourceStateChanged{state: Loaded, summary}`【既有，payload 扩展】+ `NodesAppended{source, page?, nodes[]}`【既有】+ `TargetLocated / TargetPending / TargetUnresolvable`【既有】。整树改为"快照 + 增量"。解析历史写入下沉到 core（`parse.add_sources` 的副作用），不再由 GUI 触发 |
| P2 | `parse.update_parse_list_count` | `(category_name: str, count: int)` | `parser/dynamic.py:104, 115`（自动分页、批量链接）；`parser/video.py:198`（互动视频逐节点） | `parse.py:188` → `on_update_parse_list_count`：刷新"××（共 N 个）"标签 | 已加载条目数 | **E-S**：并入 `PaginationChanged{loaded_items, total_items?, loaded_pages, total_pages?}`【既有，payload 扩展】。逐条推送的计数就是快照里的字段，前端不必自己累计 |
| P3 | `parse.append_parse_list_nodes` | `(nodes: list[TreeItem])` | `episode/dynamic.py:58`（自动分页、批量解析、互动视频探查时追加） | `parse.py:187` → `on_append_parse_list_nodes`：挂到现有树上 | 增量追加；解析线程不得直接改树（`dynamic.py:47-52` 注释，原因是会访问违例） | **E-S**：`NodesAppended`【既有】。节点以 DTO 形式送出，不再转移对象所有权 |
| P4 | `parse.preview_init` | `(candidates: list[dict], show_toast: bool)` | `parse.py:683`（解析成功、登录态变化后自动取，候选列表按顺序回退）；`parse_list/tree_view.py:781`（右键"更新媒体信息"，只传一项，`show_toast = True`） | `util/parse/preview/previewer.py:46` → `on_init`：依次请求 playurl，失败自动换下一个候选 | 取"代表条目"的可用画质 / 编码 / 音质，写入全局 `PreviewerInfo`；下载按钮以它的成功为前提（`parse.py:684-693` `check_preview_info`） | **Q**：`media.stream_options(session, node_id? \| policy: Representative)`【新增】，返回可选流的 DTO（含 `from_fallback`、`source_node`）。候选与回退的逻辑放在 core（ADR-008：业务判断不放前端）。`show_toast` 废弃，由前端在用户主动触发时自行提示 |
| P5 | `parse.preview_finish` | `()` | `previewer.py:156` | `parse.py:192` → `on_preview_info_finished`（:806，剪贴板触发时自动弹出下载确认）；`util/mcp/tools/parse.py:290`（MCP 等待预览完成） | 媒体信息就绪 | **Q**：即 P4 那次 Query 的返回。MCP 靠广播信号等待"本次"结果的做法废弃（见发现 9） |
| P6 | `parse.query_video_info` | `(quality_id: int, codec_id: int, callback: Callable)` | `gui/dialog/download_options/media.py:68` | `util/parse/preview/video_info.py:30` → `query_info`：按需补取缺失档位，并用 HEAD 请求取文件大小，结果回调给对话框 | 下载选项对话框里切换画质 / 编码时，查询对应流的大小 | **Q**：`media.stream_size(session, node_id, {video_quality, video_codec})`【新增】。信号里携带回调函数的做法废弃 |
| P7 | `parse.query_audio_info` | `(quality_id: int, callback: Callable)` | `download_options/media.py:77` | `util/parse/preview/audio_info.py:27` → `query_info` | 同上（音频） | **Q**：同 P6，参数为 `{audio_quality}` |
| P8 | `parse.update_column_settings` | `()` | `gui/dialog/setting/parse_list.py:88` | `parse_list/model.py:48`、`parse_list/tree_view.py:68` | 解析列表的列设置变了，重建表头 | **F**：列布局属于视图状态。如果设置要持久化，就走 `config.set`，前端在本地更新视图（可选订阅 `ConfigChanged`【新增】） |
| P9 | `parse.update_preview_info` | `()` | `util/auth/user.py:107`（用户信息获取成功、已登录，经 `emit_signal` 发出） | `parse.py:189` → `update_previewer_info`：重新取媒体信息 | 登录态变化后，可用画质会变，需要重取 | **E-S**：由 `AuthStateChanged`【新增】触发。前端收到后对可见会话重新调用 P4 的 Query。core 也可以把"该会话的流选项已失效"标在会话快照上 |
| P10 | `parse.parse_url` | `(url: str)` | GUI 侧 7 处："重新解析"（`download_list/list_view.py:226`）、条目右键（`tree_view.py:663`）、收藏夹 / 订阅浮窗（`widget/flyout.py:46, 139, 288`）、解析历史（`dialog/misc/parse_history.py:167`）。**util 侧 1 处**：`parser/video.py:263`（稿件带 `redirect_url`，例如跳转到番剧） | `main_window.py:184` → `on_reparse_task`（:405）：切到解析页，把 URL 填进地址栏并发起解析 | 任意位置"用这个链接重新解析一次" | GUI 侧发起 → **F + C**：前端导航到某个标签页，再调用 `parse.open_session` / `parse.add_sources`。util 侧的重定向 → **I**：在添加来源时随规范化一并解析（同草案 01 对 b23 / festival 的处理），`SourceStateChanged` 带上 `redirected_from` |
| P11 | `parse.search_keyword` | `(keyword: str)` | `gui/component/widget/search.py:88`（清除搜索时发空串） | `parse.py:190` → `parse_list.search_keywords` | 在解析列表中本地筛选并高亮 | **F**：本地筛选属于视图状态。服务端搜索（关键词作为来源查询的一部分）走 `parse.replace_source`【既有】 |
| P12 | `parse.show_interactive_video_dialog` | `(info_data: dict)` | `parser/video.py:268` | `parse.py:191` → `on_show_interactive_video_dialog`：确认后启动 `ProgressParseWorker` 探查 | 检测到互动视频，询问用户是否探查全部节点 | **E-S**：`SourceStateChanged{hints: [InteractiveExplorable{node_id}]}`【既有，payload 扩展】，前端据此显示确认 UI，确认后调用 `parse.explore_interactive`【既有】。解析线程不再"请求 GUI 弹窗" |

### 1.3 Download（13 个）

| # | 信号 | 签名 | 发射点 | 连接点 / 消费者 | 2.x 语义 | 3.x 处置 |
|---|---|---|---|---|---|---|
| D1 | `download.create_task` | `(episode_info_list: list[dict], show_toast: bool, options: dict \| None)` | `parse.py:415`（下载按钮）；`tree_view.py:698`（作为单个视频下载）；`dialog/misc/multi_part_lists.py:144`；`download/task/reparse_worker.py:38`（二次解析后**重新发射**）；`mcp/tools/download.py:412` | `download/task/manager.py:56` → `_create_async` → 线程池 `create` | 建任务的唯一入口。但有旁路：`episode/dynamic.py:113` 直接调用 `task_manager.create`（自动添加到下载列表） | **C**：`task.create(session, selection, options)`【既有】，作为长操作返回 `operation_id`，结果 DTO 为 `{created[], skipped[], conflicts[]}`【扩展】。二次解析在 core 内部完成（草案 01 3.4），不再经广播信号递归。旁路并入同一入口 |
| D2 | `download.show_duplicate_download_dialog` | `(episode_info: dict, result_info: dict, done_event: threading.Event)` | `task/manager.py:707`（随后 `:708` 执行 `done_event.wait()`，**没有超时**） | `parse.py:194` → `on_show_duplicate_download_dialog`（:815）：排队，**逐条**弹窗，写回 `result_info` 后 `set()` | 建任务线程阻塞等待 GUI 的回答 | **C**：`task.create` 返回 `conflicts[]`（按草案 03 6.2 的情形分组），前端汇总成一个对话框，用户作答后调用 `task.resolve_conflicts(operation_id, decisions[], remember?)`【新增】。core 不阻塞线程，只让该操作停在"等待决策"状态 |
| D3 | `download.show_skip_duplicate_download_toast` | `(title: str)` | `task/manager.py:698`（策略为"跳过"） | `parse.py:195` → `show_skip_duplicate_download_toast`（GUI 内另有 :837 直接调用；3 秒内只提示一次） | 提示"已跳过重复下载" | **C + N**：`task.create` 结果中的 `skipped[]`；需要提示时，发一条 `Notice{code: N_DUPLICATE_SKIPPED, context: {count, sample_titles}}`，同一操作内只聚合成一条 |
| D4 | `download.add_to_downloading_list` | `(task_info_list: list[TaskInfo])` | `task/manager.py:356`（新建）、`:636`（`recreate`，重新下载已完成任务） | `gui/interface/download.py:72` → `downloading_list_view.addTask`；`mcp/tools/download.py:419`（MCP 临时连接，用来等结果） | 任务进入下载队列，附带完整的 `TaskInfo` 对象 | **E-S**：`TasksCreated{operation_id?, tasks: TaskSummary[]}`【新增】（批量）。recreate 场景改发 `TaskStateChanged{to: Queued}` |
| D5 | `download.auto_manage_concurrent_downloads` | `()` | 共 9 处：`downloader.py:735, 765, 865, 1077, 1573`；`merger.py:375, 468`；`task/manager.py:357, 637` | `download.py:74` → `list_view._schedule_auto_manage_concurrent_downloads` → `model.manageConcurrentDownloads`（`download_list/model.py:333-415`，扫描 **GUI 模型里的任务列表**来调度） | 唤醒调度器，按 `download_parallel` / `merge_parallel` 启动排队中的任务 | **I / X**：调度器属于 core 的任务域（ADR-008："任务状态推导"不得放在前端）。这个信号废弃，调度结果体现为 `TaskStateChanged` |
| D6 | `download.add_to_completed_list` | `(task_info_list: list[TaskInfo])` | `merger.py:376` | `download.py:73` → `completed_list_view.addTask` | 任务完成，移入"已完成"列表 | **E-S**：`TaskStateChanged{to: Completed, library: {variant_id}}`【新增】。D6 和 D7 是同一次状态迁移，3.x 只发一条事件 |
| D7 | `download.remove_from_downloading_list` | `(task_info: TaskInfo)` | `merger.py:377`（完成）；`task/manager.py:542`（`cancel_many_async`，批量取消时**逐个**发射） | `download.py:76` → `downloading_list_view.removeTask`：移除行、释放 downloader、重新调度、更新徽章，计数归零时发系统通知 | 离开下载列表（完成或取消） | 完成 → 并入 D6。取消 / 删除 → **E-S**：`TasksRemoved{task_ids[], reason}`【新增】（批量）。移除后的调度和通知由 core 负责（`TaskQueueDrained`） |
| D8 | `download.remove_from_completed_list` | `(task_info: TaskInfo)` | `download_list/model.py:454`（对已完成任务点"重新下载"） | `download.py:77` → `completed_list_view.removeTask` | 已完成任务回到下载队列 | **C + E-S**：`task.redownload(task_ids)`【新增】→ `TaskStateChanged{from: Completed, to: Queued}`。按草案 03 第 8 节，重新下载**不删除**成品 |
| D9 | `download.sort_downloading_list` | `(key: str, ascending: bool)` | `download_list/top_widget.py:463`（作为回调传入） | `download.py:81` → `on_sort_downloading_list` | 排序方式变化 | **F + Q**：排序方式是视图状态。需要服务端排序时，作为 `task.list(filter, sort, page)` 的参数【扩展：增加 sort】 |
| D10 | `download.sort_completed_list` | 同上 | `top_widget.py:478` | `download.py:82` | 同上（已完成列表按需分批读取，必须由服务端排序） | 同 D9 |
| D11 | `download.update_downloading_count` | `(count: int)` | `download_list/list_view.py:154, 168`（GUI 内部，添加或移除行之后） | `main_window.py:180` → `update_download_btn_badge_info`（:690） | 导航栏"下载中"徽章 | **E-A**：`TaskCountsChanged{queued, active, merging, failed, completed}`【新增】；快照对应 `task.counts()`【新增】。理由：3.x 的任务列表是分页的，前端看不到全集，无法自己计数 |
| D12 | `download.update_downloading_item` | `(task_info: TaskInfo)` | `downloader.py:853`（重试倒计时，每秒一次）、`:1076`（FFmpeg 仍在运行，转为失败）、`:1864`（`update_item`，由 `:674, 733, 763, 863, 1654` 调用，其中 `:1654` 是 1 秒一次的测速定时器）；`merger.py:278`（FFmpeg 进度）、`:464`（合并失败）、`:496, 539, 559`（转换中 / 合并中）；`parse/additional/worker.py:154`（附加内容的步骤文案） | `download_list/model.py:418`、`proxy_model.py:275` → `onUpdateData`：只重绘**可见行**；按进度或大小排序、按状态筛选时还会触发重排 / 重筛 | 一个信号同时承载"进度刷新"和"状态变化"，携带整个**可变**的 `TaskInfo` | **拆为两类**：进度 → **E-P** `TaskProgress`【新增】；状态（Failed / Merging / Converting / FfmpegFailed / Queued）→ **E-S** `TaskStateChanged`。步骤文案和重试倒计时文案改成结构化字段（`step`、`retry.at`），见 2.3 |
| D13 | `download.start_next_task` | `()` | **无** | **无** | 死信号 | **X**：没有任何使用点 |

### 1.4 Login（4 个）

| # | 信号 | 签名 | 发射点 | 连接点 / 消费者 | 2.x 语义 | 3.x 处置 |
|---|---|---|---|---|---|---|
| L1 | `login.start_server` | `()` | `util/auth/captcha.py:52`（拿到 geetest 参数后；在函数内导入 `server` 模块，靠导入的副作用完成连接） | `util/auth/server.py:138` → `ServerManager.start`：在 `127.0.0.1:2333` 起本地 HTTP 服务，并用系统浏览器打开 `captcha.html` | 为 geetest 页面提供 challenge，并接收回调 | **X**：3.x 的 geetest 直接在 Tauri WebView 中渲染（ADR-006："geetest 的 challenge 与结果由前端完成"），不再需要本地端口、浏览器跳转和这条信号 |
| L2 | `login.stop_server` | `()` | `captcha.py:30`（cleanup）；`gui/dialog/login.py:147`（对话框关闭） | `server.py:139` → `ServerManager.stop` | 关闭本地服务 | **X**：同 L1 |
| L3 | `login.send_sms` | `()` | `server.py:106`（`QueueListenerThread` 收到 geetest 的 `captcha_success` 回调，从非 Qt 线程发射） | `util/auth/sms.py:30` → `SMS.send`（`:38` 断开） | geetest 通过后自动发送短信验证码；参数全部从全局类 `CaptchaInfo` / `SMSInfo` 读取 | **C**：`login.sms.send(captcha_id, cid, tel, geetest: {validate, seccode})`【扩展签名】，由前端在 geetest 完成后显式调用。全局可变的 `CaptchaInfo` / `SMSInfo` 废弃，改为 core 内部的登录会话状态 |
| L4 | `login.update_avatar` | `(avatar: bytes \| QPixmap)` | `util/auth/user.py:145`（bytes，经 `emit_signal`）；`gui/component/profile.py:73`（注销后传占位图，类型是 `QPixmap`） | `main_window.py:179` → `on_update_avatar`（:395，两种类型分别处理） | 更新头像；两个发射点的参数类型不一致 | **E-S**：`AuthStateChanged{state, profile: {uid, uname, avatar_url}}`【新增】。头像图片经 core 的图片缓存（复用草案 01 的 `cover.thumbnail`）取本地路径。注销后的占位图由前端自己决定 |

### 1.5 Update（2 个）

| # | 信号 | 签名 | 发射点 | 连接点 / 消费者 | 2.x 语义 | 3.x 处置 |
|---|---|---|---|---|---|---|
| U1 | `update.check` | `(manual: bool)` | `main_window.py:412`（启动后自动检查，`False`）；`gui/interface/setting.py:381`（手动，`True`） | `main_window.py:208` → `Updater.request_update`（`util/misc/update.py:195`） | 发起检查更新（verhub） | **Q**：`system.check_update(manual)`【新增】，返回 `UpdateInfo{should_update, version, notes, url, prerelease}`。"跳过此版本"的判断留在 core（自动检查时应用 `skip_version`，手动检查时忽略），与 2.x `update.py:170-185` 一致。启动时的自动检查由 core 发起（可在设置中关闭，ADR-005） |
| U2 | `update.show_dialog` | `(info: dict)` | `update.py:178` | `main_window.py:181` → `show_update_dialog`（:532） | 有新版本，弹窗 | 手动检查 → U1 的返回值。自动检查 → **E-S** `UpdateAvailable{version, current, notes, url, published_at, prerelease}`【新增】。这类事件不在任何快照里，需要按"sticky Notice"的方式保留（见第 5 节第 7 条） |

### 1.6 Interface（1 个）

| # | 信号 | 签名 | 发射点 | 连接点 / 消费者 | 2.x 语义 | 3.x 处置 |
|---|---|---|---|---|---|---|
| I1 | `interface.mica_effect_changed` | `(enabled: bool)` | `gui/interface/setting.py:163`（开关的 `checkedChanged` 直接连到这个信号） | `main_window.py:182` → `setMicaEffectEnabled` | 切换窗口的 Mica 效果 | **F**：窗口材质由前端经 Tauri 窗口效果 API 控制（ADR-008）；持久化走 `config.set` |

### 1.7 总线自身机制

| 机制 | 位置 | 2.x 语义 | 3.x 处置 |
|---|---|---|---|
| `emit_signal` + `pending_signals` | `signal_bus.py:94-115`；`main_window.py:429` 调用 `emit_pending_signals()` | 主窗口就绪前发出的信号先缓存，就绪后补发。【事实】**只有 5 处**经由它发射（`auth/base.py:51, 56, 64`、`auth/user.py:107, 145`）；其余信号都是直接 `.emit()`，GUI 尚未连接时就会丢失 | **X → 由 ADR-006"先取快照、再接增量"取代**。状态类信息靠快照兜底。没有快照的 `Notice` / `UpdateAvailable` 需要一个待处理收件箱（`notice.pending()`【新增】），见第 5 节第 7 条 |

### 1.8 signal_bus 之外的跨层通信

#### 1.8.1 worker 自带的信号（`AsyncTask.run` 跑在独立 QThread 上）

| worker | 位置 | 信号 | 用途 / 消费者 | 3.x 处置 |
|---|---|---|---|---|
| `ParseWorker`（`WorkerBase`） | `util/parse/worker.py:104` | `success(category: str, extra_data: dict)`、`error(msg: str, NetworkErrorInfo \| None)`、`finished()` | 主解析。`parse.py:251-259`（`start_parse`）连到 `on_parse_success` / `on_parse_error`（:337 / :352）；网络类错误弹 `NetworkErrorDialog`，引导用户去代理设置。`extra_data` 中含分页、季列表、能否服务端搜索 | **C + E-S**：`parse.add_sources` 返回 `operation_id`；成功或失败体现为 `SourceStateChanged{state: Loaded \| Failed{CoreError}}` + `OperationFinished`【既有】。`NetworkErrorInfo` 改为 `NET_*` 错误码加 `context`，前端按错误码决定是否给出"打开代理设置" |
| `ProgressParseWorker`（`WorkerBase`） | `util/parse/worker.py:159` | 上述三个 + `update_progress(text: str)` | 自动分页、批量链接、互动视频探查。`parse.py:715-726`；进度是**已经翻译好的整句文案**（`parser/dynamic.py:100-111`、`parser/video.py:194`） | **C + E-P**：`parse.load_range` / `parse.explore_interactive`【既有】；进度用 `OperationProgress{done, total?, unit: Page \| Link \| Node, current?}`【既有，payload 规范】，不带文案；停止用 `operation.cancel`【既有】 |
| `ParseWorker`（对话框私有类） | `gui/dialog/misc/multi_part_lists.py:18` | `success(TreeItem)`、`error(str)`、`finished()` | 分P选择对话框单独解析一次稿件 | **C / Q**：对未展开节点调用 `parse.resolve_nodes`，或者直接 `parse.node_detail`【既有】；不再另起一套解析 |
| `QueryWorker` | `util/download/task/query_worker.py:13` | `success(list[TaskInfo])`、`error(str)`、`finished()` | 启动时读出下载中的任务（`gui/interface/download.py:131-150`） | **Q**：`task.list(filter: Active, sort, page)`【既有，扩展】 |
| `UpdateCheckWorker` | `util/misc/update.py:138` | `success(info: dict, manual: bool)`、`error(str)`、`finished()` | 检查更新 | **Q**：`system.check_update`（见 U1） |
| `QueryInfoWorker` | `util/parse/preview/worker.py:13` | `success(dict, size)`、`supplement_ready(list)`、`error(str)`、`finished()` | 补取缺失档位、查询文件大小 | **Q**：`media.stream_size`（见 P6） |
| `AdditionalParseWorker` | `util/parse/additional/worker.py:47` | `success()`、`error(str)`、`finished()` | 下载完成后获取弹幕、字幕、封面、NFO、章节 | **I**：作为任务内部的一个阶段；对外只体现为 `TaskProgress{phase: Additional, step}` 与 `TaskStateChanged` |
| `NetworkRequestWorker` | `util/network/request.py:468` | `success(object)`、`error(str)`、`finished()` | 通用的单次请求，被 auth、preview、cover 等广泛使用 | **I**：由 tokio 的异步调用取代，不对外暴露 |
| `QRCode` | `util/auth/qrcode.py:12` | `qrcode_generated(QPixmap)`、`update_scan_status(int)`、`error(str)` | 登录对话框（`gui/dialog/login.py:132-134`）。轮询间隔 1 秒（`qrcode.py:145`），**每次轮询都发射**状态，不论有没有变化（`:141-142`） | **C + E-S**：`login.qr.start` 返回 `{login_id, qr_url, expires_at}`，二维码图片由前端渲染；状态用 `LoginQrStateChanged`【新增】，**只在变化时**发。见 2.2 |
| `SMS` | `util/auth/sms.py:18` | `sms_sent()`、`sms_login_success()`、`error(str)` | 短信登录 | **C**：`login.sms.send` / `login.sms.verify` 的返回值，见 2.2 |
| `CookieLogin` | `util/auth/cookie_login.py:12` | `login_success()`、`error(str)` | Cookie 导入登录 | **C**：`login.cookie.import`【既有】的返回值 |
| `FFmpegRunner`（QThread） | `util/ffmpeg/runner.py:38` | `finished_signal(int, str, str)`、`error_signal(Exception, str, str)`、`progress_signal(int)` | 合并 / 转换；进度在 `merger.py:229` 转给 `update_downloading_item` | **I**：内部实现；进度体现为 `TaskProgress{phase: Merge \| Convert}`，失败体现为 `TaskStateChanged{to: Failed, error: MEDIA_FFMPEG_FAILED}` |
| `Previewer` 内部信号 | `util/parse/preview/previewer.py:30-31` | `_media_info_ready(...)`、`_media_info_failed(str, int)` | 把子线程结果带回 GUI 线程，用 generation 令牌丢弃过期结果 | **I**：由 Query 的 async 返回值和取消机制取代 |

#### 1.8.2 QRunnable + `QMetaObject.invokeMethod`（排队回到 GUI 线程的 QObject）

| 发起方 | 位置 | 回调目标 | 用途 | 3.x 处置 |
|---|---|---|---|---|
| `ChunkWorker` | `downloader/downloader.py:81`（回调 `:135`、`:194`） | `Downloader.on_download_error`、`on_chunk_finished` | 分片下载出错或完成 | **I**：任务内部的 tokio 任务；对外只有 `TaskProgress` 和 `TaskStateChanged` |
| `Downloader` 自身的后台线程 | `downloader.py:941, 954, 1008, 1363, 1603, 1767` | `on_download_error`、`_dispatch_start_worker`、`on_file_completed`、`on_md5_checked`、`_finish_wait_if_idle`、`_finalize_delete` | 下载状态机的各个阶段 | **I** |
| 下载前的 `ParseWorker` | `downloader/parse_worker.py:38`（`:87-92` 把 dict 转成 JSON 字符串后回调） | `Downloader.on_parse_finished` / `on_parse_error` | 建任务后取下载地址 | **I**；失败体现为 `TaskStateChanged{to: Failed, error}` |
| `ReparseWorker` | `download/task/reparse_worker.py:21`（由 `task/manager.py:230` 投到线程池） | 重新发射 `create_task`（D1） | 列表类条目的二次解析 | **I**：`task.create` 内部完成展开（草案 01 3.4） |
| `CoverQueryWorker` | `download/cover/query_worker.py:18`（`:131`、`:145`） | `model.updateRowCover` / `onCoverFailed` | 封面缓存与下载 | **Q**：`cover.thumbnail(url, size_class)`【既有】 |

#### 1.8.3 `dispatcher` 主线程派发

| 使用点 | 用途 | 3.x 处置 |
|---|---|---|
| `gui/component/download_list/completed_model.py:186, 190` | 已完成列表分批读取的结果回到 GUI 线程 | **Q**：`task.list(filter: Completed, sort, page)` |
| `util/parse/parser/favorite.py:101, 121, 147` | 收藏夹、订阅、关注列表浮窗的数据回调 | **Q**：`account.favorites()`、`account.subscriptions()`、`account.followings(page)`【新增】 |
| `util/mcp/invoke.py:35` `call_in_main_thread`（`mcp/tools/{parse,download,task}.py` 中约 20 处）、`invoke.py:87` `wait_for_signal` | MCP 的 HTTP 线程切回 GUI 线程读写解析树和任务；通过"临时连接广播信号 + predicate 过滤 + 超时"来等待异步结果 | **X**：3.x 的 RPC / MCP 直接调用 `App`（ADR-006 第 7 节），用 `operation_id` 关联结果。"等广播信号"这种模式整体废弃 |

#### 1.8.4 其他"后台线程 → GUI"的组件信号（选列）

| 信号 | 位置 | 用途 | 3.x 处置 |
|---|---|---|---|
| `Application.network_ready()` | `main.py:363`（`:615` 发射，`:377` 连接 `init_auth_info`） | 网络栈预热完成后，开始初始化登录态 | **I**：core 启动流程的一部分；结果体现为 `AuthStateChanged{Verifying → LoggedIn / Anonymous / Expired}` |
| `MainWindow.areaDetected(object)` | `gui/interface/main_window.py:23`（`:554` 发射） | 首次启动时检测出口地区（选 CDN 列表） | **Q**：`system.detect_region()`【新增】；也可以并入 `system.doctor` |
| `diskSpaceReady(str, object)`、`filesystemTypeReady(str, str)` | `gui/component/setting/card.py:145-146` | 设置页显示磁盘剩余空间和文件系统类型 | **Q**：`system.disk_info(path)`【新增】 |
| 其余（`rule_builder`、`pager.pageChanged`、`search.scrollToItem` 等） | `gui/component/**` | 纯控件间通信 | **F** |

---

## 2. 专题

### 2.1 toast / 通知 → "core 发结构化 Notice，文案归前端"

#### 2.1.1 规则

1. **能用状态表达的，不发 Notice**。任务失败、解析失败、登录过期这类信息，本来就是一次状态迁移。错误随状态事件携带（`TaskStateChanged.error`、`SourceStateChanged.Failed{CoreError}`、`AuthStateChanged{state: Expired}`），前端**自己决定**是否再弹 toast。2.x 的典型重复是 `downloader.py:744-774`：先把状态改为 FAILED 并 `update_item`，再单独发一条错误 toast。
2. **Command / Query 自己的失败，用返回的 `CoreError` 表达**，不发 Notice。
3. **只有"没有状态载体的提示"才发 Notice**，例如编码回退、附加内容被跳过、已加入队列、命名规则被迁移重置。
4. **payload 规范**：`Notice{ notice_id, severity: Info | Success | Warning | Error, code, context, error?: CoreError, scope: {session_id?, task_id?, operation_id?}, group_key?, count, sticky }`
   - `code` 有两种来源：错误类直接复用 `ErrorCode`，提示类使用新的 `NoticeCode` 枚举（建议前缀 `N_`，同样"永不改义"）。
   - `context` 只放结构化参数（标题、数量、编码名），**不放任何拼好的文案**；脱敏规则与 `CoreError.context` 相同。
   - `group_key` 加 `count`：core 在短时间窗内把同类提示聚合成一条。2.x 的限流逻辑散落在各处：`task/manager.py:61-81` 的 3 秒去重、`parse.py:850-860` 的 3 秒去重、`download/parse/video_info.py:39-43` 按进程对每组编码组合只提示一次、`parse/additional/worker.py:33-39` 按固定间隔限流。3.x 统一成这一种机制。
   - `sticky`：需要用户看见并确认的提示（例如命名规则被重置），保留在 `notice.pending()` 中，直到前端调用 `notice.dismiss(ids)`。
5. **展示形态归前端**：短 toast、可关闭的长消息、系统托盘通知，都由前端按 `code` 和 `severity` 选择。core 不区分 `show` / `show_long_message` / `sys_show`。
6. **长文本（异常、FFmpeg stderr）不进 `context`**：只给一个诊断引用，例如 `context.log_ref`，前端需要时再通过诊断接口读取（具体接口留给 P2 定）。这样既避免 UI 塞进大段原始输出，也避免把路径、URL 泄露进事件流。

#### 2.1.2 2.x 全部 toast 发射点的去向（共 38 处：util 19 处、GUI 19 处）

**util 层（19 处，全部要改造；core 不再产出文案）**

| 位置 | 2.x 内容 | 3.x 去向 |
|---|---|---|
| `auth/base.py:56`（被 `user.py:89, 115, 131, 149, 176, 182` 调用） | 获取用户信息失败、登录已过期、获取头像失败、注销失败 | 登录过期 → `AuthStateChanged{state: Expired}`（错误码 `AUTH_EXPIRED`）；获取用户信息失败 → `AuthStateChanged{state: Unknown, reason: NET_* / RISK_412}`；获取头像失败 → 静默，只写日志；注销失败 → `login.logout` 返回的 `CoreError` |
| `parser/base.py:229` | 需要登录 | `CoreError AUTH_REQUIRED`，经 `SourceStateChanged.Failed` 送出 |
| `parser/dynamic.py:53` | 自动解析中途停止（带页码） | `OperationFinished{outcome: PartiallyFailed, error, context: {page}}` |
| `preview/previewer.py:101` | 媒体信息已更新（仅手动触发时） | **F**：前端在自己发起的 Query 成功后提示 |
| `preview/previewer.py:144` | 获取媒体信息失败（**标题是硬编码的中文**） | `media.stream_options` 返回的 `CoreError`（如 `RES_PAID_ONLY`、`RES_DRM_PROTECTED`【新增】） |
| `download/parse/video_info.py:45` | 编码回退：请求的是 A，实际用的是 B | `Notice{N_CODEC_FALLBACK, context: {requested, actual}, group_key}`；同时把实际编码写进任务的变体信息 |
| `additional/worker.py:41` | 获取播放器信息失败，已跳过字幕与章节 | `Notice{N_PLAYER_INFO_SKIPPED, scope.task_id, group_key}` |
| `downloader.py:737` | 下载失败（取下载地址时出错） | `TaskStateChanged{to: Failed, error}` |
| `downloader.py:770` | 下载失败（不再自动重试的终态） | 同上 |
| `downloader.py:1078` | 上一轮 FFmpeg 仍在运行 | `TaskStateChanged{to: Failed, error: MEDIA_FFMPEG_BUSY}`【新增错误码】 |
| `downloader/manager.py:73`（sys_show） | 全部下载完成 | `TaskQueueDrained`【新增】 |
| `merger.py:470` | 合并 / 转换失败（附 stderr） | `TaskStateChanged{to: Failed, error: MEDIA_FFMPEG_FAILED, context.log_ref}` |
| `task/manager.py:68` | 已添加到下载队列（3 秒去重） | `task.create` 的返回值；前端自己提示。批量来源（自动添加）可以发 `Notice{N_TASKS_QUEUED, count}` |
| `task/manager.py:329` | 单个条目建任务失败 | `task.create` 结果中的 `failed[]{node_id, error}` |
| `task/manager.py:346` | 组装任务记录失败 | 同上，作为整体失败返回 |
| `task/manager.py:488` | 写入 task.db 失败 | `OperationFinished{outcome: Failed, error: IO_*}` |
| `task/reparse_worker.py:44` | 二次解析失败 | `task.create` 结果中的 `failed[]` |
| `misc/update.py:184` | 已是最新版本（仅手动） | `system.check_update` 的返回值，`should_update = false` |
| `misc/update.py:189` | 检查更新失败。**自动检查失败也会弹**（`on_error` 不区分是否手动） | 返回 `CoreError`；core 在自动检查失败时**只写日志** |

**GUI 层（19 处，3.x 基本都是前端内部的事）**

| 位置 | 内容 | 3.x 去向 |
|---|---|---|
| `download_list/item_delegate.py:228` | 打开文件位置时文件不存在 | `library.reveal` 返回的 `CoreError`（草案 03 第 8 节第 5 条，#507） |
| `download_list/list_view.py:217, 221` | 正在合并的任务不能重新下载 / 已开始重新下载 | 前者是 `task.redownload` 返回的 `CoreError`（判断放在 core）；后者 **F** |
| `profile.py:74`、`dialog/login.py:311` | 已注销 / 登录成功 | **F**（依据 `AuthStateChanged` 或 Command 的返回值） |
| `setting/card.py:1023, 1041, 1050` | 已复制令牌 / 已重新生成令牌 / 已复制客户端配置 | **F** |
| `widget/pager.py:187` | 页码非法 | **F**（表单即时校验；最终以 `parse.load_page` 的 `ARG_*` 为准） |
| `interface/download.py:146` | 读取下载任务失败 | `task.list` 返回的 `CoreError` |
| `main_window.py:714` | 下载目录不可访问 | `system.doctor` 的检查项，启动时 core 发 `Notice{sticky, code: IO_DOWNLOAD_DIR_UNWRITABLE}`【新增错误码】 |
| `main_window.py:724` | 找不到 FFmpeg | `system.doctor` 的检查项，并发 `Notice{sticky, code: MEDIA_FFMPEG_MISSING}`【既有错误码】 |
| `main_window.py:743` | 配置迁移重置了命名规则 | `Notice{sticky, N_NAMING_RULES_RESET}`（迁移在 core 中完成，只有 core 知道发生过） |
| `interface/parse.py:302` | 签名密钥（wbi）不可用 | `SourceStateChanged{state: Failed, error: NET_SIGNING_KEYS_UNAVAILABLE}`【新增错误码】。等待密钥的逻辑（`parse.py:262-335`）下沉到 core，等待期间为 `SourceStateChanged{state: Loading, waiting: SigningKeys}` |
| `interface/parse.py:365` | 解析失败 | `SourceStateChanged.Failed{CoreError}` |
| `interface/parse.py:690` | 媒体信息未就绪，不允许下载 | `task.create` 返回的 `CoreError`，或由前端依据 `media.stream_options` 的结果禁用按钮 |
| `interface/parse.py:854` | 已跳过重复下载 | 见 D3 |
| `interface/setting.py:368` | MCP 服务启动失败 | 对应 Command 的 `CoreError`（P7 RPC 阶段） |
| `interface/setting.py:384` | 配置需要重启后生效 | `config.set` 的返回值带 `requires_restart: bool`【扩展】；前端提示 |

### 2.2 登录流程 → 登录状态机事件

#### 2.2.1 2.x 现状【事实】

- **扫码**：`QRCode.generate` 请求二维码，在本地生成 `QPixmap` → 用 QTimer 每 1 秒轮询一次 → 每次轮询都发 `update_scan_status(code)`，状态码为 86101 / 86090 / 0 / 86038 → `code == 0` 时写入 Cookie → 对话框显示"登录成功"，300ms 后关闭 → `main_window.py:380-381` 再调用 `user_manager.get_user_info()` → `update_avatar`、`update_preview_info`。二维码**过期（86038）后不会停止轮询**，也不会自动刷新（`qrcode.py:136-142`）。
- **短信**：先校验手机号 → `Captcha.init_geetest` 取 `token / gt / challenge`，放入全局类 `CaptchaInfo` → `start_server` 在 `127.0.0.1:2333` 起本地 HTTP 服务，并用系统浏览器打开 `captcha.html` → 页面完成 geetest 后 POST 回调 → 监听线程写入 `seccode / validate`，再发 `send_sms` → `SMS.send` → `sms_sent` → 对话框开始 **60 秒倒计时（前端写死）** → `SMS.login` → `sms_login_success`。
- **Cookie**：`CookieLogin.login` 验证 nav 接口 → `login_success`。
- **登录态校验**：启动时 `network_ready` → `UserManager` 请求 nav，失败时按 5 / 15 / 45 秒退避重试；`isLogin = false` 但本地仍标记为已登录 → 登录过期；nav 响应中顺带写入 wbi 密钥。

#### 2.2.2 3.x 状态机

**账户状态**（`login.status()` 返回快照；状态变化时发 `AuthStateChanged`【新增，E-S】）：

| 状态 | 进入条件 | payload |
|---|---|---|
| `Unknown` | 启动时尚未校验；或者 nav 请求因网络原因多次失败 | `reason?: CoreError (NET_*)` |
| `Verifying` | 正在请求 nav（启动时、登录成功后、手动刷新） | — |
| `Anonymous` | 从未登录；注销成功 | — |
| `LoggedIn` | nav 返回 `isLogin = true` | `profile: {uid, uname, avatar_url, vip?}` |
| `Expired` | 本地有凭据但 nav 返回未登录；或者任意接口返回 -101 | `reason: AUTH_EXPIRED` |

**登录尝试**（每次尝试有一个 `login_id`，彼此独立；对话框关闭时调用 `cancel`）：

| 方式 | 接口 | 状态与事件 |
|---|---|---|
| 扫码 | `login.qr.start()` → `{login_id, qr_url, expires_at}`；`login.qr.cancel(login_id)`【新增】 | core 以 1 秒间隔轮询（沿用 2.x 的频率），**只在状态变化时**发 `LoginQrStateChanged{login_id, state: WaitingScan → WaitingConfirm → Succeeded \| Expired \| Failed{error} \| Cancelled}`【新增，E-S】。进入 `Expired` 后**停止轮询**，前端提供"刷新二维码"按钮，即再次调用 `start`。`Succeeded` 后 core 写入凭据，接着发 `AuthStateChanged(Verifying → LoggedIn)` |
| 短信 | `login.captcha.start()` → `{captcha_id, gt, challenge}`【新增】；前端在 WebView 内完成 geetest；`login.sms.send(captcha_id, cid, tel, {validate, seccode})` → `{sms_ticket, resend_after_secs}`【扩展】；`login.sms.verify(sms_ticket, code)` → `LoginResult`【既有】 | 全程是请求 / 响应，**不需要事件**。倒计时由前端依据 `resend_after_secs` 自行计算（2.x 写死 60 秒）。风控错误使用 `RISK_CAPTCHA_REQUIRED` / `RISK_412` |
| Cookie | `login.cookie.import(text)`【既有】 | 返回 `LoginResult` 或 `CoreError`；成功后发 `AuthStateChanged` |
| 注销 | `login.logout()`【既有】 | `AuthStateChanged(→ Anonymous)` |

**副作用**：`AuthStateChanged` 是 P9（`update_preview_info`）的替代。前端收到后，对可见会话重新调用 `media.stream_options`；core 也可以给会话快照打上"流选项已失效"的标记。wbi 密钥的获取和补取完全在 core 内部完成，不对外暴露。

### 2.3 下载进度：2.x 频率现状与 3.x 节流建议

#### 2.3.1 2.x 现状【事实】

| 来源 | 频率 | 依据 |
|---|---|---|
| 下载中任务的速度、进度、剩余时间 | **每个任务每 1 秒一次**。QTimer 的间隔是 1000ms，按实际经过的时间折算速度；剩余时间用 EMA（α = 0.3）平滑 | `downloader.py:610-612, 1635-1654` |
| 合并 / 转换进度 | FFmpeg `-progress` 每 0.5 秒输出一组数据，**只在整数百分比变化时**发射，上限 99% → 每个任务 ≤ 2 Hz | `ffmpeg/runner.py:27, 167, 329-334` |
| 自动重试倒计时 | 每个待重试任务每 1 秒一次（只为刷新"N 秒后重试"的文案；不落盘） | `downloader.py:835-853` |
| 附加内容的步骤文案 | 每个步骤一次 | `additional/worker.py:151-154` |
| 并发上限 | 同时下载 `download_parallel`，默认 1、最大 10；同时合并 `merge_parallel`，默认 1、最大 4 | `config.py:372, 376` |
| 持久化 | 每次 `update_item` 都会把完整的 `TaskInfo` JSON 快照投到写线程（按任务合并成最新值），即**进度落盘频率与界面刷新频率绑定** | `downloader.py:1863-1865`、`task/manager.py:414-429` |
| GUI 侧的消化方式 | 只重绘**可见行**；按进度或大小排序时会触发重排 | `download_list/model.py:420-430`、`proxy_model.py:278-290` |

据此估计，2.x 在稳态下的进度信号总量 ≤ 10 Hz（下载）+ 8 Hz（合并）+ 待重试任务数 × 1 Hz【推断】。进度并不是压力来源；压力来自**批量状态变化**：一次建 1600 个任务，`add_to_downloading_list` 只发一次，但批量取消时 `remove_from_downloading_list` 会**逐个**发射（`task/manager.py:540-542`），每一次都会触发调度和徽章刷新。

#### 2.3.2 3.x 建议

1. **采样与推送解耦**：core 内部仍以 1 秒为窗口计算速度，EMA α = 0.3（沿用 2.x 经过验证的平滑参数）。推送频率单独限定：每个任务默认 **4 Hz**（低于 ADR-006 的 10 Hz 上限，足以让进度条动画顺滑），全局总上限默认 **60 条 / 秒**。这两个数值在 P5 实测后再调整。
2. **按 tick 批量推送**：每 250ms 发一条 `TaskProgress{items: [{task_id, phase, step?, bytes_done, bytes_total?, percent?, speed_bps?, eta_secs?}]}`，只包含本 tick 内有变化的任务。目的是减少 Tauri IPC 次数和 JSON 序列化开销；与 ADR-006"按任务合并成最新值"不冲突（批内每个任务只保留最新值）。
3. **末值与顺序保证**：任务发生状态迁移前，先把该任务待发的进度刷出，保证"最后一条 `TaskProgress`"的 seq 小于随后那条 `TaskStateChanged` 的 seq。完成时由 core 把进度归位为 100%（2.x 在 `merger.py:363-366` 专门修过合并进度停在 99% 的问题）。
4. **倒计时零事件**：自动重试改为发一次 `TaskStateChanged{to: Failed, retry: {attempt, max, at}}`，倒计时由前端根据 `at` 本地计算。2.x 每个待重试任务每秒一条信号，这部分直接取消。
5. **步骤用结构化字段**：`status_label`（2.x 中是已翻译的整句，例如 `downloader.py:819-824`）改为 `phase` / `step` 枚举加参数，文案由前端查表。
6. **进度落盘与推送解耦**：任务库只在分片提交、状态迁移、退出时写入，另加一个低频心跳（例如 5 秒）。不再"每推送一次就序列化一次完整快照"。
7. **合并进度**：沿用"整数百分比变化才发"的去重，再纳入第 1 条的统一限频。总时长未知时，发 `percent = null`，前端显示为不确定进度（2.x 在 `runner.py:315-324` 记录了这种情况，但界面上只能看起来像卡住了）。
8. **解析进度**：`OperationProgress` 同样合并，≤ 4 Hz；而 `NodesAppended` 属于状态类，不能丢，可以按页批量。

---

## 3. 新增事件与接口清单

### 3.1 新增 Event（11 个）

| 事件 | 类别 | payload（示意） | 取代的 2.x 通信 |
|---|---|---|---|
| `TasksCreated` | E-S（批量） | `operation_id?`、`tasks: TaskSummary[]`（`task_id, source_key, title, content_kind, state, created_at`） | D4 |
| `TaskStateChanged` | E-S（允许批量） | `task_id, from, to, error?: CoreError, retry?: {attempt, max, at}, library?: {variant_id}`。`to` 取值：Queued / Resolving / Downloading / Paused / AwaitingMerge / Merging / Converting / AwaitingDecision / Completed / Failed / Cancelled | D6、D7（完成部分）、D8、D12（状态部分）、T3 的前置条件 |
| `TaskProgress` | E-P（按 tick 批量） | `items[]: {task_id, phase: Download \| Merge \| Convert \| Additional, step?, bytes_done, bytes_total?, percent?, speed_bps?, eta_secs?}` | D12（进度部分）、`FFmpegRunner.progress_signal` |
| `TasksRemoved` | E-S（批量） | `task_ids[], reason: Cancelled \| Removed` | D7（取消部分） |
| `TaskCountsChanged` | E-A | `queued, active, merging, failed, completed` | D11 |
| `TaskQueueDrained` | E-S | `completed, failed, skipped, since` | T3 |
| `AuthStateChanged` | E-S | `state: Unknown \| Verifying \| Anonymous \| LoggedIn \| Expired, profile?, reason?: CoreError` | L4、P9、`network_ready` 之后的结果、登录过期提示 |
| `LoginQrStateChanged` | E-S | `login_id, state: WaitingScan \| WaitingConfirm \| Succeeded \| Expired \| Failed \| Cancelled, error?` | `QRCode.update_scan_status` |
| `Notice` | N | `notice_id, severity, code, context, error?, scope, group_key?, count, sticky` | T1 / T2 中没有状态载体的那部分 |
| `UpdateAvailable` | E-S（sticky） | `version, current, notes, url, published_at, prerelease` | U2（自动检查） |
| `ConfigChanged` | E-A | `keys[], revision` | P8、I1 的跨窗口 / 跨端同步（可选；单窗口时前端可以不订阅） |

### 3.2 既有事件的 payload 扩展（修订草案 01）

| 事件 | 扩展 | 原因 |
|---|---|---|
| `SourceStateChanged` | `summary{title, source_kind, total_items?}`、`redirected_from?`、`waiting?: SigningKeys`、`hints[]`（`InteractiveExplorable{node_id}`、`PaginationSuggested{total_pages}`） | P1 的 title / category、P10 的重定向、wbi 等待、P12 的互动视频提示、`parse.py:595-601` 的"建议自动解析分页" |
| `PaginationChanged` | `loaded_items, total_items?, loaded_pages, total_pages?` | P2 |
| `OperationProgress` | `operation_id, op_kind, done, total?, unit: Page \| Link \| Node \| Item \| File, current?{page? \| node_title?}`；**禁止携带文案** | `ProgressParseWorker.update_progress(str)` |
| `OperationFinished` | `outcome: Succeeded \| Cancelled \| Failed \| PartiallyFailed, error?, result?` | `parser/dynamic.py:53` 中途停止；`task.create` 的批量结果 |
| `NodesUpdated` | `fields` 中包含 `library_state`，以及"会话内重复"标记 | `episode/base.py:61`、`dynamic.py:103` 的 `mark_download_history` |

### 3.3 新增或扩展的 Command / Query

| 接口 | 类型 | 说明 | 取代 |
|---|---|---|---|
| `media.stream_options(session, node_id? \| policy)` | Query | 返回代表条目的可选画质 / 编码 / 音质 / 容器、`from_fallback`、`source_node`；候选回退在 core 中完成 | P4、P5 |
| `media.stream_size(session, node_id, selection)` | Query | 按需补取缺失档位，返回文件大小 | P6、P7、`QueryInfoWorker` |
| `task.create`（扩展结果） | Command，长操作 | 结果为 `{created[], skipped[], failed[], conflicts[]}`；有冲突时操作停在"等待决策" | D1、D2、D3 |
| `task.resolve_conflicts(operation_id, decisions[], remember?)` | Command | 批量回答重复下载冲突（草案 03 6.2） | D2 |
| `task.redownload(task_ids)` | Command | 已完成或失败的任务重新排队，**不删除**现有文件 | D8、`list_view.py:213-223` |
| `task.list(filter, sort, page)` | Query | 在 ADR-006 的基础上增加 `sort` | D9、D10、`QueryWorker`、`completed_model` |
| `task.counts()` | Query | `TaskCountsChanged` 对应的快照 | D11 |
| `login.captcha.start()` | Command | 由 core 请求 B 站接口，取得 `gt / challenge / token`，交给前端渲染 geetest | L1、L2、`Captcha.init_geetest` |
| `login.sms.send(captcha_id, cid, tel, geetest)` | Command（签名扩展） | 返回 `{sms_ticket, resend_after_secs}` | L3、`SMS.sms_sent` |
| `login.qr.cancel(login_id)` | Command | 关闭对话框时停止轮询 | `QRCode.cleanup` |
| `system.check_update(manual)` | Query | 见 U1 | U1、U2、`UpdateCheckWorker` |
| `system.detect_region()` | Query | 检测出口地区 | `areaDetected` |
| `system.disk_info(path)` | Query | 剩余空间、文件系统类型 | `diskSpaceReady`、`filesystemTypeReady` |
| `account.favorites()` / `account.subscriptions()` / `account.followings(page)` | Query | 收藏夹、订阅、关注列表浮窗的数据 | `parser/favorite.py` 的 dispatcher 回调 |
| `notice.pending()` / `notice.dismiss(ids)` | Query / Command | sticky 通知和启动早期通知的收件箱 | `pending_signals` 机制 |
| `config.set`（扩展结果） | Command | 返回值中增加 `requires_restart` | `setting.py:384` |

### 3.4 建议新增的错误码与 NoticeCode

| 码 | 类别 | 来源 |
|---|---|---|
| `NET_SIGNING_KEYS_UNAVAILABLE` | 网络 | wbi 密钥获取超时（`parse.py:296-307`） |
| `RES_DRM_PROTECTED` | 资源 | `previewer.py:108` |
| `MEDIA_FFMPEG_BUSY` | 媒体处理 | `downloader.py:1068-1082` |
| `IO_DOWNLOAD_DIR_UNWRITABLE` | 配置 / 存储 | `main_window.py:706-720` |
| `N_TASKS_QUEUED`、`N_DUPLICATE_SKIPPED`、`N_CODEC_FALLBACK`、`N_PLAYER_INFO_SKIPPED`、`N_NAMING_RULES_RESET` | NoticeCode | 见 2.1.2 |

---

## 4. 重点发现（12 条）

1. 【事实】signal_bus 共 35 个信号，与 ADR-006 一致，按子系统为 Toast 3 / Parse 12 / Download 13 / Login 4 / Update 2 / Interface 1。其中 `start_next_task` 是死信号。"主窗口就绪前缓存"机制只覆盖 5 个发射点（全部在 auth），其余信号在 GUI 连接之前发出就会丢失。
2. 【事实】大量信号携带**不可序列化或可变**的对象：`TaskInfo`（D4、D6、D7、D12）、`TreeItem` 整树（P1、P3，靠"发出即转移所有权"的约定保证线程安全）、回调函数（P6、P7）、`threading.Event` 加结果 dict（D2）、`bytes | QPixmap` 联合类型（L4）。这些都要重新设计为 DTO，不能"原样搬"成事件。
3. 【事实】D2 让建任务线程执行 `done_event.wait()`，**没有超时**，同时 GUI 逐条排队弹窗。MCP 因此必须显式指定重复下载策略（`task/manager.py:685-687` 注释）。3.x 应改为"返回冲突 + 再次 Command"，core 不阻塞任何线程。
4. 【事实】**任务调度在 GUI 层**：`auto_manage_concurrent_downloads` 有 9 个发射点，最终由 `download_list/model.py:333-415` 扫描 GUI 模型里的任务列表，按并发上限启动任务。"全部下载完成"通知也由 GUI 的 `removeTask` 判断计数归零后触发。3.x 必须把调度器和"队列清空"判断收回 core，这两个信号随之废弃。
5. 【事实】util 层有 19 处 toast 发射点，文案都在 core 一侧生成（`Translator.*`，`previewer.py:144` 甚至硬编码了中文标题）。另外 `status_label`、解析进度 `update_progress(str)` 也是已经翻译好的整句。这直接违背 ADR-006"core 不生成面向用户的文案"，要整体改成 `code + context`。
6. 【事实】同一失败经常**双重上报**：先改状态并刷新列表，再单独弹 toast（`downloader.py:744-774`、`merger.py:461-475`）。3.x 的规则是：能用状态表达的就不发 Notice，前端依据状态事件里的 `error` 自行决定是否提示。
7. 【事实】进度频率：每个下载任务 1 Hz（QTimer 1000ms），合并 ≤ 2 Hz（整数百分比变化），待重试任务 1 Hz（只为刷新倒计时文案），二维码轮询 1 Hz 且每次都发射。进度落盘频率与界面刷新绑定。下载并发上限 10、默认 1。
8. 【推断】ADR-006 验证项中"1600 个任务同时运行"的压力，主要来自**批量状态事件**，而不是进度：2.x 中下载并发最多 10 个，而批量取消会逐个发射 `remove_from_downloading_list`，每次都触发调度和徽章刷新。建议允许状态类事件**批量但不丢、不合并**，并且把重试倒计时改为一次性的 `retry.at`。
9. 【事实】MCP 适配层只能靠"临时 connect 广播信号 + predicate 过滤 + 超时"来等待自己那次请求的结果（`mcp/invoke.py:87-125`、`mcp/tools/parse.py:280-330`、`mcp/tools/download.py:419-432`），因为信号没有关联 ID。这说明 3.x 的长操作必须以 `operation_id` 关联结果，事件封套的 `scope` 中也应能带上 `operation_id`。
10. 【事实】建任务有三条入口：广播信号 `create_task`、`ReparseWorker` 二次解析后**重新发射** `create_task`、`episode/dynamic.py:113` 直接调用 `task_manager.create`（自动添加到下载列表时会绕过 show_toast 和 options）。3.x 应只保留 `task.create` 一个入口。
11. 【事实】登录依赖本地 HTTP 服务（`127.0.0.1:2333`，端口写死）加系统浏览器来完成 geetest，参数通过全局可变类 `CaptchaInfo` / `SMSInfo` 传递。二维码过期后仍按 1 秒间隔继续轮询，直到对话框关闭。3.x 改为 WebView 内完成 geetest、按 `login_id` 隔离每次尝试、状态只在变化时推送。
12. 【事实】"媒体信息预览"是一个隐藏的下载前置条件：`check_preview_info` 依据全局 `PreviewerInfo` 控制能否下载（`parse.py:684-693`）；候选回退和"登录后重取"（P9）都跨越 GUI 与 core。ADR-006 的用例清单和草案 01 都**没有覆盖**这一块，需要新增 `media.*` 分组。

---

## 5. 与 ADR-006 / 草案的冲突或需要修订之处

| # | 涉及文档 | 问题 | 建议 |
|---|---|---|---|
| 1 | ADR-006 §4"2.x 的 35 个信号逐一映射" | signal_bus 只是跨层通信的一部分。worker 信号（约 13 类）、`invokeMethod`、dispatcher 和 MCP 的 `call_in_main_thread` 承载了同样多的语义，只映射 35 个信号会漏项 | 在验收口径中纳入第 1.8 节的清单 |
| 2 | ADR-006 §4 事件分类 | 只有"状态迁移类"和"进度类"两类，装不下计数、配置版本这类"最新值"（D11），也装不下没有快照的通知（Notice、UpdateAvailable） | 增加**聚合值类**（可合并、末值必达、必须有对应的快照字段）和**通知类**（不合并、可按 `group_key` 聚合、sticky 的进收件箱） |
| 3 | ADR-006 §4"不丢、不合并" | 没有说明是否允许批量。1600 个任务的创建或取消如果逐条推送，IPC 开销会很大 | 明确"不合并"指不丢弃、不覆盖，**允许**在同一条事件内批量携带多项；批量事件的 `scope` 可以为空，通过 `kind` 过滤 |
| 4 | ADR-006 §4 封套 | `scope` 只有 `session_id` / `task_id` | 增加 `operation_id`（发现 9）和 `login_id`（登录尝试） |
| 5 | ADR-006 §2 用例清单 | 缺少 `media.*`（流选项、大小）、`system.check_update`、`account.*`、`notice.*`、`task.redownload`、`task.resolve_conflicts`、`task.counts`、`login.captcha.start`、`login.qr.cancel`；`task.list` 缺少 sort 参数 | 按第 3.3 节补充 |
| 6 | ADR-006 §2 登录行"geetest 的 challenge 与结果由前端完成" | challenge 要通过请求 B 站接口获得，属于 core 的网络职责；只有渲染和交互在前端 | 改为"challenge 由 core 获取（`login.captcha.start`），geetest 由前端渲染，结果回传给 `login.sms.send`" |
| 7 | ADR-006 §4"先取快照，再接增量" | Notice、UpdateAvailable、TaskQueueDrained 没有快照，前端在启动、重连、切换窗口时会漏掉。2.x 只在 5 处用 `pending_signals` 解决过这个问题 | 规定 sticky 通知必须能从 `notice.pending()` 取回；非 sticky 的瞬时通知允许丢失，并在 ADR 中写明 |
| 8 | ADR-006 §4 / §7 与草案 01、03 | `kind` 的规范字符串形式未定：命令用点分小写（`task.create`），草案中的事件用 PascalCase（`SourceAdded`）。JSON-RPC 通知和 `--jsonl` 都需要一个稳定的字符串 | 建议 Rust 枚举变体用 PascalCase，封套 `kind` 用点分 snake 形式（例如 `parse.source_added`、`task.state_changed`），由 schema 固定映射；在 ADR-006 中写定 |
| 9 | 草案 01 §10 `OperationProgress` | 没有约束 payload，容易延续 2.x"在进度里传翻译好的文案"的做法 | 规定 `done / total / unit / current` 等结构化字段，禁止携带文案 |
| 10 | 草案 01 §10 事件表 | 缺少 2.x 已有的几类信息：重定向（P10 util 侧）、互动视频确认提示（P12）、wbi 等待、"建议自动解析分页" | 按第 3.2 节扩展 `SourceStateChanged` |
| 11 | 草案 03 §6.1 第二个检查点"按策略自动处理，不再弹窗" | 默认策略是"询问"（§11），但第二个检查点又声明不询问。两者冲突时的行为没有定义，例如实际拿到的变体与偏好不同、并且命中"其他变体已存在" | 建议任务进入 `AwaitingDecision` 状态（发 `TaskStateChanged`），复用 `task.resolve_conflicts` 批量作答；或者明确规定第二个检查点上"询问"自动降级为"下载为新变体"。二选一，写进草案 03 |
| 12 | ADR-006 §6 规则 2 与 2.x 现状 | 规则要求前端按错误码查翻译，但 2.x 的 `ErrorCode` 还不存在，网络错误分类（`NetworkErrorInfo`）也只在解析入口使用 | 第 3.4 节列出的新码需要并入 ADR-006 的表格；`NET_*` 的细分（代理、TLS、超时）应覆盖 `util/network/error.py` 中现有的 `NetworkErrorKind` 分类，P2 时逐项对齐 |
| 13 | ADR-006 §4 进度上限"默认每个任务 ≤ 10 Hz" | 上限可以保留，但默认值偏高；而且没有提到推送与持久化解耦 | 建议默认 4 Hz、按 tick 批量推送，并明确进度落盘不跟随推送频率（第 2.3.2 节） |

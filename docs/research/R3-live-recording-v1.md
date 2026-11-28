# R3 1.x 直播录制实现调研（为 3.x 直播流 Source 提供设计输入）

| 项 | 内容 |
|---|---|
| 状态 | 调研产出物（只读调研，未改动任何仓库） |
| 日期 | 2026-11-28 |
| 来源 | 仓库 `D:\Projects\Python\Bili23_Downloader_V2.2`，远端分支 `origin/classic`（tip `cf6891e2`，v1.70.4，version_code 170400）；`origin/main`（2.x）；`ScottSloan/ffmpeg-build`（HEAD `e4f3d336`，2026-10-02） |
| 关联 | Plan 第 0 节补充 8、第 3 节"下载引擎"行、第 6.2 节（补充 8、#495）、第 7 节 `bili23-download`；ADR-000、ADR-003、ADR-005 |

**标注约定**：【事实】= 能在代码或 git 记录里直接找到出处；【推断】= 由代码行为推出，未实机验证；【待验证】= 需要在 P2/P3 spike 中实测或抓包确认。

下文的 `文件:行号` 若无特别说明，均指 `origin/classic` 上的文件（用 `git show origin/classic:<path>` 查看）。

---

## 0. 结论摘要

1. 1.x 有**两代**直播录制实现【事实】：
   - **第一代（v1.52 起，2024-10 → 2025-08 初）**：单窗口；用旧接口 `room/v1/Room/playUrl?platform=h5` 取 m3u8；调用 FFmpeg `-i <m3u8> -c copy <out>.mp4` 录制；失败只重试一次。
   - **第二代（v1.65 起，2025-07-29 → 1.x 终版）**：直播间列表、批量录制、录制选项对话框；用 `xlive/web-room/v2/index/getRoomPlayInfo` 取 **HTTP-FLV**；Python `requests` 流式读取后**原样写 `.flv`**，不调用 FFmpeg、不转封装；支持按时长或按大小分段。
2. 第二代的实现很薄：**没有断线重连、没有开播检测或自动录制、没有弹幕录制、没有线路选择**；分段后的第 2 段及以后**没有 FLV 头**（推断无法单独播放）；还有几处状态与持久化的缺陷（见 3.5 节）。
3. 2.x（PySide6 重写，`045be665`，2026-03-01）删除了全部直播代码，并把 URL 模式注释掉。提交信息里**没有写明移除原因**（见第 5 节）。
4. 对 3.x 来说，1.x 能沿用的是**需求范围**和**接口选择**（Web 端 `xlive/web-room/*`）。拉流、分段、重连、持久化都要重新设计。
5. ffmpeg-build 的现有组件**足以支持"Rust 自己拉流 → 本地文件或 pipe → FFmpeg 转封装"这条路线**，前提是只做 FLV 和 fMP4。要支持 HLS-TS，至少要补上 `mpegts` 解复用器和 `aac_adtstoasc` 比特流过滤器。**不建议**让 FFmpeg 自己拉流：那需要 `hls` 解复用器、网络协议和 TLS 库，还会绕开 reqwest 的代理和 Cookie 体系。

---

## 1. 功能范围

### 1.1 第二代（1.x 终版，v1.65–v1.70.4）

| 能力 | 1.x 现状 | 出处 / 说明 |
|---|---|---|
| 支持的链接形式 | 只认 `live.bilibili.com/<数字>` 【事实】 | `src/utils/common/map.py:350`（URL 模式）；`src/utils/parse/live.py:16-19`（`get_room_id` 正则取数字） |
| 短号（靓号）处理 | **没有**把短号显式换算成长号【事实】。查询结果先按 int 键取，再按 str 键取（`live.py:34-38`）；两者都取不到时 `info_json` 不会被赋值。【推断】如果接口返回的键是长号，用短号查询就会在 `get_live_info` 中抛出 AttributeError | 第一代分别保存了 `short_id` 和 `room_id`，用 `get_info` 换算（`bc3d7348:src/utils/live.py:29-48`） |
| b23.tv 短链接 | 走通用的 b23 解析器，跳转后再匹配 live 模式【推断】 | `map.py` 中的 b23 模式；`src/gui/window/main/parser.py:50` |
| 房间信息获取 | `getRoomBaseInfo`：封面、主播名、标题、父分区和子分区、`live_status` 【事实】 | `live.py:21-38`、`live.py:64-76` |
| 开播状态检测 | **只在解析时取一次** `live_status`（0 未开播 / 1 直播中 / 2 轮播中），之后不再刷新【事实】。点击"开始录制"时用的是这个旧值（`live_room_item.py:139-142`）。重启程序后用的是 json 中保存的旧值。界面上的 `live_status_lab` 固定显示"直播中"，没有任何更新代码（`live_room_item.py:214`） | 枚举在 `src/utils/common/enums.py:26-29`；映射在 `map.py:68` |
| 清晰度选择 | 取 `getRoomPlayInfo` 返回的 `g_qn_desc` 中带 `media_base_desc` 的条目，列成"描述 → qn"【事实】 | `src/utils/parse/preview.py:435-445`；对话框 `src/gui/dialog/live_recording_option.py:87-99` |
| 编码选择 | 写死为 AVC（`avc`）和 HEVC（`hevc`）两项【事实】；选中的项如果在当前流中不存在，就拿不到地址（`live_stream.py:29-32` 返回 None） | `preview.py:447-451` |
| 协议选择 | 界面上只有 `http_stream` 一项【事实】；请求固定 `protocol=0, format=0`，即 HTTP-FLV | `live_recording_option.py:89`；`live_stream.py:13-19` |
| 线路（CDN）选择 | **没有**。直接用 `url_info` 的第一项（`host + base_url + extra`）【事实】；只看 `stream[0].format[0]` | `live_stream.py:27-32` |
| 录制格式 | 只录 **FLV**，扩展名 `.flv` 【事实】 | `src/utils/module/recorder.py:27` |
| 转封装 | **不做**。录制模块完全不调用 FFmpeg【事实】 | `recorder.py` 全文 |
| 分段 | 有三种模式：不分段 / 按时长（每 N 分钟）/ 按大小（每 N MB）【事实】。检查由 1 秒一次的监听线程完成（`recorder.py:47-70`、`146-156`）。**缺陷**：对话框里填写的 N 没有被保存（`live_recording_option.py:209-226` 只保存了 `file_split`，没有写 `split_unit`），所以 N 实际上总是默认值 100（`live_room_info.py:34`）【事实】 | 枚举在 `enums.py:174-177` |
| 断线重连 | **没有**【事实】。`record_thread` 结束（流结束、读超时 5s 抛异常）后不会重新连接（`recorder.py:129-139`；超时值见 `src/utils/common/request.py:16`） | — |
| 定时 / 自动录制 | **没有**【事实】。没有轮询开播状态的代码，也没有开播后自动开始录制的逻辑 | — |
| 多房间并发 | 支持【事实】。每个房间面板各自持有一个 `Recorder`，每个 Recorder 开 2 个线程（录制线程和监听线程），并发数没有上限（`live_room_item.py:112-123`；`recorder.py:119-127`）。列表每页显示 50 项（`src/gui/window/live_recording.py:89-94`）。CHANGELOG 中写的是"支持批量进行直播录制"（`13fe86c7`） | — |
| 弹幕录制 | **没有**【事实】。classic 分支中搜不到 `getDanmuInfo`、`broadcastlv` 等直播弹幕相关的接口或域名 | — |
| 播放 | 第二代没有"直接播放"功能。第一代有：调用配置的播放器或系统默认播放器（`50530a7e`、`6038e0cd`）；播放器设置在 `57b8c1a2`（2025-06-11）中被删除 | — |

### 1.2 第一代（v1.52–v1.6x）

| 能力 | 现状 | 出处 |
|---|---|---|
| 房间信息 | `GET https://api.live.bilibili.com/room/v1/Room/get_info?room_id=<短号或长号>`，从中取长号、标题和 `live_status` | `bc3d7348:src/utils/live.py:36-51` |
| 取流 | `GET https://api.live.bilibili.com/room/v1/Room/playUrl?cid=<长号>&platform=h5[&qn=]`，从中取 `quality_description` 和 `durl[0].url`（m3u8） | `bc3d7348:src/utils/live.py:53-80`；到 `b4db9fc1^` 时还加了"自动 = 取最大 qn"（`src/utils/parse/live.py:82-92`） |
| 录制 | `"<ffmpeg>" -y -i "<m3u8>" -c copy "<path>.mp4"`，用 `shell=True` 启动子进程；从 stderr 中解析 `time=`、`size=`、`speed=` 显示进度 | `bc3d7348:src/gui/live_recording.py:177-195`；`4fe30dd7:src/gui/dialog/live.py:184-186` |
| 停止 | 向 FFmpeg 的 stdin 写入 `q`，让它正常收尾（注释写明"强制终止 ffmpeg 进程将导致视频无法播放"） | `bc3d7348:src/gui/live_recording.py:258-260` |
| 重试 | FFmpeg 返回码非 0 时，只重试一次（`bc3d7348` 的提交信息："修复偶然情况下无法录制直播的问题"）；第二次仍失败就弹窗，提示"m3u8 链接是否已经过期" | `bc3d7348:src/gui/live_recording.py:197-210` |
| 范围 | 一次只能录一个房间（模态对话框） | 同上 |

---

## 2. 使用的 B 站接口

| 代 | 接口 | 关键参数 | 用途 | 鉴权 / 签名 | 出处 |
|---|---|---|---|---|---|
| 二 | `GET https://api.live.bilibili.com/xlive/web-room/v1/index/getRoomBaseInfo` | `req_biz=web_room_componet`、`room_ids=<id>` | 房间基础信息（结果在 `by_room_ids` 中，以房间号为键） | 不需要 wbi 签名；带全局 Cookie（buvid3 / b_nut / bili_ticket / buvid4 / buvid_fp），登录后再加 SESSDATA 等（`request.py:44-81`）【事实】。不登录是否能用【待验证】，【推断】可以 | `live.py:21-38` |
| 二 | `GET https://api.live.bilibili.com/xlive/web-room/v2/index/getRoomPlayInfo` | `room_id`、`protocol=0`（http_stream）、`format=0`（flv）、`codec=0,1`（avc,hevc）、`qn` | 清晰度列表（`playurl_info.playurl.g_qn_desc`）和流地址（`stream[].format[].codec[].{current_qn,codec_name,base_url,url_info[].{host,extra}}`） | 不需要 wbi；带 Cookie 和 `Referer: https://www.bilibili.com/` 【事实】。Web 播放器当前还会带 `platform=web`、`ptype=8`、`dolby`、`panorama`、`hdr_type` 等参数，1.x 没有带【待验证】 | `live.py:40-55`（预览）；`live_stream.py:12-32`（录制）；`src/utils/parse/parser.py:13`（Referer） |
| 二 | 流地址本身（CDN 上的 `*.flv?...expires=...`） | `extra` 中带签名和过期时间 | 拉流 | 请求时带 Referer 和 Cookie（`recorder.py:130`）【事实】；地址会过期【推断】 | `recorder.py:129-139` |
| 一 | `GET https://api.live.bilibili.com/room/v1/Room/get_info` | `room_id` | 房间信息、短号换长号 | 带 SESSDATA Cookie | `bc3d7348:src/utils/live.py:38` |
| 一 | `GET https://api.live.bilibili.com/room/v1/Room/playUrl` | `cid=<长号>`、`platform=h5`、`qn` | 清晰度和 m3u8 地址 | 带 SESSDATA Cookie | `bc3d7348:src/utils/live.py:55,71` |

补充：
- 【事实】所有请求都经过 `RequestUtils`。它的 `timeout=5` 对流式读取同样生效（`request.py:16`），并且在"始终使用 HTTPS"关闭时会把 https 降级为 http（`request.py:108-112`，默认开启 `config.py:478`）。
- 【推断】两代用的都是 Web 或 H5 端的 `api.live.bilibili.com` 接口，**没有用 App 或 TV 端接口，也没有 appkey 签名**，符合 ADR-000 的 R1、R4、R5。`room/v1/Room/playUrl` 是旧接口，`platform=h5` 指移动网页端；3.x 应以 `xlive/web-room/v2/index/getRoomPlayInfo` 为准。
- 【待验证】3.x 还需要以下接口，1.x 都没有用到。每个都要在 P2 确认是不是 Web 页面实际在用的接口，以及是否要求 wbi 签名：
  - 短号换长号：`room/v1/Room/room_init?id=`；
  - 批量查询开播状态：例如 `room/v1/Room/get_status_info_by_uids`，或者直接复用 `getRoomBaseInfo` 的多 `room_ids` 查询；
  - 直播弹幕：`xlive/web-room/v1/index/getDanmuInfo` 取 token 和 host，再连 WebSocket（`broadcastlv.chat.bilibili.com`）。

---

## 3. 录制实现（第二代）

### 3.1 调用链

主窗口解析出 live 类型（`src/gui/window/main/parser.py:45`）→ 解析成功后跳转（`parser.py:81-82`、`96-99`）→ 打开直播录制窗口，`add_to_live_list(..., create_local_file=True)`（`src/gui/window/live_recording.py:148-155`）→ 用户点击房间面板上的"开始录制"（`src/gui/component/panel/live_room_item.py:281-287`）→ `start_recording` 依次检查开播状态和录制选项（`live_room_item.py:101-110`）→ 在线程中执行 `recording_thread`：`LiveStream.get_recorder_info()` 取流地址 → `Recorder.start_recording()`（`live_room_item.py:112-123`）。

### 3.2 拉流方式

- 【事实】**自己用 HTTP 读流、写文件**：`requests.Session().get(stream=True)` 加上 `iter_content(chunk_size=1024)`，每 1 KB 加一次锁、写一次文件（`recorder.py:129-139`）。
- 【事实】数据**不经过任何解析**，不识别 FLV tag，不修复时间戳，也不检测关键帧。
- 【事实】没有使用 FFmpeg（第一代用 FFmpeg 拉 HLS）。

### 3.3 缓冲与写盘

- 【事实】先创建文件并写入 1 个字节 `\0`，再以 `r+b` 模式打开，从偏移 0 开始覆盖写入（`recorder.py:23-35`）。没有应用层缓冲，依赖 Python 文件对象自带的缓冲。
- 【事实】工作目录为 `<base_directory>/<主播名>_<房间号>`（`recorder.py:37-45`）；文件名为 `直播录制_YYYYmmdd_HHMMSS__<毫秒>_<标题>.flv`（`recorder.py:27`，格式串中有两个连续的下划线）。
- 【事实】分段：监听线程每秒累计一次时长和大小，达到阈值后在锁内调用 `get_file_buffer()` 打开新文件（`recorder.py:58-70`）。
  - 【推断】**旧文件句柄没有显式关闭**，要等 GC 回收时才关闭和刷盘。
  - 【推断】新文件从流的中途开始写，**没有 FLV header、onMetaData 和 AVC/AAC sequence header**，切点也不在关键帧上。因此第 2 段及以后的文件多数播放器无法单独打开，或开头花屏。
- 【事实】速度和大小每秒回调一次界面（`recorder.py:76-82`、`146-156`）；`total_size` 只写进内存中的 `room_info`，不会定期落盘。

### 3.4 停止与收尾

- 【事实】`stop_recording` 设置 `stop_event`，然后直接 `file_buffer.close()`，**不加锁**（`recorder.py:141-144`）。录制线程在下一个 chunk 到来时，在锁内检查到事件后退出（`recorder.py:133-135`）。
- 【推断】存在竞态：录制线程在锁内检查完事件、还没写入时，另一个线程关闭了文件，写入就会抛出 `ValueError: write to closed file`。流停滞时，录制线程要等到 5 秒读超时才退出。
- 【事实】删除房间时会先停止录制，再删除 json 文件（`live_room_item.py:91-99`）。
- 【事实】停止后不做任何后处理：不转封装、不修复时间戳、不检查文件。

### 3.5 异常处理与已知缺陷

| 项 | 内容 | 类型 |
|---|---|---|
| 线程异常无人处理 | `Thread` 只是 daemon 线程的薄封装，没有异常回调（`src/utils/common/thread.py:5-14`）。`record_thread` 因读超时、连接断开或取流失败（地址为 None）退出后，界面状态仍是"录制中"，监听线程继续显示 0 速度 | 【事实】+【推断】 |
| 直播结束无法识别 | 流正常结束（下播）时，`iter_content` 退出，没有任何状态回写 | 【事实】 |
| 录制状态持久化不一致 | `recording_status` 只在 `update()` 被调用时落盘；第一次录制时，`check_working_directory` 中的 `update()` 会把 `1` 写进 json（`recorder.py:45`），停止时不会写回。重启后面板读到 `recording_status=1`，但按钮显示"开始录制"（`live_room_item.py:237-238`）。点击后会走 `stop_recording` 分支，而此时 `self.recorder` 不存在（`live_room_item.py:125-128`、`281-287`） | 【推断】（静态分析，未实机复现） |
| 分段大小设置不生效 | 见 1.1 节 | 【事实】 |
| 开播状态是旧值 | 见 1.1 节 | 【事实】 |
| 编码不匹配时失败 | 选择的 qn 与 codec 组合不存在时，`get_live_stream_url` 返回 None，随后请求失败 | 【事实】`live_stream.py:29-32` |

---

## 4. 持久化与 UI 交互

### 4.1 `live_file_directory` 中保存的内容

- 【事实】位置：`<用户目录>/Live`，Windows 上为 `%APPDATA%\Bili23 Downloader\Live`（`src/utils/config.py:612`）；启动时自动创建（`config.py:588`）。
- 【事实】每个房间一个文件 `info_<room_id>.json`（`src/utils/common/model/live_room_info.py:121-123`），UTF-8 编码，缩进 4（`live_room_info.py:114-116`）。字段（`live_room_info.py:38-68`）如下：
  - `min_version`
  - `cover_url`、`room_id`、`up_name`、`title`、`parent_area`、`area`
  - `live_status`、`recording_status`、`option_setuped`
  - `base_directory`、`working_directory`、`quality`、`codec`
  - `total_size`、`file_split`、`split_unit`
  - `timestamp`
- 【事实】版本门槛：`live_file_min_version_code = 165000`（`config.py:157`）；低于这个版本的文件在读取时会被删除（`live_room_info.py:118-119`；`live_recording.py:30-47`）。
- 【事实】**只保存房间配置，不保存录制会话**：没有分段清单、没有每段的起止时间、没有异常记录。录制产物（`.flv`）放在用户选择的 `base_directory` 下，不在 `Live` 目录里。
- 【事实】去重：如果同一房间号的 json 已经存在，`create_live_file` 直接返回，房间不会重复加入（`live_recording.py:19-27`、`148-151`）。

### 4.2 UI 流程

1. 在主窗口粘贴直播链接并解析。成功后，下载和选项按钮被禁用（`src/gui/window/main/utils.py:461-464`），并自动弹出"直播录制"窗口（`parser.py:96-99`）。也可以从菜单"工具 → 直播录制(&R)"打开（`src/gui/window/main/main_v3.py:85`、`265-272`）。这个窗口在主窗口启动时就已创建，并在后台线程中读取 `Live/*.json`（`main_v3.py:142`；`live_recording.py:111-119`）；关闭窗口只是隐藏（`live_recording.py:124-125`）。
2. 列表中的每一项是一个房间面板，显示封面、主播、标题、ID、分区、固定的"直播中"标签，以及录制中的红点、大小和速度（`live_room_item.py:197-256`）。
3. 第一次点击"开始录制"时，会弹出"录制选项"对话框（`live_room_item.py:144-151`）：
   - 工作目录（默认为下载目录）；
   - 直播协议（只有 http_stream）、清晰度、编码格式；
   - 自动分段（不分段 / 按时长 / 按大小 + 数值）。
   
   对应代码在 `src/gui/dialog/live_recording_option.py:166-226`。之后 `option_setuped=True`，**不能再修改选项**（界面没有入口）。
4. 再次点击按钮停止录制；"×"按钮删除房间，同时删除 json（`live_room_item.py:289-290`、`91-99`）。

---

## 5. 1.x 直播录制为什么在 2.x 中被移除

- 【事实】移除发生在 `045be665`（2026-03-01，"♻️ refactor: 切换PySide6框架，采用 QFluentWidgets 重构 UI"）。这个提交改动了 386 个文件，删除了 `src/utils/module/recorder.py`、`src/gui/window/live_recording.py`、`src/utils/parse/live*.py` 等文件。
- 【事实】同一个提交在 2.x 的 `src/util/common/data/url_pattern.py:9` 中把 live 模式**注释掉**了：`#("live", re.compile(r"live\.bilibili\.com/(\d+)"))`。2.x 其余代码中没有任何直播功能。
- 【事实】提交信息、2.x CHANGELOG（只保留了最近版本）、README 中**都没有写明移除原因**。GitHub issue 中搜索"直播""录制"，也没有找到与移除相关的讨论（只搜到 #486、#495 等无关条目）。
- 【事实】另一条线索：`3cf659fd`（2025-08-13）在重写 1.65.0 的 CHANGELOG 时，一并删去了"支持批量进行直播录制""支持自定义录制编码格式"两条。之后 1.x 的 CHANGELOG 和 README 中再也没有出现"直播"字样，但菜单入口一直保留到 v1.70.4（`main_v3.py:85`）。
- **结论：未找到明确记录。**
  - 【推断】可能的原因：2.x 是整体换框架重写，直播功能实现薄、缺陷多（第 3.5 节），与"下载任务"模型不统一，所以没有移植；注释掉而不是删掉 URL 模式，说明作者有意以后再做。
  - 这一点需要向维护者确认。

---

## 6. 对 3.x 的启示

### 6.1 可以沿用的部分

| 项 | 沿用方式 |
|---|---|
| 需求范围 | 房间列表、批量录制、清晰度和编码选择、按时长或按大小分段、按"主播名_房间号"建子目录，这些是用户已经用过的功能，应作为 3.x 的最小集合 |
| 接口选择 | 房间信息用 `getRoomBaseInfo`，取流用 `getRoomPlayInfo`。两者都是 `xlive/web-room/*` 下的 Web 端接口，符合 ADR-000。补齐 `platform=web` 等参数，按 Web 播放器的实际请求对齐【待验证】 |
| 取流时的请求头 | 带 Referer `https://www.bilibili.com/`、全局风控 Cookie（buvid3 / buvid4 / b_nut / bili_ticket / buvid_fp），登录后再加 SESSDATA（`request.py:44-81`） |
| 第一代的"优雅停止"经验 | 如果要把数据交给 FFmpeg 实时封装，停止时必须让 FFmpeg 正常收尾（1.x 用 stdin 写 `q`；3.x 可以关闭 pipe 的写端，等待 FFmpeg 写完尾部），不能直接杀进程 |
| 直播流的数据形态 | HTTP-FLV 是长连接、没有 Content-Length、不能 Range、不能续传，这一点必须在 Source 抽象中区别于点播 |

### 6.2 不应沿用的部分（1.x 的教训）

- 每 1 KB 加一次锁、在流中途切文件 → 3.x 应在 **FLV tag 层**解析，在关键帧处切段，每段重写 header 和 sequence header。
- 开播状态只取一次 → 3.x 要有轮询或监测器，录制中也要能区分"下播"和"断网"。
- 房间配置与录制会话混在一个 json 里，状态不一致 → 3.x 用 `tasks.db` 分别保存"房间订阅"和"录制会话 / 分段"（ADR-003 第 3 节）。
- 线程异常无人处理 → 3.x 统一用 `CancellationToken`，并按 ADR-006 输出错误事件。
- 没有限制并发数 → 直播任务要有独立的并发上限，不能占用点播下载的槽位。

### 6.3 风险

| 风险 | 说明 | 应对（建议） |
|---|---|---|
| 接口变化 | 1.x 两年内换过一次取流接口（`room/v1/Room/playUrl` → `xlive/web-room/v2/index/getRoomPlayInfo`）【事实】；`getRoomPlayInfo` 返回的流结构（stream / format / codec / url_info）以后可能继续变化【推断】 | 接口和字段登记进 `bili23-api` 的接口目录；为各种结构录制脱敏响应样例；Source 只依赖"解析后的流描述"，不直接读 JSON |
| 风控 | 监测多个房间时会频繁查询状态，可能触发 -352 / -412【推断】 | 批量接口一次查多个房间；轮询错峰并加随机抖动；412 时按 ADR-003 不立即重试，而是退避；全局请求预算与 #495 订阅共用 |
| 未登录时画质受限 | 【推断】Web 端未登录用户的可选清晰度和观看时长都受限制 | 界面提示用户登录；R4：只取当前账号在 Web 端能看的清晰度 |
| 流地址过期、CDN 切换 | 地址的 `extra` 中带过期时间【推断】；断线后必须重新调用 `getRoomPlayInfo` 取地址，不能重连旧 URL | Source 持有"地址解析器"回调，每次重连都重新解析；`url_info` 多条线路轮换，复用点播的 CDN 冷却机制 |
| 高画质只有 HLS-fMP4 | 【待验证】原画、HEVC、HDR、杜比等可能只以 `http_hls` + `fmp4` 形式提供，FLV 只有 AVC | Source 要同时支持"单条长连接（FLV）"和"轮询播放列表、拉取分片（HLS）"两种形态 |
| FLV 码流本身的问题 | 【推断】B 站 FLV 中途可能重发 sequence header、改变分辨率、时间戳跳变或回绕；HEVC-in-FLV 可能用的是非标准的 codec id 12，而不是 Enhanced FLV 的 FourCC【待验证】 | FLV tag 层修复：时间戳单调化；header 变化时强制切段；对 HEVC-FLV 用 FFmpeg 9.0.1 的 flv 解复用器做兼容性测试 |
| 长时间录制的稳定性 | 连续录制十几个小时：内存不能增长、句柄不能泄漏（1.x 已有泄漏）、时钟漂移、系统休眠导致连接中断、磁盘写满 | 有界通道加背压；专用写盘任务，定期 fsync；磁盘空间不足时优雅停止；录制期间阻止系统休眠（平台层能力）；做 24 小时浸泡测试 |
| 合规 | ADR-000：只录制 Web 端可以观看的直播；不接入 TV / App 端接口（例如 `xlive/app-room/*`、需要 appkey 签名的 `live-api` 路径），不内置非 Web 客户端密钥 | 只在接口目录中登记 `xlive/web-room/*` 等 Web 端点；在 CI 禁用清单中加入 App 端直播路径的关键字；付费直播、舰长专属等只在账号本身有权观看时才录（R3）；监测房间数量设上限，避免变成批量采集工具（R6 的精神）【推断】 |
| 弹幕录制的合规与签名 | 【待验证】`getDanmuInfo` 可能需要 wbi 签名；WebSocket 协议为 brotli 或 zlib 压缩的二进制帧 | 弹幕作为可选的第二个 Source；只用 Web 端的 token 获取流程 |

### 6.4 3.x Source 抽象需要为直播预留的能力

ADR-003 和 Plan 第 7 节规定：`bili23-download` 的 Source 分为"有限长度的 HTTP 源"和"直播流源"。P3 只预留 trait，不实现直播流源（Plan 风险表第 627 行）。下面的清单是 P3 设计 trait 时需要留出的扩展点，**不是实现要求**。

| # | 能力 | 说明 |
|---|---|---|
| L1 | **无限长流** | 长度未知（`None`），不能 Range，不能续传。进度模型改为"已录字节、已录时长、当前码率"，不显示百分比和预计剩余时间。状态机中的"暂停"在直播里等同于"停止当前会话"，恢复时开一个新分段，而不是续传 |
| L2 | **两种拉取形态** | ① 单条长连接字节流（HTTP-FLV）；② 轮询播放列表并拉取分片（HLS：按 `#EXT-X-TARGETDURATION` 刷新 m3u8，按序列号去重；fMP4 要先取 `EXT-X-MAP` 初始化段）。两种形态对上层都输出"有序的媒体数据块和元数据事件" |
| L3 | **地址重新解析** | Source 不持有固定 URL，而是持有一个"解析器"（room_id + qn + codec + 协议偏好 → 候选地址列表）。每次重连、遇到 403/404、地址过期时，都要重新解析 |
| L4 | **断线重连** | 区分三种情况：读停滞（复用 ADR-003 的读超时，但要单独配置一个"停滞判定"阈值）、连接错误、正常 EOF。EOF 后先查询开播状态：如果已下播，就结束会话；如果仍在直播，就重连。重连有指数退避和上限，CDN 线路轮换并冷却，重连次数写入会话记录 |
| L5 | **分段切换** | 切段条件：时长、大小、重连（默认每次重连开新段）、码流参数变化（分辨率或编码变化）。切点对齐关键帧；每段都是可独立播放的完整文件（重写 FLV header + metadata + sequence header；fMP4 每段带 init）。分段采用 `.part` → 原子重命名，并发出 `SegmentFinalized` 事件，后续处理按段进行。程序崩溃时最多丢失当前段 |
| L6 | **实时封装（可选）** | 数据块可以通过 `pipe` 送给 FFmpeg 实时封装成 MKV 或分片 MP4。也可以默认"先存原始流，每段结束后再转封装"（推荐，FFmpeg 崩溃不会影响录制）。如果用实时 pipe 模式，FFmpeg 看门狗不能沿用 2.x 的"300 秒无输出"规则，要改为基于输入进度的心跳 |
| L7 | **Sink 管道与背压** | Source → 有界通道 → [FLV/fMP4 解析与修复] → [分段器] → [写盘 Sink / pipe Sink]，写盘放在专用任务中。下游变慢时，必须有明确的策略（报警，或者丢弃并记录），不能无限占用内存 |
| L8 | **取消与收尾** | 接受 `CancellationToken`；停止时在有限时间内完成当前段的收尾（刷盘、写尾部、重命名），这是 ADR-003 退出协议的第 3、4 步 |
| L9 | **调度隔离** | 直播任务不受点播下载的令牌桶限速（限速低于码率会导致掉帧），不占用点播并发槽位，有单独的并发上限 |
| L10 | **持久化** | `tasks.db` 中分开保存"直播间订阅（配置）""录制会话（开始和结束时间、状态、结束原因、重连次数）""分段（路径、序号、起止时间、大小、是否已转封装）"三类记录。启动时扫描未完成的分段，补做收尾或转封装 |
| L11 | **事件** | 按 ADR-006 节流输出以下事件：`LiveStatusChanged`（开播 / 下播 / 轮播）、`RecordingProgress`（字节、时长、码率、段号）、`Reconnecting`、`SegmentFinalized`、`SessionEnded`（原因） |
| L12 | **与调度器和订阅（#495）的触发关系** | 抽象出一个共用的"监测器 → 触发器"：直播间监测器轮询开播状态，在"未开播 → 开播"时创建录制会话，下播时结束会话；#495 的 UP 主或番剧监测器在"发现新条目"时创建下载任务。两者共用：错峰调度、风控退避（请求失败不能当作"没有变化"，这一点 #495 中也明确提出）、全局请求预算、程序未运行期间的补检（直播无法补录，只能记录"错过"）。它们放在 P7 的持久调度器（daemon 形态）中，GUI 形态复用同一个调度器 |
| L13 | **附属 Source（弹幕）** | 同一个录制会话可以挂多个 Source（视频流 + 弹幕 WebSocket），共用会话时钟，便于按分段对齐弹幕时间轴（输出 XML 或 ASS）。1.x 没有这一能力 |
| L14 | **资源守卫** | 磁盘剩余空间阈值、单会话最长时长、录制期间阻止系统休眠的钩子（平台层） |

### 6.5 FFmpeg 构建（ffmpeg-build）是否够用

ffmpeg-build 当前的配置（`build.sh` 第 3–24 行，HEAD `e4f3d336`）【事实】：

- `--disable-everything --disable-network --disable-autodetect`
- 解复用器：`concat,ffmetadata,mov,mp4,flv,mp3,matroska,image2,ass`
- 复用器：`mp4,ipod,flv,mp3,flac,eac3,matroska`
- 解析器：`mjpeg,h264,hevc,av1,aac,flac,ac3,eac3`
- 比特流过滤器：只有 `h264_mp4toannexb`
- 协议：`file,concat,pipe`

各条直播处理路径的需求如下（【推断】，要在 P3 spike 中按命令逐项验证）：

| 处理路径 | 需要的组件 | 现有构建是否满足 |
|---|---|---|
| A. Rust 拉 HTTP-FLV → 写 `.flv` → 每段结束后转封装为 MP4 / MKV | demuxer `flv`；muxer `mp4` / `matroska`；parser `h264`、`hevc`、`aac`；protocol `file` | **满足**（FLV 中的 AAC 是 raw 格式，不需要 `aac_adtstoasc`） |
| B. Rust 拉 FLV → `pipe` 实时封装成分片 MP4 或 MKV | protocol `pipe`；demuxer `flv`；muxer `mp4`（`-movflags frag_keyframe+empty_moov`）或 `matroska` | **满足** |
| C. Rust 拉 HLS-fMP4（init + m4s）→ 拼接成分片 MP4 → 转封装 | demuxer `mov`；muxer `mp4` | **满足**（Rust 侧把 init 和分片按顺序拼接；不需要 `hls` 解复用器） |
| D. Rust 拉 HLS-TS（`.ts` 分片）→ 转封装为 MP4 | demuxer **`mpegts`**；bsf **`aac_adtstoasc`**（ADTS → ASC，mp4 muxer 自动插入它的前提是它已被编译进去） | **不满足**：缺 `mpegts` 解复用器和 `aac_adtstoasc` |
| E. 保留 `.ts` 原样或输出 TS | muxer **`mpegts`**；bsf `h264_mp4toannexb`（已有）、**`hevc_mp4toannexb`** | **不满足**（可选需求） |
| F. 用 FFmpeg 的 segment 复用器按时长切段 | muxer **`segment`**（或 `stream_segment`） | **不满足**。建议在 Rust 侧切段（L5），不新增 |
| G. 让 FFmpeg 自己拉流（第一代做法：`-i <m3u8/flv URL>`） | demuxer **`hls`**；protocol **`http,https,tcp,tls`**（HLS 加密还需要 `crypto`）；`--enable-network` 并接入 TLS 库（openssl / gnutls / schannel / securetransport，与 `--disable-autodetect` 冲突，要显式指定） | **不满足**，**不建议**：会绕开 reqwest 的代理、Cookie、风控和重连逻辑，让 FFmpeg 的网络栈与 core 的网络栈不一致，并增加体积和需要维护的 TLS 依赖 |
| H. 本地 m3u8 交给 FFmpeg 的 hls 解复用器读取 | demuxer **`hls`** + protocol `file`（还要处理 `allowed_extensions` 和协议白名单） | 不满足；与路线 C/D 相比没有优势，不建议 |
| I. HEVC-in-FLV（codec id 12）兼容性 | flv 解复用器是否识别 B 站的非标准 HEVC 码流 | 【待验证】：用 FFmpeg 9.0.1 的产物和真实样本测试；如果不识别，就在 Rust 侧重写成 Enhanced FLV，或改用路线 C |

**建议加入"FFmpeg 组件需求清单"的条目**（对应 ADR-005，在直播录制立项时再加入，不影响 3.0）：
- 必选：无。只做路线 A/B/C 时，现有构建就够用。
- 支持 HLS-TS 时必加：`--enable-demuxer=mpegts`、`--enable-bsf=aac_adtstoasc`。
- 可选：`--enable-muxer=mpegts` 与 `--enable-bsf=hevc_mp4toannexb`（输出 TS）；`--enable-bsf=extract_extradata`（码流中途参数变化时提取 extradata，【待验证】是否需要）。
- 不建议加：`hls` 解复用器、网络协议和 TLS 库、`segment` 复用器。

---

## 7. 待定与后续

1. 向维护者确认 2.x 移除直播录制的原因，以及以后的定位（第 5 节）。
2. P2 抓包：Web 播放器调用 `getRoomPlayInfo` 的完整参数；未登录和登录后可用的 qn、协议、格式组合；地址有效期；`getDanmuInfo` 是否需要 wbi 签名；短号换长号和批量开播状态接口是否属于 Web 端。
3. P3 spike：用 FFmpeg 9.0.1（ffmpeg-build）对真实 FLV（AVC / HEVC）和 fMP4 样本跑路线 A/B/C；验证关键帧切段后每段都能单独播放。
4. P7：直播监测器与 #495 订阅共用调度器，具体的接口设计放到调度器 ADR 中。

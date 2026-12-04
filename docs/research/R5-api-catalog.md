# R5 B 站接口目录初稿 + 合规禁用关键字清单初稿

| 项 | 内容 |
|---|---|
| 状态 | 初稿 v0.1，待评审；P2 回填了【待核实】项的结论（2026-11-30，见第 10 节） |
| 日期 | 2026-11-28 |
| 输入 | 2.x 仓库 `D:\Projects\Python\Bili23_Downloader_V2.2`，分支 `refactor/quality-baseline`，HEAD `492b87eb`（即 ADR-001 的冻结点）。只读静态阅读，**没有调用任何 B 站接口**。2026-12-04 起 3.x 的对照基准是 v2.22.0（`bef5a5ec`，2.x 的最后一个版本），`492b87eb..v2.22.0` 的改动见 porting-ledger 第 22～29 行；其中只有 #569 改动了接口的用法（文末"后续注记"），#525 的网页版稍后再看链接仍用 P16，没有新增接口 |
| 关联 | ADR-000（R1–R6、接口登记、CI 关键字门禁）、ADR-001（必须等价范围）、ADR-003（重试与风控不重试）、ADR-004（crate 划分）、ADR-006（用例与错误码）、设计草案 01（ParseSession）、Plan 第 4 节"B 站接口与风控" |
| 用途 | ① `bili23-api` 接口目录的起点（ADR-000 执行方式 1）；② CI 关键字门禁初始清单（ADR-000 执行方式 2、"后续任务"）；③ 真实接口冒烟的覆盖范围输入（Plan P2；原写"夜间"，2026-11-28 改为本机手动运行，见第 8.2 节注记） |

**约定**
- 【事实】：能在 2.x 代码中逐行核对的内容，都附 `文件:行号`。文件路径相对于 2.x 的 `src/`。
- 【推断】：根据代码结构、命名或公开资料做出的判断，没有经过实测。
- 【待核实】：需要实测或抓包才能确认，P2 录制响应时一并落实。
- 本文不抄录任何 Cookie、令牌或用户数据。2.x 中硬编码的公开常量（wbi 重排表、ticket 的 key_id 与 HMAC 密钥、dm_img 指纹串、ExClimbWuzhi 的 payload）只写位置，不抄录内容。

---

## 0. 结论速览

| 项 | 结论 |
|---|---|
| 对外 HTTP 接口总数 | **49 个**（按"域名 + 路径 + 方法"去重；同一端点被多处调用只算一个）。另有浏览器侧请求、本机回环请求若干，列在第 9 组"其他"中，不计入总数 |
| 分组统计 | 解析 24 · 取流 5 · CDN 与探测 4 · 附加内容 5 · 登录与账号 7 · 风控激活 3 · 更新检查 1 |
| B 站 / 第三方 | 48 个属于 B 站（含 `*.bilivideo.com` 等 CDN 与 `*.hdslb.com` 图床），1 个属于第三方（verhub 更新服务） |
| 必须等价（ADR-001） | 33 个"是"；15 个"仅参考"；1 个"不对照"（D04 和 L01 内部有一部分不属于必须等价，按主体计为"是"） |
| 合规（R1–R6） | **未发现违反 R1–R6 的接口，也未发现内置 appkey / appsec / access_key**（检索方式见 6.1）。有 6 个需要人工复核的点，见 6.2，其中最需要关注的是：会员购课程走 `h5` 路径（P06）、GenWebTicket 的 HMAC 密钥硬编码（R02，属于 Web 端公开常量，但会命中 CI 规则，需要白名单）、番剧取流的 `fnval=143312` 含有未公开的位（S02） |
| 与 ADR 的冲突（非合规问题） | 2.x 下载解析会对 `-412` / `-352` 重试一次（`util/download/downloader/parse_worker.py:27-32,304`），与 ADR-003"风控类错误不重试"相反。3.x 必须二选一，并在 porting-ledger 中登记为"有意差异" |
| 与 Plan 的口径差异 | Plan 第 4 节写的是"3 种取流接口"，代码中实际有 **5 种**（投稿、番剧、课堂、音频、会员购课程），见第 2 组 |

---

## 1. 全局请求特征（所有接口共用）

### 1.1 HTTP 客户端【事实】

| 客户端 | 位置 | 特征 | 用途 |
|---|---|---|---|
| 全局 API 客户端 | `util/network/request.py:275-300` | httpx；`follow_redirects=True`；transport `retries=3`（httpx 的 retries 只针对建立连接失败）；超时：连接 15 s、读写 5 s、等待连接 30 s（`:24-27`）；连接上限 48 / 24（`:32-33`） | 解析、登录、风控、附加内容、封面 |
| 代理测试临时客户端 | `util/network/request.py:400-411` | 只在代理测试时创建，带全局 Cookie 的快照 | 代理设置页的"测试" |
| CDN 探测客户端 | `util/network/download_url.py:41-85` | `retries=0`，各项超时 5 s，**不带 Cookie** | HEAD 或 Range 探测 |
| 下载会话 | `util/download/downloader/downloader.py:1493-1520` | `retries=5`；`Accept-Encoding: identity`；Referer 为稿件页 URL；连接上限等于下载线程数 | 分片下载 |
| 地区检测客户端 | `util/network/area.py:58-83` | `retries=0`，超时 5 s，不带 Cookie | zone 接口 |
| 更新检查客户端 | `util/misc/update.py:58-90` | 每次新建；**不带 B 站 Cookie** | verhub |

公共请求头（`util/network/request.py:448-466`）：`Referer: https://www.bilibili.com/`，以及 `User-Agent` 取 `config.user_agent`，其默认值是一个写死的桌面版 Edge 147 UA（`util/common/config.py:455`）。

### 1.2 全局 Cookie 组（下文简称 **G**）【事实】

`util/network/request.py:495-515` 生成，以 `.bilibili.com` 域写入全局 cookiejar（`:303-311`）：

- 设备与风控：`_uuid`、`b_lsid`、`b_nut`、`bili_ticket`、`bili_ticket_expires`、`buvid_fp`、`buvid3`、`buvid4`；
- 播放偏好：`CURRENT_FNVAL=4048`、`CURRENT_QUALITY=0`；
- 已登录时追加：`SESSDATA`、`bili_jct`、`DedeUserID`、`DedeUserID__ckMd5`（这 4 项用 SecretConfigItem 加密存储）。

【推断】由于 Cookie 域是 `.bilibili.com`，所以 `api.` / `www.` / `passport.` / `mall.bilibili.com` 都会带上 G；`b23.tv`、`*.hdslb.com`、`*.bilivideo.com`、verhub 则不会。

### 1.3 风控错误的判定与重试【事实】

- 判定：HTTP 412，或者 JSON 中 `code == -412`，都归为 RISK_CONTROL（`util/network/error.py:8-10,52-65`）。`-352` 没有单独分类。
- 重试矩阵：

| 位置 | 行为 | 与 ADR-003 的关系 |
|---|---|---|
| 下载解析 `parse_worker.py:27-32,304` | code ∈ {-352, -412, -500, -504, -509} 时，3 s 后重试 1 次 | **冲突** |
| 启动 nav `auth/user.py:20,125-131` | 网络层失败时按 5 / 15 / 45 s 退避重试。【推断】HTTP 412 会让 `raise_for_status` 抛出异常，从而走进这条重试路径；如果是 HTTP 200 + code=-412，则只弹提示、不重试 | 疑似冲突（HTTP 412 的情况） |
| 播放器信息 `parse/additional/worker.py:126-148` | 失败时降级（跳过字幕与章节），不重试（`28381ba5`，#488） | 一致 |
| 封面下载 `parse/additional/cover.py:16-22`、`download/cover/query_worker.py:99-110` | 遇到 `httpx.HTTPError`（包括 4xx）时最多试 3 次 | 图床请求，不算 API；3.x 建议只对连接错误重试 |
| 自动分页解析 `parse/parser/dynamic.py:59-91` | 页与页之间间隔 `auto_parse_interval`（默认 2 s）；链接列表每条间隔 0.5 s | — |
| wbi 密钥补取 `parse/parser/base.py:43-118` | 30 s 节流，加锁只发一个请求 | — |

### 1.4 列与缩写

- **鉴权**：无 / Cookie 可选（登录后结果更全）/ 登录必需 / 登录 + 已购。
- **签名**：wbi（`parse/parser/base.py:120-141`）/ HMAC（GenWebTicket）/ 无。
- **风控依赖**：G = 全局 Cookie 组；D = 请求中带 `dm_img_*` 浏览器指纹参数；E = 【推断】依赖经 ExClimbWuzhi 激活的 buvid3；R = 依赖 Referer 或 UA。2.x 对**所有** `.bilibili.com` 请求都带 G，下表的"风控依赖"一列只标出**额外**的依赖，以及推断出的敏感程度。
- **等价**：按 ADR-001 分为"是 / 仅参考 / 不对照"。
- **Web**：是 / 是（H5，待核实）/ 非 B 站。
- **3.x crate 与用例**：crate 取自 ADR-004；模块名（例如 `api::parser::video`）是【推断】的示意，以 P2 定稿为准；用例名取自 ADR-006 与设计草案 01。注意两份文档的用例命名不一致：ADR-006 用 `parse.add_urls`，草案 01 用 `parse.add_sources`。下文统一写 `parse.add_sources`，待 P1/P2 统一。

---

## 2. 接口目录

### 第 1 组：解析（24 个）

| ID | 域名 | 路径 | 方法 | 用途 | 调用位置 | 关键参数 | 鉴权 | 签名 | 风控依赖 | 使用的返回字段 | 3.x crate / 用例 | 等价 | Web |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| P01 | api.bilibili.com | `/x/web-interface/wbi/view` | GET | 投稿详情：分P、合集、互动标记、跳转 | `parse/parser/video.py:279`；`parse/parser/list.py:159`（播放页反查所属合集）；`download/task/reparse_worker.py:105`（二次解析）；`parse/additional/metadata.py:111`（补查合集条目的简介） | `bvid` 或 `aid` | Cookie 可选 | wbi | G | `data.{aid,bvid,cid,title,pic,desc,pubdate,duration,tid,owner{mid,name,face},pages[]{cid,page,part,duration,ctime},ugc_season{id,mid,title,sections[].episodes[]},rights.is_stein_gate,redirect_url,is_upower_exclusive}` | `api::parser::video`；`parse.add_sources`、`parse.resolve_nodes` | 是 | 是 |
| P02 | api.bilibili.com | `/x/stein/edgeinfo_v2` | GET | 互动视频：节点标题与选项 | `parse/parser/video.py:154` | `bvid, graph_version, edge_id`（graph_version 来自 D02） | Cookie 可选 | wbi | G | `data.{title,story_list[].title,edges.questions[]{type,choices[]{id,option,cid}}}` | `api::parser::interactive`；`parse.explore_interactive` | 是 | 是 |
| P03 | api.bilibili.com | `/pgc/review/user` | GET | md 号换 season_id | `parse/parser/bangumi.py:27` | `media_id` | 无 | 无 | G | `result.media.season_id` | `api::parser::bangumi`；`parse.add_sources` | 是 | 是 |
| P04 | api.bilibili.com | `/pgc/view/web/season` | GET | 番剧季信息 | `parse/parser/bangumi.py:57`；`download/task/reparse_worker.py:115` | `ep_id` 或 `season_id` | Cookie 可选（会员和地区状态只体现在 badge 中） | 无 | G | `result.{season_id,title,type,cover,evaluate,media_id,series.series_title,seasons[]{season_id,season_title},episodes[]{ep_id,aid,bvid,cid,title,show_title,badge,cover,pub_time,link},section[],up_info,actors,areas,styles,rating,publish}` | `api::parser::bangumi` | 是 | 是 |
| P05 | api.bilibili.com | `/pugv/view/web/season/v2` | GET | 课堂季信息 | `parse/parser/cheese.py:38`；`download/task/reparse_worker.py:125` | `ep_id` 或 `season_id` | Cookie 可选（付费内容需已购才能取流） | 无 | G | `data.{season_id,title,subtitle,cover,up_info,sections[].episodes[]{id,aid,cid,title,status,label,release_date,cover}}` | `api::parser::cheese` | 是 | 是 |
| P06 | mall.bilibili.com | `/mall-search-items/items/course/h5/detail` | POST（JSON） | 会员购商城课程详情 | `parse/parser/lesson.py:90`（基地址 `:12`） | body `{courseId, lessonId, itemId}` | **登录 + 已购**（`lesson.py:65` 检查登录） | 无 | G | `data.{itemsName,locationInfo,chapterList[]{chapterName,sectionList[]{sectionId,sectionName,sectionIndex,videoTime,couldPreview,hasWatchRight}}}` | `api::parser::lesson` | 是 | **是（H5，待核实）**，见 6.2 |
| P07 | www.bilibili.com | `/audio/music-service-c/web/song/info` | GET | 音频单曲 | `parse/parser/audio.py:47` | `sid` | 无 | 无 | G | `data.{title,author,cover,duration,passtime,statistic.sid}` | `api::parser::audio` | 是 | 是 |
| P08 | www.bilibili.com | `/audio/music-service-c/web/menu/info` | GET | 歌单标题 | `parse/parser/audio.py:61` | `sid` | 无 | 无 | G | `data.title` | 同上 | 是 | 是 |
| P09 | www.bilibili.com | `/audio/music-service-c/web/song/of-menu` | GET | 歌单曲目 | `parse/parser/audio.py:77` | `sid, pn=1, ps=100`（2.x 只取前 100 首；草案 01 计划改为分页取全） | 无 | 无 | G | `data.data[]`（字段同 P07） | 同上 | 是 | 是 |
| P10 | api.bilibili.com | `/x/v3/fav/resource/list` | GET | 收藏夹内容；收藏夹没有封面时取第一条的封面 | `parse/parser/favlist.py:53`；`download/cover/query_worker.py:247`（`ps=1`） | `media_id, pn, ps=40, keyword, order=mtime, type=0, tid=0, platform=web, web_location=333.1387` | Cookie 可选（私密收藏夹只有本人登录后才能访问） | 无 | G | `data.info{title,media_count,upper{mid,name}}`、`data.medias[]{id,bvid,title,cover,intro,pubtime,fav_time,upper,ogv,type}` | `api::parser::favlist`；`parse.load_page`、`cover.thumbnail` | 是 | 是 |
| P11 | api.bilibili.com | `/x/v3/fav/folder/created/list-all` | GET | 本人创建的收藏夹列表（侧栏弹出列表） | `parse/parser/favorite.py:38` | `up_mid=本人 uid` | 登录必需（依赖 `runtime.auth.uid`） | 无 | G | `data.list[]{id,title,mid,media_count}` | `api::parser::favorite`；新用例 `account.favorites`（待定） | 仅参考 | 是 |
| P12 | api.bilibili.com | `/x/v3/fav/folder/collected/list` | GET | 本人订阅的合集 | `parse/parser/favorite.py:55` | `pn=1, ps=50, up_mid, platform=web, web_location` | 登录必需 | 无 | G | `data.list[]{id,title,mid,media_count,cover}` | 同上 | 仅参考 | 是 |
| P13 | api.bilibili.com | `/x/space/bangumi/follow/list` | GET | 本人追番追剧 | `parse/parser/favorite.py:74` | `vmid, type, pn, ps=24, playform=web`（参数名原文就是这么拼的，`:69`），`follow_status, web_location` | 登录必需 | wbi | G | `data.total`、`data.list[]{title,season_id,season_type_name,areas[].name,new_ep.index_show,progress,evaluate,cover}` | 同上 | 仅参考 | 是 |
| P14 | api.bilibili.com | `/x/v3/fav/folder/info` | GET | 收藏夹封面 | 地址在 `gui/component/entry_list/model.py:14`，由 `download/cover/query_worker.py:200-205` 发出 | `media_id=fid`（`gui/component/view_model/model_base.py:48-52`） | 登录必需（本人收藏夹） | 无 | G | `data.cover` | `cover.thumbnail` | 仅参考 | 是 |
| P15 | api.bilibili.com | `/x/web-interface/history/search` | GET | 历史记录 | `parse/parser/history.py:46` | `pn, keyword, business=archive, add_time_*, arc_*_duration, device_type=0, web_location=333.1391` | 登录必需（`history.py:21`） | 无 | G | `data.page.total`、`data.list[]{title,cover,badge,duration,view_at,uri,show_title,history{bvid,cid,epid,business}}` | `api::parser::history` | 是 | 是 |
| P16 | api.bilibili.com | `/x/v2/history/toview/web` | GET | 稍后再看 | `parse/parser/watch_later.py:44` | `pn, ps=20, viewed=0, key`（关键词参数名是 key），`asc, need_split, web_location=333.881` | 登录必需（`watch_later.py:20`） | wbi | G | `data.count`、`data.list[]{aid,bvid,cid,title,pic,pubdate,add_at,bangumi{ep_id},pgc_label}` | `api::parser::watch_later` | 是 | 是 |
| P17 | api.bilibili.com | `/x/series/series` | GET | 系列 meta；同时用作 sid 是否为系列的探针 | `parse/parser/list.py:179`（探针）、`:242` | `series_id, web_location=333.1387` | 无 | 无 | G | `data.meta`；`code≠0` 判为"不是系列"（`list.py:184-185`） | `api::parser::list` | 是 | 是 |
| P18 | api.bilibili.com | `/x/polymer/web-space/seasons_archives_list` | GET | 合集稿件列表 | `parse/parser/list.py:201` | `mid, season_id, sort_reverse=false, page_size=30, page_num, web_location` | 无 | 无 | G | `data.meta`、`data.archives[]{aid,bvid,title,pic,pubdate}`、`data.page.total` | 同上 | 是 | 是 |
| P19 | api.bilibili.com | `/x/series/archives` | GET | 系列稿件列表 | `parse/parser/list.py:224` | `mid, current_mid=0, series_id, only_normal=true, sort=desc, ps=30, pn, web_location` | 无 | 无 | G | `data.archives[]`、`data.page.total` | 同上 | 是 | 是 |
| P20 | api.bilibili.com | `/x/web-interface/popular/series/one` | GET | 每周必看 | `parse/parser/popular.py:31` | `number, web_location=333.934` | 无 | wbi | G | `data.config`、`data.list[]{aid,bvid,cid,title,pic,pubdate}` | `api::parser::popular` | 是 | 是 |
| P21 | api.bilibili.com | `/x/space/wbi/arc/search` | GET | UP 主投稿列表 | `parse/parser/space.py:63` | `mid, pn, ps=40, order=pubdate, keyword, tid=0, index=0, order_avoided=true, platform=web, web_location=333.1387`，以及 `dm_img_list / dm_img_str / dm_cover_img_str / dm_img_inter`（见 `space.py:56-60`） | 无 | wbi | G + D + E；【推断】是所有接口中最容易返回 -352 的一个 | `data.list.vlist[]{aid,bvid,title,pic,created,is_charging_arc,is_union_video,is_lesson_video,season_id}`、`data.page.count` | `api::parser::space` | 是 | 是 |
| P22 | api.bilibili.com | `/x/web-interface/card` | GET | UP 主用户名（进程内缓存，`space.py:11-12,72-89`） | `parse/parser/space.py:80` | `mid` | 无 | 无 | G | `data.card.name` | 同上 | 是 | 是 |
| P23 | b23.tv / bili2233.cn | 任意（短链） | GET（跟随重定向） | 短链展开 | `parse/parser/b23.py:11`（匹配规则在 `util/common/data/url_pattern.py:20`） | — | 无 | 无 | 无 | 最终 URL。与原 URL 相同时判为短链失效（`b23.py:13-14`） | `api::parser::b23`；`parse.add_sources`（添加时就解析出最终链接） | 是 | 是 |
| P24 | www.bilibili.com | `/festival/*`（HTML 页面） | GET | 活动页，从中提取 BV 号 | `parse/parser/festival.py:22` | — | 无 | 无 | G | HTML 中 `window.__INITIAL_STATE__.videoInfo.bvid`（正则在 `festival.py:26`） | `api::parser::festival` | 是 | 是 |

> 13 类链接与 19 条 URL 模式的对应关系见 `util/common/data/url_pattern.py:4-24`（live 一条已被注释）。`bili23://watch_later` 和 `bili23://history` 是程序内部的伪链接，不会发出请求。

### 第 2 组：取流（5 个）

| ID | 域名 | 路径 | 方法 | 用途 | 调用位置 | 关键参数 | 鉴权 | 签名 | 风控依赖 | 使用的返回字段 | 3.x crate / 用例 | 等价 | Web |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| S01 | api.bilibili.com | `/x/player/wbi/playurl` | GET | 投稿取流 | 构造函数在 `parse/parser/base.py:31,143-155`；调用方：`download/downloader/parse_worker.py:171`（下载）、`parse/preview/previewer.py:167`（预览）、`parse/quality.py:68`（按需补取缺失的画质档） | `bvid, cid, qn`（选"自动"时用 127），`fnver=0, fnval=4048, fourk=1` | Cookie 可选（高画质和大会员画质由服务端按登录态判定） | wbi | G，以及 Cookie `CURRENT_FNVAL=4048`（`network/request.py:505`） | `data.dash.video[]{id,codecid,baseUrl/base_url,backupUrl/backup_url,bandwidth,frame_rate}`、`dash.audio[]`、`dash.dolby.audio[]`、`dash.flac.audio`、`support_formats[]{quality,codecs}`、`accept_quality`、`durl[]{url,backup_url,size,length}`、`format`、`timelength` | `api::playurl::ugc`；`task.create`、预览 | 是 | 是 |
| S02 | api.bilibili.com | `/pgc/player/web/playurl` | GET | 番剧取流 | `parse_worker.py:194`；`previewer.py:181` | `bvid, cid, qn`（预览时固定为 80），`fnver=0, fnval=143312, fourk=1` | Cookie（大会员内容、地区限制由服务端判定） | 无 | G | `result.{dash…,durl…,accept_quality,support_formats,format}` | `api::playurl::pgc` | 是 | 是。【推断】Web 播放页现在可能已改用 `/pgc/player/web/v2/playurl`，2.x 仍用旧路径，待核实 |
| S03 | api.bilibili.com | `/pugv/player/web/playurl` | GET | 课堂取流 | `parse_worker.py:214`；`previewer.py:196` | `avid, cid, qn, fnver=0, fnval=16, fourk=1, ep_id` | 登录 + 已购（付费课） | 无 | G | `data.{dash…,durl…}` | `api::playurl::pugv` | 是 | 是 |
| S04 | www.bilibili.com | `/audio/music-service-c/web/url` | GET | 音频取流 | `parse_worker.py:245`；`previewer.py:217` | `sid, privilege=2, quality=2` | 无 | 无 | G | `data.cdns[]`（下载侧强制把 format 设为 m4a，`parse_worker.py:252`） | `api::playurl::audio` | 是 | 是 |
| S05 | mall.bilibili.com | `/mall-search-items/items/course/section/play/detail` | POST（JSON） | 会员购课程小节的 mp4 直链 | 常量在 `parse/parser/lesson.py:15`；调用方 `parse_worker.py:231`、`previewer.py:208` | body `{courseId, lessonId, itemId, sectionId}` | 登录 + 已购 | 无 | G | `data.{videoUrl,videoTime}`，再包装成 durl 结构（`lesson.py:28-51`） | `api::playurl::lesson` | 是 | 是（会员购网页接口，待核实） |

补充【事实】：
- 预览面板获取 mp4 大小时，会把上一次请求的 query_url 中的 `qn` 替换后**再请求一次**（`parse/preview/worker.py:91,112-117`）。目标仍是 S01–S03，不算新接口。
- fnval 的取值：投稿 4048，番剧 143312，课堂 16。按公开资料的位定义，4048 = 16（DASH）| 64（HDR）| 128（4K）| 256（杜比音频）| 512（杜比视界）| 1024（8K）| 2048（AV1）。143312 = 4048 + 8192 + 131072，**多出的两位在公开资料中没有说明【待核实】**。
- 2.x 遇到 DRM 稿件直接拒绝（`parse/preview/previewer.py:107-109`），这是 R3 的现成证据。

### 第 3 组：CDN 与探测（4 个）

| ID | 域名 | 路径 | 方法 | 用途 | 调用位置 | 关键参数 | 鉴权 | 签名 | 风控依赖 | 使用的返回字段 | 3.x crate / 用例 | 等价 | Web |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| C01 | `upos-*.bilivideo.com`、`*.akamaized.net` 等（以 playurl 返回的地址为准，也包括替换主机名后的镜像） | 由 playurl 下发 | HEAD | 探测文件大小和可用性 | `util/network/download_url.py:256-268` | Referer `https://www.bilibili.com/`、UA；并发 4、超时 5 s（`:15-16`） | 无（不带 Cookie） | URL 自带的签名参数由服务端下发，本地不计算 | R | `Content-Type`、`Content-Range`、`Content-Length` | `bili23-download::cdn`（Plan/ADR-004 把 CDN 归入 download）；在 `task.create` 内部调用 | 仅参考（下载器内部行为） | 是（与 Web 播放器同一套 CDN） |
| C02 | 同上 | 同上 | GET `Range: bytes=0-0` | HEAD 返回 405 或拿不到大小时的回退探测 | `download_url.py:271-278` | 同上 | 无 | 同上 | R | 同上 | 同上 | 仅参考 | 是 |
| C03 | 同上 | 同上 | GET `Range` | 分片下载 | `util/download/downloader/downloader.py:358-374` | `Range`、`Referer=稿件页 URL`、UA、`Accept-Encoding: identity` | 会话 cookiejar 以 `.bilibili.com` 域写入（`:1517-1520`）。【推断】按 Cookie 的域匹配规则，不会发给 bilivideo.com 主机 | 同上 | R | 206、`Content-Range`、`ETag`（如果是 md5 就用来校验，`:297-315`） | `bili23-download` | 仅参考 | 是 |
| C04 | api.bilibili.com | `/x/web-interface/zone` | GET | 判断出口地区，决定用哪一套 CDN 候选列表；代理设置页的测试按钮 | `util/network/area.py:13,75`；`gui/dialog/setting/proxy.py:83` | — | 无 | 无 | 有频率风控（注释记录密集请求会返回 412，`area.py:54-56`） | `data.country_code`（86 / 852 / 853 / 886 归为 CN，`area.py:23`）；代理测试另外用到 `data.{addr,country,province,city,isp}` | `api::area` + `bili23-download`；`system.doctor`（代理测试） | 仅参考 | 是 |

CDN 相关的写死常量【事实】：国内与海外镜像主机列表在 `util/common/config.py:255-308`；过滤黑名单（mcdn、pcdn、mirror14b，以及两个 P2P 域名）在 `util/network/cdn.py:127-145`；会员购课程的存储桶跳过主机替换，见 `cdn.py:158-161,172`。

### 第 4 组：附加内容（5 个）

| ID | 域名 | 路径 | 方法 | 用途 | 调用位置 | 关键参数 | 鉴权 | 签名 | 风控依赖 | 使用的返回字段 | 3.x crate / 用例 | 等价 | Web |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| D01 | api.bilibili.com | `/x/v2/dm/wbi/web/seg.so` | GET | 弹幕分段（protobuf） | `parse/additional/danmaku.py:111` | `type=1, oid=cid, segment_index`（按时长每 360 s 一段，`:95`） | Cookie 可选 | wbi | G | 二进制 `DmSegMobileReply.elems[]`（`util/misc/dm_pb2.py`），过滤掉没有 stime 或 text 的条目 | `api::danmaku`（取数据）+ `bili23-media::danmaku`（XML / ASS / JSON） | 是（弹幕 XML 与 JSON） | 是 |
| D02 | api.bilibili.com | `/x/player/wbi/v2` | GET | 播放器信息：字幕列表、章节 view_points；互动视频的 graph_version | `parse/additional/player.py:26`；`parse/parser/video.py:83` | `cid`，`bvid` 或 `aid`，`dm_img_*`（`player.py:13-17`、`video.py:76-80`）；互动视频还带 `isGaiaAvoided=false, web_location=1315873` | Cookie。【事实·P2】字幕列表要登录后才有数据：两个带字幕的样例在未登录时返回空列表，登录后分别返回 12 种和 1 种（AI 字幕）（`fixtures/api/*/api.bilibili.com__x__player__wbi__v2/`） | wbi | G + D | `data.subtitle.subtitles[]{lan,lan_doc,subtitle_url}`、`data.view_points[]{from,to,content}`、`data.interaction.graph_version` | `api::player`；字幕与章节在 `bili23-media` 中处理；`parse.explore_interactive` | 是（字幕、章节） | 是 |
| D03 | `aisubtitle.hdslb.com` 等（由 `subtitle_url` 下发，协议相对地址） | 由接口下发 | GET | 字幕 JSON | `parse/additional/subtitles.py:179,194` | — | 无。【推断】URL 自带鉴权 | 无 | — | 字幕 JSON 正文 | `api::player` + `bili23-media::subtitle` | 是 | 是 |
| D04 | `i0.hdslb.com` 等 BFS 图床 | `/bfs/...` | GET | 图片：封面文件（URL 加 `@.{jpg,png,webp}` 后缀让服务端转码）、番剧海报、列表缩略图、封面查看器、用户头像 | `parse/additional/cover.py:30-32`；`parse/additional/metadata.py:90`；`download/cover/query_worker.py:155`；`gui/dialog/misc/view_cover.py:55`；`auth/user.py:137` | `@.{suffix}` 转码后缀 | 无 | 无 | R | 字节流 | 封面附件：`bili23-media`；缩略图：`cover.thumbnail`（cache.db） | 封面附件属于"FFmpeg 产物流信息"，为"是"；缩略图与头像"不对照" | 是 |
| D05 | api.bilibili.com | `/x/web-interface/view/detail/tag` | GET | 视频标签，用于 NFO 和元数据 | `parse/additional/metadata.py:96` | `bvid` | 无 | 无 | G | `data[].tag_name` | `api::meta`；`bili23-library::MetadataProvider` | 仅参考（NFO 结构只作参考） | 是 |

> 元数据中的简介补查复用 P01，不另计。

### 第 5 组：登录与账号（7 个）

| ID | 域名 | 路径 | 方法 | 用途 | 调用位置 | 关键参数 | 鉴权 | 签名 | 风控依赖 | 使用的返回字段 | 3.x crate / 用例 | 等价 | Web |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| L01 | api.bilibili.com | `/x/web-interface/nav` | GET | 登录态与用户信息；**wbi 密钥唯一的来源** | `auth/user.py:46`（启动、登录成功后、手动刷新）；`auth/cookie_login.py:95`（校验导入的 Cookie）；`parse/parser/base.py:33,104`（补取密钥） | — | Cookie | 无 | G；有限流（注释，`base.py:43-46`、`user.py:17-20`） | `data.{isLogin,uname,mid,face,wbi_img.img_url,wbi_img.sub_url}`。密钥取 URL 的文件名部分，**不落盘**（`auth/base.py:12-40`） | `api::auth` + `api::wbi`；`login.status`、`login.cookie.import` | 是（wbi 密钥的提取）；账号信息部分仅参考 | 是 |
| L02 | passport.bilibili.com | `/x/passport-login/web/qrcode/generate` | GET | 生成登录二维码 | `auth/qrcode.py:89` | `source=main-fe-header, go_url, web_location=333.1007` | 无 | 无 | G | `data.{url,qrcode_key}` | `api::auth::qr`；`login.qr.start` | 仅参考 | 是 |
| L03 | passport.bilibili.com | `/x/passport-login/web/qrcode/poll` | GET | 轮询扫码状态（每 1 s，`qrcode.py:145`） | `auth/qrcode.py:116` | `qrcode_key` | 无 | 无 | G | `data.code`；扫码成功时从 Set-Cookie 取 SESSDATA / bili_jct / DedeUserID / DedeUserID__ckMd5（`auth/base.py:68` 的 `update_cookies`） | 同上 | 仅参考 | 是 |
| L04 | passport.bilibili.com | `/x/passport-login/captcha` | GET | 获取极验参数 | `auth/captcha.py:58` | `source=main-fe-header, t=`（写死的常量） | 无 | 无 | G | `data.token`、`data.geetest.{gt,challenge}` | `api::auth::sms`；ADR-006 约定 geetest 由前端完成 | 仅参考 | 是 |
| L05 | passport.bilibili.com | `/x/passport-login/web/sms/send` | POST（参数放在 query 中） | 发送短信验证码 | `auth/sms.py:59` | `cid, tel, source, token, challenge, validate, seccode` | 无 | 无 | G + 极验 | `data.captcha_key` | `login.sms.send` | 仅参考 | 是 |
| L06 | passport.bilibili.com | `/x/passport-login/web/login/sms` | POST（参数放在 query 中） | 短信登录 | `auth/sms.py:94` | `cid, tel, code, source, captcha_key, go_url` | 无 | 无 | G | Set-Cookie 中的登录凭据 | `login.sms.verify` | 仅参考 | 是 |
| L07 | passport.bilibili.com | `/login/exit/v2` | POST（参数放在 query 中） | 退出登录 | `auth/user.py:156` | `biliCSRF=bili_jct` | 登录必需 | 无 | G | 不检查返回 code，本地直接清空凭据（`user.py:165-172`） | `login.logout` | 仅参考 | 是 |

补充【事实】：2.x **没有实现** Web 端的 Cookie 刷新流程（代码中搜不到 refresh_token / refresh_csrf），登录过期只靠 nav 的 `isLogin` 来发现（`user.py:101-120`）。3.x 如果要补，需要新登记接口。

### 第 6 组：风控激活（3 个，另附本地算法）

| ID | 域名 | 路径 | 方法 | 用途 | 调用位置 | 关键参数 | 鉴权 | 签名 | 风控依赖 | 使用的返回字段 | 3.x crate / 用例 | 等价 | Web |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| R01 | api.bilibili.com | `/x/frontend/finger/spi` | GET | 获取 buvid3 / buvid4 | `auth/cookie.py:32` | — | 无 | 无 | — | `data.b_3`、`data.b_4`；有效期到次日（`cookie.py:48`）。成功后在本地生成 `_uuid / b_lsid / b_nut / buvid_fp`，再调用一次 ExClimbWuzhi（`:50-57`） | `api::risk`；启动时的 `RiskBootstrap`（待定） | 是（风控参数生成） | 是 |
| R02 | api.bilibili.com | `/bapis/bilibili.api.ticket.v1.Ticket/GenWebTicket` | POST（参数放在 query 中） | 获取 bili_ticket | `auth/cookie.py:163` | `key_id`（**见 `cookie.py:166`**），`hexsign = HMAC-SHA256(密钥见 cookie.py:167, "ts{秒级时间戳}")`（`:239-245`），`context[ts]`，`csrf=bili_jct`（未登录时为空串） | 无或 Cookie | **HMAC** | — | `data.ticket`；2.x 把有效期写死为 3 天（`cookie.py:183,247-248`），没有读取响应中的 TTL（【事实·P2】响应中有 `created_at` 与 `ttl`（录制中为 259200 秒），还附带 `nav.img` / `nav.sub`；3.x 按 `created_at + ttl` 计算有效期，并把附带的密钥作为 nav 之外的兜底） | `api::risk` | 是 | 是（名称就是 GenWebTicket）。注意路径带 `bapis` 和 protobuf 风格的服务名，容易被 CI 误报，见 7.3 |
| R03 | api.bilibili.com | `/x/internal/gaia-gateway/ExClimbWuzhi` | POST（JSON 字符串） | 激活 buvid3 | `auth/cookie.py:215-222` | body `{"payload": <JSON 字符串>}`，内容由 `util/common/data/exclimbwuzhi.py` 生成。其中动态字段只有毫秒时间戳（`:7`）、UA（`:20`）、`_uuid`（`:243`），其余全部写死：屏幕尺寸（`:13`）、WebGL 参数（`:114-178`）、GPU 字符串（`:180`）、字体列表、首页 AB 配置（`:241`） | Cookie（激活的就是 buvid3） | 无 | — | 只检查 `code == 0` | `api::risk` | 是（payload 生成） | 是 |

本地算法（不发请求，但属于"必须等价"的风控参数生成）【事实】：

| 算法 | 位置 | 说明 |
|---|---|---|
| wbi 签名 | `parse/parser/base.py:24-29`（重排表，不抄录），`:120-141` | 两个密钥拼接后按重排表取前 32 位作为 mixin key；参数加上 `wts` 后按键排序，过滤 `!'()*` 字符，做 urlencode，再 md5 得到 `w_rid` |
| buvid_fp | `auth/cookie.py:63-157` | 对 **UA 字符串**做 murmur3_x64_128，seed 为 31。【推断】真实 Web 端会用更多指纹项来计算，2.x 是简化版 |
| `_uuid` / `b_lsid` / `b_nut` | `auth/cookie.py:191-211` | 随机数加时间戳 |
| `dm_img_*` 指纹参数 | `parse/parser/video.py:76-80`、`parse/parser/space.py:56-60`、`parse/additional/player.py:13-17` | 写死的 WebGL 字符串 base64，以及鼠标轨迹 JSON |
| av 号转 BV 号 | `parse/parser/video.py:220-233` | 公开算法，常量写在函数内 |
| 启动顺序 | `main.py:623-624` → `auth/cookie.py:22-26` | 先 spi（buvid 在有效期内则跳过）和 ticket，**再无条件调用 ExClimbWuzhi**。首次启动时这一次调用早于 buvid3 到手，buvid3 到手后又会再调一次（`:57`）。【推断】第一次调用很可能是无效的 |

### 第 7 组：更新检查（1 个）

| ID | 域名 | 路径 | 方法 | 用途 | 调用位置 | 关键参数 | 鉴权 | 签名 | 风控依赖 | 使用的返回字段 | 3.x crate / 用例 | 等价 | Web |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| U01 | verhub.hanloth.cn | `/api/v1/public/{projectKey}/versions/check-update` | POST（JSON） | 检查更新 | `util/misc/update.py:14-15,117`；SDK `verhub_sdk/public_api.py:142-157`（verhub-sdk 0.2.10，本地 `.venv` 中） | `current_version, current_comparable_version, include_preview, locale` | 无 | 无 | 不带 B 站 Cookie（`update.py:58-90`） | `should_update`、`required`、`latest_version{version,content,download_url}` | crate 待定（ADR-004 没有覆盖到；建议放在 `bili23-app` 的 `system.*` 后面，用独立的 HTTP 客户端） | 不对照 | 非 B 站 |

补充：SDK 的事件采集模块默认 `enabled=True`。2.x 只传了 `persistence="none"`（`update.py:87`），而全项目没有调用过 `track()`。【推断】依据 SDK 源码 `_analytics.py:495-507`（只有调用 track 时才会入队），2.x 不会上报任何事件。3.x 如果继续使用 verhub，建议显式关闭采集，并在合规声明中写明。

### 第 8 组：其他（不计入总数）

| 类别 | 目标 | 位置 | 说明 |
|---|---|---|---|
| 在系统浏览器中打开页面 | `space.bilibili.com/{uid}` 及其 favlist / bangumi 页、解析条目的 URL、文档站 `bili23.scott-sloan.cn`、GitHub、更新下载地址 | `gui/component/profile.py:84-86`、`gui/component/widget/flyout.py:309-314`、`gui/component/parse_list/tree_view.py:667`、`gui/dialog/main_window/about.py:93-99`、`gui/dialog/update.py:99` 等 | 不经过程序的 HTTP 客户端 |
| 浏览器侧的极验 | `api.geetest.com`、`static.geetest.com`、`dn-staticdown.qbox.me`、`monitor.geetest.com` | `res/html/captcha.html:185-195,401` | 由系统浏览器加载 |
| 本机回环 | `http://localhost:2333/geetest/captcha/{init,callback}` | `res/html/captcha.html:567,601`；`auth/server.py:22,45` | 极验结果回传 |
| 本机回环 | `http://127.0.0.1:{port}/mcp` | `util/mcp/stdio_bridge.py:267,311` | MCP，默认关闭 |

---

## 3. 按 ADR-001"必须等价"范围的覆盖情况

| ADR-001 必须等价项 | 对应接口 / 算法 | 黄金样例建议 |
|---|---|---|
| 13 类链接的解析结果 | P01–P10、P15–P24，以及 D02（互动视频的 graph_version） | 每类至少 1 份脱敏响应；合集、多P、番剧多季、互动视频各录 1 份 |
| 取流参数与可用流列表 | S01–S05（重点核对 fnval、qn 和"自动=127"的规则，以及 support_formats 补档） | 录一份含 4K / HDR / DV / AV1 / 杜比 / 无损的样例 |
| wbi 签名 | `base.py:120-141` | 固定 img/sub key、wts 和参数，比对 w_rid。2.x 已有 `test/test_wbi_signature.py` |
| 风控参数生成 | R01–R03 的 payload，以及 buvid_fp、_uuid、b_lsid、ticket hexsign | 固定随机种子和时间后比对；buvid_fp 用固定 UA 比对 |
| 弹幕 XML / JSON | D01 | 录 1 份 seg.so 二进制 |
| 字幕各格式 | D02 + D03 | 录 1 份字幕 JSON |
| FFmpeg 产物（章节、封面附件） | D02 的 view_points、D04 的封面 | — |

"仅参考"：P11–P14（账号侧列表）、C01–C04、D05、L01 的账号信息部分、L02–L07。"不对照"：U01、缩略图与头像。

---

## 4. Web 端判定依据

| 依据 | 覆盖的接口 |
|---|---|
| 路径中带 `web` / `wbi` / `web-interface` / `web-space`，或者参数中带 `platform=web` / `web_location` | P01、P02、P04、P05、P10–P21、S01–S03、D01、D02、D05、L02、L03、L05、L06 |
| Web 页面本身（www.bilibili.com 下的 HTML 或 Web 子服务） | P07–P09、P24、S04 |
| Web 登录体系（passport，`source=main-fe-header`） | L04、L07 |
| Web 风控链路（名称带 Web，或是 Web 首页 JS 会调用的接口） | R01–R03、L01、C04、P03、P22 |
| 短链与 CDN（Web 分享链接、Web 播放器所用 CDN） | P23、C01–C03、D03、D04 |
| **待核实** | P06（会员购 `h5` 路径）、S05（会员购播放详情）、S02（番剧可能已迁到 v2 路径） |

---

## 5. 3.x 接口登记建议（供 `bili23-api` 接口目录使用）

- 每个端点登记一条。字段建议包括：`id`（沿用本文的 P01 / S01 等编号）、`host`、`path`、`method`、`purpose`、`auth`、`signing`、`risk_deps`、`web_evidence`（Web 端依据，必填）、`equivalence`、`source_2x`、`fixture`（录制响应的路径）。
- xtask 检查两件事：代码中出现的 host + path 字面量必须全部在目录中登记过；目录中的每一条都必须有 fixture（ADR-000"验证方式"）。
- 2.x 的 URL 有一部分是在调用处直接拼接的，例如 `api_url` 由 GUI 注入（P14）。3.x 要求**端点常量只能定义在 `bili23-api` 的一个模块中**，否则 xtask 比对不出来。

---

## 6. 合规检查（R1–R6）

### 6.1 检索方式与结论【事实】

- 在 `src/`、`scripts/`、`test/`、`launcher/` 下，对 `.py / .html / .js / .json` 文件做不区分大小写的检索，关键字包括 `appkey|app_key|appsec|app_sec|access_key|access_token|mobi_app|biliapi|app\.bilibili|passport-tv|tv_login|android|platform=(ios|android)|ott-|"build"|\bsign\b|x-bili|bilibili\.tv|biliintl`，**没有命中任何 B 站非 Web 端的内容**。命中的只有误报，详见 7.3：`bili23.scott-sloan.cn` 命中了 `ott-`，MCP 文案中的 "sign in" 命中了 `\bsign\b`。
- 补充检索 `delogo|removelogo|watermark|水印|widevine|drm|roaming`：只命中了"DRM 内容不可下载"的提示文案和拒绝逻辑（`util/common/translator.py:412`、`parse/preview/previewer.py:107-109`），以及 Windows 路径 `AppData/Roaming`（`util/mcp/stdio_bridge.py:108`）。都不是越线功能。
- 全部 48 个 B 站接口的域名只有这几类：`api.bilibili.com`、`www.bilibili.com`、`passport.bilibili.com`、`mall.bilibili.com`、`b23.tv`、`bili2233.cn`、`*.bilivideo.com` 等 CDN、`*.hdslb.com`。

**结论**：2.x 在 `492b87eb` 上**没有发现违反 R1–R6 的接口**。这是静态检索得出的结论，不构成穷尽证明；通过 `follow_redirects` 跳转到的目标，以及 playurl 下发的 CDN 地址，都无法静态枚举。

| 红线 | 2.x 现状 |
|---|---|
| R1 TV 端 | 没有 TV 域名、TV 登录或 TV 取流 |
| R2 去水印 | 没有画面处理滤镜，也没有换接口获取无水印流 |
| R3 付费、地区、DRM | 付费和会员内容完全由服务端按登录态判定；没有 area 参数，没有解锁代理；DRM 稿件直接拒绝 |
| R4 只用 Web 端可播放的内容 | 取流只用 Web 的 playurl。S02 的 fnval 待核实，见 6.2 |
| R5 不内置非 Web 密钥 | 没有 appkey 或 appsec。唯一的签名密钥是 Web ticket 的 HMAC 密钥，属于 Web 端常量 |
| R6 他人非公开数据 | 他人数据只访问公开内容：投稿（P21）、公开收藏夹（P10，私密收藏夹服务端会拒绝）、合集与系列（P17–P19）、名片（P22）。私有列表（P11–P16）一律使用本人 uid 或本人登录态 |

### 6.2 需要人工复核的点（重点）

| # | 位置 | 现象 | 判断 | 建议 |
|---|---|---|---|---|
| 1 | P06 `mall.bilibili.com/.../items/course/h5/detail` | 路径中带 `h5`，即移动网页 | 【推断】H5 是在浏览器中访问的网页接口，不需要 appkey，也不需要 App 签名，不属于"App 端"；而且用户必须已购才能访问 | 登记为"Web（H5）"，并留存抓包证据，证明会员购网页 `mall.bilibili.com/lesson/play` 确实调用这个接口。CI 不要把 `h5` 列为禁用词 |
| 2 | R02 HMAC 密钥与 key_id 硬编码（`auth/cookie.py:166-167`） | 签名密钥以明文常量形式写在代码里 | 这是 Web 端 ticket 的公开常量，R5 只禁止**非 Web 客户端**的密钥，所以不越线。但它会命中 CI 的"签名密钥特征"规则 | 3.x 中把它集中放在 `api::risk` 的一个常量里，加入豁免清单（固定路径 + 常量名 + 理由并链接到本文），禁止在其他位置出现 |
| 3 | S02 `fnval=143312`（`parse_worker.py:190`、`previewer.py:177`） | 除了公开的 4048 各位，还多了 8192 和 131072 两位，含义没有公开资料 | 端点本身是 Web 的 playurl，服务端仍然按 Web 端权限返回，【推断】不会突破 R4 | P2 抓包对照当前 Web 番剧播放页实际使用的 fnval，对齐后在接口目录中留证据；如果 Web 端不用这两位，3.x 就去掉 |
| 4 | dm_img_* 指纹串、ExClimbWuzhi 中写死的 GPU / WebGL / 字体、写死的 UA（`config.py:455`） | 模拟浏览器环境 | 不属于 R1–R6，但属于"模拟 Web 客户端"的灰区，同时也是最容易失效的部分 | 在接口目录中标注"浏览器指纹模拟"，集中放在 `api::risk`；UA 定期更新，见第 8 节 |
| 5 | P23 短链与全局 `follow_redirects=True` | 短链服务可能把请求跳转到任意站点 | 不越线。【推断】Cookie 按域限定在 `.bilibili.com`，跳到外站时不会泄露 | 3.x 展开短链时只接受目标在 `*.bilibili.com` 内，其他域一律不跟随 |
| 6 | R6 的批量能力 | 自动分页有间隔（2 s），但页数没有上限 | 访问的是公开数据，不越线 | 草案 01 的 `load_all(cap)` 已经设了上限，保持即可 |

### 6.3 与 ADR 的冲突（不是合规问题，一并列出）

- 下载解析对 -412 / -352 重试（`parse_worker.py:27-32`）与 ADR-003 相反。启动 nav 的退避重试在 HTTP 412 时【推断】也会触发。3.x 按 ADR-003 统一为"风控不重试，暂停并提示用户"，在 porting-ledger 中登记为"有意差异"。

---

## 7. 合规禁用关键字清单（初稿，供 CI 扫描源码）

> 所有条目都是**公开资料中的常见写法，需要人工复核**。本清单不收录任何具体的 appkey 或 appsec 值。级别说明：**deny** 表示命中即失败；**warn** 表示只报告，由评审人判断。正则默认不区分大小写。

### 7.1 扫描范围

- 扫描：`crates/**`、`apps/**`（包括 `web/` 的 TS 源码）、`xtask/**`、`tools/**`、构建脚本。
- 单独规则集：`fixtures/**`（录制的响应中可能含有服务端返回的 `mobile`、`tv` 一类字段），只启用 7.2 中的 A1、A2、F 三类。
- 排除：`docs/**`（ADR-000 已有约定）、`target/`、`node_modules/`、生成代码、`Cargo.lock`（crate 名中有 android、ios，需要时单独写规则）。

### 7.2 规则

| 编号 | 类别 | 关键字 / 正则（常见写法，需人工复核） | 针对的红线 | 级别 |
|---|---|---|---|---|
| A1 | 密钥参数名 | `\bapp_?key\b`、`\bappkey\b`、`\bapp_?sec(ret)?\b`、`\bappsec\b`、`appSecret` | R5 | deny |
| A2 | 已知密钥值 | xtask 中只保存已知公开 App / TV 端 appkey 与 appsec 的 **SHA-256 摘要**；扫描源码中所有 16 位和 32 位十六进制字符串字面量，计算摘要后比对 | R5 | deny（比对摘要，不会因为普通哈希值误报） |
| A3 | App 登录令牌 | `\baccess_key\b`、`[?&]access_key=` | R4 / R5 | deny |
| A4 | OAuth 令牌 | `\baccess_token\b`、`oauth2`（与 passport 同时出现时） | R4 / R5 | warn |
| A5 | App 签名参数 | `[?&]sign=`、`["']sign["']\s*[:=,]`、`md5\([^)]*(appsec\|secret)` | R5 | deny（前两条）/ warn（第三条） |
| B1 | 客户端标识 | `\bmobi_?app\b`、`mobiApp` | R4 | deny |
| B2 | 平台取值 | `platform["'=:\s]+(android\|ios\|iphone\|ipad\|android_tv\w*\|tv)`；`device["'=:\s]+(android\|phone\|pad)` | R1 / R4 | deny（platform）/ warn（device） |
| B3 | TV 客户端 | `android_tv`、`android_tv_yst`、`\btv_?login\b`、`tv_ticket` | R1 | deny |
| B4 | App 公共参数 | `\bc_locale\b`、`\bs_locale\b`、`[?&]statistics=`、`[?&]build=\d+` | R4 | warn |
| C1 | App 网关域名 | `app\.bilibili\.com`、`\bbiliapi\.(com\|net)\b`（包括 `app.biliapi.*`、`api.biliapi.*`）、`grpc\.biliapi\.net` | R4 / R5 | deny |
| C2 | TV 端域名与路径 | `aisee\.tv`、`snm0516`、`passport-tv-login`、`/x/tv/` | R1 | deny |
| C3 | 非 Web 取流路径 | `/pgc/player/api/playurl`、`interface\.bilibili\.com/v2/playurl`（旧接口，需要 appkey 签名）、`bangumi\.bilibili\.com/player/web_api` | R4 / R5 | deny（第一条）/ warn（后两条） |
| C4 | 国际版 | `biliintl`、`bilibili\.tv` | R4（超出范围） | warn |
| D1 | App gRPC | `bilibili\.app\.`（例如 `bilibili.app.playurl.v1`、`bilibili.app.view.v1`、`bilibili.app.playerunite`）、`bilibili\.pgc\.gateway\.`、`PlayViewUnite` | R4 | deny |
| D2 | App gRPC 请求头 | `x-bili-[a-z-]+-bin`（metadata / device / network / locale / fawkes-req / restriction 等） | R4 / R5 | deny |
| D3 | 其他 B 站私有请求头 | `x-bili-` | — | warn |
| E1 | App UA | `BiliDroid`、`bili-universal`、`bili-hd`、`Freedoooooom/MarkII`、`BiliTV`、`os/android`、`mobi_app/` | R4 | deny |
| E2 | 移动端 HTTP 库 UA | `okhttp/`、`Dalvik/` | R4 | warn |
| F | 去水印 | `\bdelogo\b`、`\bremovelogo\b`（FFmpeg 去台标滤镜） | R2 | deny |
| F2 | 去水印文案 | `watermark`、`去水印`、`no_?watermark` | R2 | warn |
| G1 | 地区解锁 | `biliroaming`、`x-from-biliroaming` | R3 | deny |
| G2 | 地区与 DRM 相关 | `\broaming\b`、`[?&]area=(hk\|tw\|th\|sg)`、`widevine`、`\bpssh\b`、`mp4decrypt`、`\bcenc\b`、`\bdrm\b` | R3 | warn |

**R6 不适合用关键字检查**。改为在接口登记中加一个字段 `访问他人数据：是 / 否`。凡是"是"，都要说明访问的是公开数据，并在 PR 评审时逐条确认。

### 7.3 已知误报场景与豁免建议

| 场景 | 例子（2.x 中实测或推断） | 处理方式 |
|---|---|---|
| `tv` 子串 | `b23.tv` 是 Web 分享短链（`url_pattern.py:20`） | **不要**禁用裸的 `tv`；C2、B3 只匹配具体写法 |
| `ott` 子串 | 2.x 检索中，`bili23.scott-sloan.cn` 命中了 `ott-`（实测） | 不禁用 `ott` 子串；如果需要，用 `\bott\b` 并限定在 B 站上下文中 |
| `Mobile` | Web 弹幕接口 seg.so 返回的 protobuf 消息名就是 `DmSegMobileReply`（`util/misc/dm_pb2.py`） | 不禁用 `mobile`；只禁用 `mobi_app` |
| `bapis` 和 protobuf 风格的路径 | GenWebTicket 是 Web 接口（R02） | D1 只覆盖 `bilibili.app.` 和 `bilibili.pgc.gateway.` 两个包，不覆盖 `bilibili.api.ticket` |
| `h5` | 会员购课程（P06） | 不禁用 |
| `internal` | `/x/internal/gaia-gateway/ExClimbWuzhi`（R03） | 不禁用 |
| `sign` | `hexsign`、`wbi_sign`、`w_rid`，以及英文文案中的 "sign in"（2.x 的 `util/mcp/tools/task.py:226` 实测命中 `\bsign\b`） | A5 只匹配 `[?&]sign=` 和 `"sign":` 这两种参数写法 |
| Web 端的签名常量 | wbi 重排表（`base.py:24-29`）、ticket 的 key_id 与 HMAC 密钥（`cookie.py:166-167`） | 加入豁免清单，限定在 `api::wbi` 和 `api::risk` 的固定文件中，必须附上理由和本文链接 |
| 十六进制字面量 | wbi 密钥的测试样例（2.x `test/test_wbi_signature.py:38-39`）、封面 id（md5）、ETag 的 md5 | A2 用摘要比对，不按形状直接判失败 |
| `access_key` | 发布 CI 中对象存储（S3 / R2）的凭据变量 | 只在 `.github/` 和发布脚本路径下豁免，并写明理由 |
| `refresh_token` | Web 端的 Cookie 刷新流程也会用到（2.x 尚未实现） | 不加入 deny |
| `android` / `ios` | `cfg(target_os = "android")`、Tauri 移动端、rustls-platform-verifier 的 feature 名、依赖 crate 名 | 不禁用裸词；B2 只匹配 `platform=` 的取值 |
| `roaming` / `drm` | Windows 路径 `AppData/Roaming`（2.x 的 `stdio_bridge.py:108` 实测命中）；"DRM 内容不可下载"的提示文案 | G2 只设为 warn |
| `mcdn` / `pcdn` | CDN 过滤黑名单（`cdn.py:127-145`） | 不在规则中，无影响 |

**豁免机制建议**：
- 行内注释写 `// compliance-allow(<规则编号>): <理由>`，同时在集中文件（例如 `xtask/compliance-allowlist.toml`）中登记 `路径 + 规则编号 + 理由 + 关联 PR`。
- xtask 拒绝两种情况：没有集中登记的行内豁免；集中登记了但代码中已经不再命中的陈旧条目。
- 豁免条目的变更必须由维护者评审（ADR-000 执行方式 2）。

---

## 8. 风控与易变点，以及 3.x 的监控建议

### 8.1 易变点清单

| # | 易变点 | 2.x 位置 | 失效时的表现（【推断】） | 失效概率（【推断】） | 3.x 措施 |
|---|---|---|---|---|---|
| 1 | wbi 重排表 mixinKeyEncTab（写死） | `parse/parser/base.py:24-29` | 所有 wbi 接口返回 -403 或 -352 | 中（公开资料显示多年未变，但一旦变化影响面最大） | 只在 `api::wbi` 中定义一份；黄金测试固定输入；冒烟中用真实 nav 密钥签名，并调用一个 wbi 接口 |
| 2 | wbi 的 img / sub 密钥（只从 nav 获取，不落盘） | `auth/base.py:12-40`、`parse/parser/base.py:57-118` | 【推断】密钥按日轮换。2.x 只在启动、登录或补取时更新密钥，长时间运行的进程可能用着过期的密钥 | 中 | 记录密钥获取时间，超过 N 小时或遇到 -403 / -352 时（节流后）重新获取；不落盘 |
| 3 | bili_ticket 的 key_id 与 HMAC 密钥 | `auth/cookie.py:166-167` | GenWebTicket 返回的 code 不为 0；拿不到 ticket，部分接口风控变严 | 中 | 常量集中管理；冒烟检查 code==0 且 ticket 非空；有效期按响应中的 TTL 计算（不再写死 3 天；字段已在 P2 核实，见 R02） |
| 4 | ExClimbWuzhi 的 payload | `util/common/data/exclimbwuzhi.py` 全文 | 接口仍然返回 0，但 buvid3 没有真正激活，表现为下游接口（P21、D02）出现 -352 | **高**（字段名是混淆过的 key，随 Web 前端发版变化） | 冒烟不能只看 code，要看"激活后 P21 第 1 页能否成功"；payload 的生成函数做成可替换的模块 |
| 5 | `dm_img_*` 指纹串 | `video.py:76-80`、`space.py:56-60`、`player.py:13-17` | P21 和 D02 返回 -352 | **高** | 集中管理；冒烟覆盖 P21 和 D02 |
| 6 | 写死的 UA（Edge 147） | `util/common/config.py:455` | UA 过旧后风控概率上升 | 中 | 默认 UA 跟随发版更新；buvid_fp 由 UA 计算，UA 变化后必须重新计算 |
| 7 | buvid_fp 只用 UA 计算 | `auth/cookie.py:63-157` | 服务端加强校验后失效 | 中 | 黄金测试固定；关注社区资料的变化 |
| 8 | fnval 取值 | `base.py:151`（4048）、`parse_worker.py:190`（143312）、`parse_worker.py:209`（16）；Cookie `CURRENT_FNVAL`（`request.py:505`） | 新编码或新档位拿不到；或者服务端改变含义 | 中 | 冒烟中用固定的"能力样本稿件"（4K / HDR / DV / AV1 / 杜比 / 无损）检查 `support_formats` 和 `dash` 中的字段 |
| 9 | 番剧 playurl 的路径（可能已迁到 v2） | `parse_worker.py:194` | 旧路径被下线 | 中 | P2 抓包确认；冒烟覆盖一部免费番剧 |
| 10 | 合集、系列接口（polymer / series） | `list.py:179-249` | 空间改版时路径或字段变化 | **高**（这类接口历史上变动较多，推断） | 冒烟覆盖 P17–P19 |
| 11 | festival 页的 `__INITIAL_STATE__` 正则 | `festival.py:26` | 页面结构变化后提取不到 BV | 中 | 冒烟中维护 1 个长期有效的活动页链接 |
| 12 | 音频 music-service-c 接口 | `audio.py:47-77`、`parse_worker.py:245` | 老服务，有被下线的风险 | 中 | 冒烟覆盖；失败时作为功能降级处理 |
| 13 | 会员购课程接口 | `lesson.py:12-15,90` | 低频接口，变化不易察觉 | 中 | 需要已购账号，不放进夜间冒烟，改为发版前人工走查 |
| 14 | CDN 镜像列表与黑名单 | `config.py:255-308`、`cdn.py:127-145` | 镜像下线导致探测变慢；新的 P2P 域名漏过滤 | 中 | 冒烟中对每个镜像改写后发 HEAD（只 HEAD，不下载）；统计 playurl 返回的主机分布 |
| 15 | seg.so 的 protobuf 结构 | `util/misc/dm_pb2.py` | 字段变化导致解析为空 | 低 | 冒烟解析第 1 段，断言条目数大于 0 |
| 16 | 字幕需要登录 | D02 | 匿名请求拿不到字幕列表 | 【事实·P2】确认需要登录（见 D02） | 放进登录档冒烟 |
| 17 | zone 接口的频率风控 | `area.py:54-56` | 412 | 低 | 只在首次启动或手动时调用，不重试 |
| 18 | 新的风控形态（例如响应中带 `v_voucher`，【推断】为验证挑战） | 2.x 不处理 | 被识别为未知错误 | 中 | 3.x 识别出来并映射为 `RISK_CAPTCHA_REQUIRED`（ADR-006） |

### 8.2 夜间冒烟建议（Plan P2"夜间真实接口冒烟"）

> 注记（2026-12-01）：2026-11-28 已定不在 CI 中设定时任务，真实接口冒烟改为维护者在本机手动运行 `cargo xtask smoke --live`（ADR-007；录制与凭据只在主检出目录，ADR-009）。下文"每晚 / 每周 / CI secret"是原方案，分档与用例清单仍可作为本机冒烟的参考。

**原则**
- 每个请求间隔至少 3 s。遇到 412、-412 或 -352 **不重试**：当晚剩余用例全部标为"风控中止"，然后结束。这样既符合 ADR-003，也能保护测试账号。
- 只断言"code 与关键字段存在、类型正确"（schema 漂移）。与 2.22 结果的逐条差分交给 ADR-001 规定的每周差分。
- 失败只告警，不阻塞构建（Plan 第 649 行）。告警分为三类：风控（-352、-412、v_voucher）、签名（-403）、结构变化（缺少字段）。
- 测试稿件、UP 主、番剧、短链、活动页全部固定在一份清单中，挑选长期稳定的公开内容。清单中的条目失效时只需替换样本，不算接口故障。

**匿名档（每晚）**，按依赖顺序执行：

1. 风控链路：R01 spi → R02 GenWebTicket → R03 ExClimbWuzhi → L01 nav（断言 img / sub 密钥都是 32 位）。
2. wbi 链路：P01（多P稿件和合集稿件各 1 个）→ D02（检查 subtitle 和 view_points 的结构）→ P02（固定 1 个互动视频，只取根节点）。
3. 取流：S01（能力样本稿件，只取 JSON）→ C01 对 baseUrl 发 HEAD → 对每个硬编码镜像改写后发 HEAD；S04 音频。
4. 列表类：P21（检验 dm_img 和 buvid 激活的效果）、P22、P18、P19、P17（包括探针返回"不是系列"的分支）、P20、P10（固定 1 个公开收藏夹）。
5. 番剧与课堂：P03、P04、S02（免费番剧）、P05（公开课，只取季信息）。
6. 附加内容：D01 第 1 段（解析 protobuf）、D05、D04（1 张封面，`@.jpg`）。
7. 跳转类：P23（固定 1 条短链）、P24（固定 1 个活动页）。
8. 登录入口：L02（只生成二维码，**不轮询**）、L04（只取极验参数，不发短信）。
9. 地区：C04（每周 1 次即可）。

**登录档**（测试账号的凭据放在 CI secret 中，每周 1–2 次，避免频繁使用账号）：P15、P16、P11–P14、D02 + D03（字幕），以及 S01 的大会员档位（测试账号如果没有大会员，只断言"服务端降档"的行为）。

**不进入自动冒烟**：L03、L05、L06、L07（会改变账号状态或触发短信）；P06 和 S05（需要已购课程）；S03 的付费部分。这些在发版前按清单人工走查。

**外部信号**：持续关注社区维护的公开 B 站接口文档仓库的变更（例如 wbi、ticket、ExClimbWuzhi 相关章节），对应到本文的易变点编号。2.x 每一次与接口相关的修复，都按 ADR-001 登记到 porting-ledger。

---

## 9. 待办（交给 P0 / P2）

1. P2 抓包核实标为【待核实】的项：P06 和 S05 是否属于 Web 端、S02 的 fnval 和 v2 路径、R02 响应中的 TTL 字段、D02 和 D03 是否需要登录、v_voucher 的形态。
2. 统一 ADR-006（`parse.add_urls`）与草案 01（`parse.add_sources`）的用例命名；为 P11–P14 确定用例归属（草案中暂写为 `account.favorites`）；确定 U01 由哪个 crate 负责。
3. 决定 -412 / -352 是否重试，在 porting-ledger 中登记。
4. 确定第 7 节规则的最终版本，在 xtask 中实现规则和豁免机制；收集已知 appkey / appsec 的摘要（只存摘要）。
5. 按第 3 节的建议录制脱敏响应，放进 `fixtures/`。

---

## 10. P2 回填（2026-11-30）

P2 的录制（`fixtures/api/`）与本机真实冒烟（P2 报告第 2.2 节）对第 9 节第 1 项的【待核实】项给出了以下结论。

| 项 | 结论 | 依据 |
|---|---|---|
| R02 响应中的 TTL | 【事实】有 `created_at` 与 `ttl`（259200 秒），还附带 `nav.img` / `nav.sub`；3.x 已按响应计算有效期 | GenWebTicket 的录制 |
| D02 是否需要登录 | 【事实】字幕列表需要登录 | 三种身份的 `player/wbi/v2` 录制 |
| D03 是否需要登录 | 仍待核实。字幕正文的下载在 P3 随附加内容实现，届时用未登录的请求核对 | — |
| P06、S05 是否属于 Web 端 | 仍待核实。P2 没有可用的会员购课程（U1），未购买时 P06 返回"通用错误"；随课程样例一起推迟（STATUS 第 4 节） | `parse/lesson.normal`、`lesson.vip` 黄金样例 |
| S02 的 `fnval` 与 v2 路径 | 仍待核实。P2 没有抓包（清单 U3 为可选项），取值与路径沿用 2.x（必须等价），番剧取流的 3 个样例与冒烟都正常 | `streams/bangumi_ss.*` |
| `v_voucher` 的形态 | 【事实】P2 冒烟中遇到的 `-352`（未登录的每周必看）只有 `{"code": -352, "message": "-352"}`，不带 `data`，也就没有 `v_voucher`。3.x 对带 `v_voucher` 的 `-352` 报 `RISK_CAPTCHA_REQUIRED`（用构造的响应测试），真实形态仍待观察 | 冒烟录制（本机 `.cache/`，不进仓库） |
| 易变点 4：ExClimbWuzhi 是否真正激活 buvid3 | 【事实】按第 8 节的判断方法：激活后 P21（UP 主空间）第 1 页在冒烟中 2.22 与 3.x 下都成功；第 2 页在 P2 补录时（2.22）成功 | 冒烟；`parse/space_p2.anon` |

第 9 节其余各项的去向：第 2 项的用例命名已定为 `parse.add_sources`（ADR-006"P2 落地的细节"）；第 3 项的重试策略见 porting-ledger 有意差异 D1（P2 已实现）；第 4 项的合规规则与 A2 摘要已在 P1、P2 落地（`xtask/compliance-rules.toml`、PR #520）；第 5 项的录制见 `fixtures/api/`（P0 录制，P2 补录 5 个文件）。

## 后续注记（2026-12-04，2.x #569）

> 正文按冻结点 `492b87eb` 的 2.x 写成，保留原样。2.x 在冻结点之后的 `7637ac8e`（porting-ledger 第 22 行）改动了 C01、C02 与 C04 的用法；以本节为准：

1. C01 / C02：探测只发一次 `Range: bytes=0-0` 的 GET（原先的 C02），不再发 HEAD（C01 的"HEAD"一栏作废）。3.x 同样如此（`crates/download/src/probe.rs`）。
2. C04（zone，出口地区）：2.x 取消了地区检测，不再调用；3.x 从未调用，接口目录中保留为代理测试的候选。
3. 第 8 节易变点第 14 条"冒烟中对每个镜像改写后发 HEAD"：改为发 `Range: bytes=0-0` 的 GET。镜像表已合并为 10 个（`crates/api/src/endpoints.rs` 的 `CDN_MIRRORS`）。

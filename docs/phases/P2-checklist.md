# P2 执行清单（网络与多会话解析）

> 状态：**已完成（2026-11-30）**，报告见 [P2-report](P2-report.md)。2026-11-29 确认时：Q1～Q17、W6、W7 及第 3 节其余事项全部按建议；Q17 取默认：每次对外操作前单独确认。
> 依据：STATUS.md 第 6 节草案；Plan 8.1 P2 行；P1-report 第 7 节；ADR-000/003/004/006；设计草案 01；R2、R5、R6；porting-ledger 第 10、15、19 行与有意差异 D1。
> 编写日期：2026-11-29。会话：[P2：网络与多会话解析（Bili23 3.x）](claude://claude.ai/epitaxy/local_3a33c0d3-cd50-483e-be84-fda593576de0)。

## 0. 现状核实【事实】

| 项 | 结果 |
|---|---|
| 本地仓库 | `next` @ `1679316`（已拉取 #520、#521），工作区只有本清单一个未跟踪文件 |
| 2.x 对照基准 | `refactor/quality-baseline` 仍为 `492b87eb`，冻结点之后没有新提交；`v2.22.0` tag 还没有打（E1 未发生），porting-ledger 不需要补登 |
| `bili23-api` | 只有 `url`（URL 识别）、`wbi`（签名，密钥由调用方传入）两个纯模块；依赖只有 domain、md-5、regex、thiserror |
| `bili23-app` | 不存在。`apps/cli` 只有 `--version`，不依赖任何内部 crate |
| 合规门禁 | **W16 已完成**（PR #520，2026-11-29）：`[a2] digests` 中有 54 条摘要（appkey 27、appsec 27）；A2 改为提取 16 / 32 位字母数字串，转小写后做 SHA-256 比对，命中时日志只保留前 4 位与长度。本机 `cargo xtask check-compliance`：错误 0、警告 1（`crates/domain/src/error.rs:93` 的 `DRM`，G2 级别为 warn）、已豁免 1 |
| 黄金样例 | `parse` 29 个（13 类链接，`lesson` 两个都是失败样例）；`streams` 13 个（`cheese` 3 个都是失败样例，`lesson` 缺失）；`risk` 14 个 |
| 接口录制 | `fixtures/api/{anon,normal,vip}/<主机__路径>/<键摘要>.json`，共 79 个端点目录、93 个录制文件；请求键 = 方法 + 去掉查询串的 URL + 排序后的参数（去掉 `wts`、`w_rid`、`dm_img_*`、`hexsign`、`context[ts]`、`csrf` 等易变参数）+ JSON 请求体，再取 SHA-256 前 16 位（`tools/golden-export/golden_export/net.py:25-61`） |
| 错误码 | domain 已有 `NET_TIMEOUT`、`NET_CONNECT`、`NET_PROXY_TUNNEL`、`NET_TLS`、`NET_HTTP_STATUS`，`RISK_412/352/509`、`RISK_CAPTCHA_REQUIRED`，`RES_*`、`PARSE_SHORT_LINK_INVALID` 等；有契约快照 |
| 2.x 网络错误分类 | `util/network/error.py:12-15` 只有三类：`PROXY`（经代理时连接层失败）、`CONNECTION`（直连时连接层失败）、`RISK_CONTROL`（HTTP 412 或 `code == -412`） |

### 0.1 读文档和代码时发现、会影响 P2 的问题

| # | 问题 | 依据 | 处理 |
|---|---|---|---|
| F1 | STATUS 第 6 节写"CookieStore 的凭据走 `bili23-platform::secret`"，但 api 与 platform 都是适配器，直接依赖违反 D5（`allowed_edges = []`） | ADR-004 §3 D5；`xtask/deps-rules.toml` | 见 Q1 |
| F2 | **2.x 黄金样例的解析树是 2.x 的结构**（19 位 `attribute`、`episode_id`、`related_titles`），3.x 的节点模型（草案 01 §3）完全不同，不能直接比对 | `fixtures/golden/parse/*.json` | 需要一个两边共用的"规范化树"，见 Q8 |
| F3 | 回放按"请求键"查录制。3.x 有意改变的请求（歌单分页取全、番剧 fnval 如果调整、目标所在页跳页等）在 2.x 的录制里找不到 | `net.py:39-61`；草案 01 §4.2 | 见 Q7 |
| F4 | GenWebTicket 的响应带有 `ttl`（录制中为 259200）、`created_at`，以及 `nav.img` / `nav.sub`（wbi 密钥，录制中已置零）。2.x 写死 3 天、只从 nav 取 wbi 密钥 | `fixtures/api/anon/…GenWebTicket/*.json`；R5 R02、L01 | 有效期按响应计算；ticket 中的 wbi 密钥作为 nav 之外的备用来源，见 Q11 |
| F5 | `#497` 的验收用例 BV1NhWk6xEgR、BV1XrHy6BERF 没有录制；现有录制几乎都只有第 1 页，"目标在后续页""跨页序号连续"没有回放数据 | `samples.toml`；草案 01 §5、§11 | 第 10 项补录 |
| F6 | 会员购课程与课堂取流没有成功样例（P0 推迟项），P06 / S05（`h5` 路径）是否属于 Web 端也要靠这份录制留证 | STATUS 第 4 节；R5 §6.2 第 1 项 | 需要你提供课程，见 U1 |
| F7 | 退出登录（L07）会让服务端作废该账号的 SESSDATA。对测试账号做真实登出，会让凭据库里录好的 Cookie 失效 | R5 L07 | 登出只用模拟服务器测试，见 Q12 |
| F8 | ADR-006 §2 写 `parse.add_urls`，草案 01、R2、R5 写 `parse.add_sources`；ADR-006 已接受，但 §2 的标题就是"用例清单草案（P1/P2 细化）" | ADR-006 §2 | 见第 3 节；不改 ADR 结论，按 ADR-004 §5 的先例追加"P2 落地"一节 |
| F9 | 风控错误 412 按 IP 判定（ADR-003），多个会话共用同一出口 IP。草案 01 §4.3 只说"暂停该会话"，其他会话的自动翻页会继续撞 412 | ADR-003 §2；草案 01 §4.3 | 见 Q5 |
| F10 | `apps/*` 只能依赖 `bili23-app` 与 domain（D4），所以 `bili23 dev parse` 用到的回放、测试身份都必须由 app 暴露 | ADR-004 §3 D4 | 见 Q15 |

---

## 1. 阻塞项，以及需要你动手的事

### B1　W16：合规门禁 A2 的摘要表 ✅ 已解除

已在 PR #520 中完成（2026-11-29，由规划会话处理），STATUS 的对应更新在 PR #521 中合入。第 1 项可以直接开工，开工前不再需要你做任何事。

### 其他需要你做的事（不阻塞开工）

| # | 事项 | 什么时候需要 | 不做的后果 |
|---|---|---|---|
| U1 | 提供一门**不带 DRM 的课堂**（免费课或测试账号已购）和一门**会员购课程**（免费或已购）的链接，用于补录成功样例（P0 推迟项） | 第 10 项录制前 | 课堂取流、会员购解析与取流没有成功样例；这几项回放只能覆盖失败分支，经你同意后继续推迟 |
| U2 | 如果你有 macOS / Linux 机器：运行一次 `bili23 dev net-probe` 和一行 Python，对比"跟随系统代理"的探测结果（第 1 项给出具体命令） | 第 1 项合并后 | ADR-003 要求的三平台实测只完成 Windows 与 CI 上的环境变量部分，其余登记为推迟 |
| U3 | （可选）在浏览器开发者工具中打开一部番剧的播放页，记下 `playurl` 请求的路径和 `fnval` 参数（第 7 项附步骤） | 第 7 项 | 保持 2.x 的 `fnval=143312` 和旧路径，在接口目录中标"待核实" |
| U4 | 授权本机联网：补录（第 10 项）和真实接口冒烟（第 10 项）都会用测试账号访问 B 站 | 第 10 项 | 无法完成 Plan 8.1 的冒烟验收 |
| U5 | （可选）用测试账号扫一次二维码，验证真实的扫码登录流程 | 第 4 项合并后 | 扫码登录只有模拟服务器测试 |

---

## 2. 需要你拍板的事项

| # | 事项 | 我的建议 | 影响 |
|---|---|---|---|
| Q1 | **Cookie 与凭据怎么跨过 D5**（F1） | api 内实现内存中的 `CookieStore`（按 `.bilibili.com` 域匹配，支持快照导出与导入），持久化通过 api 中定义的 trait `CredentialVault`（端口）完成；`bili23-app` 用 `bili23-platform::secret` 实现它。凭据类 Cookie（`SESSDATA`、`bili_jct`、`DedeUserID`、`DedeUserID__ckMd5`）存系统凭据库，条目名 `account:{uid}`；设备与风控状态（`buvid3/4`、`b_nut`、`_uuid`、`buvid_fp`、`bili_ticket` 及有效期）不是凭据，由 app 写入数据目录下的 `state/device.json`（原子写，复用 `bili23-store` 现有的写盘工具）。这样 api 不依赖 platform、store，`allowed_edges` 保持为空 | 第 1、3、8 项 |
| Q2 | **账号模型** | 3.0 只有**一个活跃账号**；存储结构按 uid 区分，为以后多账号留余地。多账号切换不进 P2，写进第 4 节作为 3.0 之后的 backlog | 第 4、8 项 |
| Q3 | **TLS 的加密后端** | 用 reqwest 0.13 的 `rustls` feature（aws-lc-rs + rustls-platform-verifier），Windows 上开 `prebuilt-nasm`，免装 NASM。第 1 项的 PR 中验证三平台与 musl 目标都能构建、`cargo deny` 通过。如果 musl 或 Windows 构建出问题，改用 `rustls-no-provider` + ring。reqwest 关掉默认 feature，只开 `rustls`、`system-proxy`、`json`、`stream`、`gzip`，不开 `socks`、`http2`（见 Q4） | 第 1 项 |
| Q4 | **API 客户端是否开 HTTP/2**（ADR-003 要求 P2 实测后决定） | P2 默认 HTTP/1.1。真实冒烟时用同一份链接清单各跑一次 HTTP/1.1 与 HTTP/2，比较总耗时与错误；HTTP/2 快 20% 以上且没有新增错误时才改默认值，结论写进报告。下载客户端固定 HTTP/1.1，不讨论 | 第 1、10 项 |
| Q5 | **412 的作用范围**（F9） | 某个会话遇到 HTTP 412 或 `-412` 时：该会话的后续加载暂停（草案 01）；同时 app 进入全局的"风控提示"状态，**所有会话的自动翻页、自动展开都暂停**，并发出 `Notice{code: RISK_412}`（sticky）。用户手动发起的操作（重试、新解析）照常放行，不做自动重试。没有冷却计时器，状态在用户手动重试成功后清除 | 第 1、8 项 |
| Q6 | **全局请求节流** | API 客户端全局最多 4 个并发请求（2.x 的连接上限是 48，但 2.x 同一时间只有一个解析）；会话内页与页之间间隔 `parse.page_interval_secs`（默认 2 秒，沿用 2.x），批量链接之间间隔 0.5 秒（2.x `dynamic.py`）。两个值写进配置，节流在 api 中实现，会话之间共享 | 第 1、8 项 |
| Q7 | **回放的请求匹配**（F3） | 把 golden-export 的请求键算法原样移植到 api 的 `replay` 模块（同一组易变参数、同一种摘要），3.x 与 2.x 发出相同的请求时直接复用 P0 的录制。3.x 有意新增或改变的请求，用 golden-export 新增的 `fetch` 子命令补录：输入一份请求清单（3.x 的 `bili23 dev parse --record-missing` 生成），按**同一套脱敏规则**写进 `fixtures/api/`。脱敏只在 Python 一侧实现，不在 Rust 中重写 | 第 5、9、10 项 |
| Q8 | **规范化树的定义**（F2） | 在 `bili23-testkit` 中定义 `NormTree v1`：来源标题、链接类型、重定向、目标、分页（页码、总数）、分组路径（种类 + 标题），以及按顺序排列的条目 `{source_key, bvid, title, order, duration, published, cover, availability, flags, episode_number, part_number, titles}`。提供两个转换：2.x 黄金样例的 `output` → `NormTree`，3.x 解析结果 → `NormTree`。两者都在 Rust 中实现，回放测试和差分工具共用。2.x 中没有对应概念的字段（`episode_id`、`attribute` 位）不进入规范化树；3.x 有意的结构差异（空章节移除、会员购未更新小节保留、歌单取全）登记进 `golden-diffs.toml` 与 porting-ledger 的有意差异表 | 第 5、6、9 项 |
| Q9 | **真实冒烟的方法与一致率口径** | 清单 `tools/golden-export/smoke.toml`，约 100 条链接，覆盖 13 类链接，只用公开内容和测试账号自己的列表。同一天内先后运行：① golden-export 用 2.22 联网解析，② `bili23 dev parse` 用 3.x 联网解析，两边结果都转成 `NormTree`，由 `cargo xtask diff` 比对。**一致率按链接计算**：规范化树完全相同，或者差异全部属于已登记的有意差异，才算一致。输出全部放在 `.cache/smoke-<日期>/`，**不进仓库**（含测试账号的私有列表）。报告中只写统计和逐条差异的类别，不写列表内容 | 第 9、10 项 |
| Q10 | **会员购 `h5` 路径与番剧 fnval**（R5 §6.2 第 1、3 项） | P2 保持 2.x 的取值（必须等价）。P06 / S05 以 U1 的录制作为 Web 端证据写进接口目录；S02 的 `fnval` 与路径，如果 U3 抓包表明 Web 端已经不用 `8192`、`131072` 两位或已换到 v2 路径，再单独开一个改动并登记为有意差异；没有抓包就标"待核实"，不阻塞 P2 | 第 2、7 项 |
| Q11 | **wbi 密钥的刷新**（R5 §8.1 第 2 项） | 只放内存，不落盘。启动时从 nav 取；nav 失败时用 GenWebTicket 响应里的 `nav.img/sub` 兜底（F4）。密钥超过 6 小时，或者请求返回 `-352` / `-403` 时重新获取：30 秒节流、同一时间只发一个请求（沿用 2.x `base.py:43-118`）。等待密钥期间来源处于 `Loading{waiting: SigningKeys}`，超时报 `NET_SIGNING_KEYS_UNAVAILABLE`（R2 新增码） | 第 3 项 |
| Q12 | **登录的实测范围**（F7） | 扫码：模拟服务器测试 + 你可选的一次真实扫码（U5）。短信：core 接口（`login.captcha.start`、`login.sms.send`、`login.sms.verify`）在 P2 实现并用模拟服务器测试；真实流程需要在 WebView 中完成 geetest，**推迟到 P5**。Cookie 导入：接受请求头形式（`a=1; b=2`）和 Netscape cookies.txt，必须含 `SESSDATA`，用 nav 校验；真实测试用测试账号。登出：**只用模拟服务器**，永远不对测试账号做真实登出。Web 端的 Cookie 自动刷新（2.x 没有实现）不进 P2，记为 backlog | 第 4 项 |
| Q13 | **封面缓存** | 文件缓存放在缓存目录 `cache/covers/`，不在 P2 引入 SQLite（`cache.db` 等 P3 的 store 一起做；草案 01 §7 允许"cache.db 或缓存目录"）。尺寸档位用 BFS 图床的服务端缩放后缀（例如 `@320w_180h_1c.webp`，这正是 Web 端的用法），本地不解码、不缩放图片，也就不引入图片库。缓存键 `sha256(url) + 档位`，总量上限默认 256 MB，按最近访问时间回收。收藏夹封面：先用 P14 查真实 URL，未设置封面时取第一个视频的封面（P10 `ps=1`），空收藏夹也会查询（`d98f76a5`） | 第 8 项 |
| Q14 | **默认 UA** | 与 2.22 相同（`config.py:455` 的桌面 Edge UA），可在配置 `network.user_agent` 中修改。`buvid_fp` 随 UA 重新计算。发版前更新 UA 写进发布清单 | 第 1、3 项 |
| Q15 | **开发用功能的边界**（F10） | `bili23-app` 和 `bili23-cli` 各加一个 cargo feature `dev`：打开后 app 暴露"回放传输"和"测试身份"（读取 P0 已有的凭据目标 `bili23-next-dev:test-normal` / `test-vip`），CLI 增加 `bili23 dev …` 子命令。**发布产物不开 `dev`**，在 release 工作流中加一条检查 | 第 8、9 项 |
| Q16 | **事件的 seq 与断线续订**（ADR-006 §4） | seq 由会话维护，每个会话单调递增；`parse.session_snapshot` 返回该会话当前的 seq；`subscribe(filter, from_seq)` 先补发缓冲区中比 `from_seq` 新的事件，再接实时事件。每个会话保留最近 1024 条事件的环形缓冲；`from_seq` 已经掉出缓冲区时，订阅者收到 `Resync`，应重新取快照。按 kind 过滤时 seq 允许有空洞，但不会重复、不会倒退 | 第 8 项 |
| Q17 | **对外操作的授权方式** | 与 P1 相同：每次推送、建 PR、合并、改仓库设置、联网录制与冒烟之前单独问你（默认）；或者你在确认本清单时一并授权 X1～X8 的"推送功能分支 + 建 PR"，合并、联网仍逐项问你 | 全部 |

---

## 3. 本阶段要定的事项（STATUS 第 6 节第 7 项）

| # | 事项 | 我的建议 | 落地位置 |
|---|---|---|---|
| W6 | 重启后是否恢复解析会话；标签数量是否设上限 | **默认不恢复**，配置 `parse.restore_sessions = false` 可以打开。打开后，退出时只保存各会话的 SourceQuery、已加载页码和标签顺序（`state/sessions.json`），不保存节点数据，启动后重新解析。**不设硬性上限**。P2 实现"休眠"状态（释放节点明细，保留查询与游标）与按空闲时间触发（默认 30 分钟无访问）；按内存预算触发留到 P5 实测后定（草案 01 §9） | 草案 01 §9、§12 第 2 项；app；store（配置键） |
| W7-3 | 能否直接加载目标所在页 | 逐个接口确认，P2 结论：投稿详情（P01）的 `ugc_season` 一次返回整个合集，目标直接定位，不需要翻页；列表播放页（P18 / P19）、空间、收藏夹没有"按 bvid 查位置"的接口，**顺序加载直到命中**，上限 20 页，超过则保持 `TargetPending` 并发出 `SourceStateChanged{hints: [PaginationSuggested]}`；番剧、课堂、每周必看不分页。以后发现有定位接口再加 | 草案 01 §5 第 3 条 |
| W7-4 | `order` 的编号口径 | **来源内全局连续**，跨页、跨章节都不重置；`section:` 子句提供章节内的作用域，界面可以按章节内编号显示（草案建议） | 草案 01 §3.2、§12 第 4 项 |
| W7-5 | 会员购课程的 SourceKey 是否加入 `lesson_id` | **不加入**，保持 `bili:lesson:{course_id}:{section_id}`；`lesson_id` 记在元数据快照中。U1 的录制如果显示同一课程下 `section_id` 会重复，再改为加入 | 草案 01 §3.3、§12 第 5 项 |
| W7-6 | 后台是否自动展开未展开的条目 | **默认关闭**，配置 `parse.background_resolve = false`；打开后受 Q6 的节流约束 | 草案 01 §3.4、§12 第 6 项 |
| 命名 | `parse.add_urls` 还是 `parse.add_sources` | **`parse.add_sources`**：输入不只是链接，还可以是带关键词、筛选条件的 SourceQuery。在 ADR-006 末尾追加"P2 落地的细节"一节记录（不改原文结论，先例是 ADR-004 §5），同时把 R2 / 草案 01 中提到的 `parse.replace_source`、`parse.load_page` 等定稿名一并列入 | ADR-006 新增一节；domain |
| SourceKey | 只有 bvid 的未展开条目（R1 C10） | 用公开的 BV↔AV 换算算法在本地把 bvid 换成 aid，键保持 `bili:ugc:{aid}` 的统一形式。验证：fixtures 中全部 `(aid, bvid)` 对逐一换算一致，再加属性测试覆盖 aid 的全部取值范围（`< 2^51`）。只有 bvid 本身不合法（换算失败）时才用 `bili:ugc:bv:{bvid}`，domain 的 SourceKey 增加这一变体 | 草案 01 §3.3；domain、api |
| `NET_*` | 错误码细分（ADR-006 待定事项） | 见下表 | domain（契约快照显式更新）、ADR-006 新增一节 |

`NET_*` 与相关错误码的细分建议：

| 3.x 码 | 含义 | 对应 2.x | 说明 |
|---|---|---|---|
| `NET_PROXY_CONNECT`（新增） | 连不上代理本身（拒绝连接、超时） | `PROXY` | 2.x 的典型场景：代理软件退出后系统代理没有还原（`error.py` 注释） |
| `NET_PROXY_AUTH`（新增） | 代理返回 407 | `PROXY` | 手动代理的用户名或密码错误 |
| `NET_PROXY_TUNNEL`（已有） | CONNECT 失败，或隧道建立后 TLS 握手失败、被掐断 | `PROXY` | #509 的场景 |
| `NET_DNS`（新增） | 域名解析失败 | `CONNECTION` | — |
| `NET_CONNECT`（已有） | 直连时连接失败 | `CONNECTION` | — |
| `NET_TIMEOUT`（已有） | 连接、读或整体超时 | `CONNECTION` / `PROXY` | `context.via_proxy` 区分 |
| `NET_TLS`（已有） | 直连时证书或握手失败 | `CONNECTION` | `context` 带证书错误的种类，便于提示企业内网 CA |
| `NET_HTTP_STATUS`（已有） | 4xx / 5xx（412 除外） | — | `context.http_status` |
| `NET_REDIRECT_BLOCKED`（新增） | 跳转目标不在 `*.bilibili.com` 等白名单内 | — | R5 §6.2 第 5 项：短链只跟随站内跳转 |
| `NET_SIGNING_KEYS_UNAVAILABLE`（新增） | 取不到 wbi 密钥 | — | R2 §3.4 |
| `RISK_412`（已有） | HTTP 412 或业务码 `-412` | `RISK_CONTROL` | 不重试（D1） |

规则：所有 `NET_*` 的 `context` 都带 `via_proxy` 与 `proxy_mode`（禁用 / 系统 / 手动，不带地址中的用户名密码），前端据此决定是否给出"打开代理设置"。经代理时的连接层失败一律归到 `NET_PROXY_*`，沿用 2.x 的判断（`error.py` 文档注释）。业务码的映射（`-101` → `AUTH_REQUIRED`、`-404` / `62002` / `62004` → `RES_NOT_FOUND`、`-10403` → `RES_REGION_LOCKED`、`v_voucher` → `RISK_CAPTCHA_REQUIRED` 等）在第 1 项中做成一张表，并用录制中出现过的错误响应测试。

---

## 4. 对外操作一览（每项执行前都需你同意，见 Q17）

| 编号 | 操作 | 发生在第几项 |
|---|---|---|
| X1 | 推送 `feat/next-p2-net`，建 PR → `next`，CI 全绿后合并 | 1、2 |
| X2 | 推送 `feat/next-p2-risk-auth`，建 PR，合并 | 3、4 |
| X3 | 推送 `feat/next-p2-replay`，建 PR，合并 | 5 |
| X4 | 推送 `feat/next-p2-parsers`，建 PR，合并（如果改动过大，拆成"单内容类"与"列表类"两个 PR） | 6、7 |
| X5 | 推送 `feat/next-p2-app`，建 PR，合并 | 8 |
| X6 | 推送 `feat/next-p2-dev`，建 PR，合并 | 9 |
| X7 | **本机联网**：golden-export 补录（anon / normal / vip），推送 `test/next-p2-fixtures` 并建 PR | 10 |
| X8 | **本机联网**：真实接口冒烟（2.22 与 3.x 各跑一次，HTTP/1.1 与 HTTP/2 各一次）；长时间代理泄漏压测（只连本机假代理，不访问外网） | 10 |
| X9 | 推送 `docs/next-p2-report`（阶段报告、看板、ledger、ADR-006 补充、草案 01 v0.3、R5 回填），建 PR，合并 | 11 |

所有 PR 都 squash 合并，提交信息用 gitmoji 格式。不打 tag，不触发发布工作流，不改分支保护（P2 不新增 CI job，见第 1 项"风险"）。

---

## 5. 逐项清单

### 第 0 项　开工准备（不写代码）

| 项 | 内容 |
|---|---|
| 改动 | STATUS 第 1、2 节：P2 改为"🔄 进行中"，填会话链接与开始日期；本清单状态改为"已确认"。随第 1 项的 PR 一起提交 |
| 前置 | B1（W16）已完成（#520）；按 P1 报告第 7 节通读 `bili23-api`、`bili23-domain` 的现有接口 |
| 验收 | `cargo xtask check-compliance` 错误为 0（已核实） |
| 对外推送 | 否（随 X1） |

### 第 1 项　api 网络层

分支 `feat/next-p2-net`。

| 项 | 内容 |
|---|---|
| 改动范围 | `crates/api/src/net/`：`transport`（trait `Transport`：发请求、取响应，reqwest 实现 + 第 5 项的回放实现，parser 与重试逻辑都在它之上，所以能脱离网络测试）；`client`（三个独立的客户端：API、下载、探测，连接池互相隔离；下载客户端固定 `Accept-Encoding: identity`、HTTP/1.1、连接上限 = 线程数；探测客户端更短的超时、不带 Cookie）；`timeout`（连接 15 s、读 10 s、整体按用途设置；读超时兜住"连接还在但不再有数据"）；`retry`（D1 的按错误码策略：412 不重试，`-352` 刷新风控后重试 1 次，`-509` 退避 ≥ 10 s 重试 1 次并降速，`-500` / `-504` 指数退避最多 2 次；只对连接错误和幂等请求重试；nav 遇 412 不退避）；`proxy`（禁用 / 跟随系统 / 手动 HTTP，代理密码通过 Q1 的 `CredentialVault` 取，不进配置文件）；`cookie`（Q1 的 `CookieStore`）；`ratelimit`（Q6）；`error`（第 3 节的 `NET_*` 分类与业务码映射）；`redirect`（只跟随白名单域名内的跳转）|
| | `crates/domain`：新增错误码（第 3 节），契约快照显式更新 |
| | 根 `Cargo.toml`：reqwest（Q3 的 feature 组合）、tokio、tokio-util、url、http、bytes、futures-util；dev：tokio-rustls、rcgen（假代理测试的自签证书） |
| | `crates/api/tests/proxy_leak.rs`：**#509 回归测试**。本机起一个假 HTTP CONNECT 代理（tokio），分别模拟"CONNECT 返回 200 后立即断开""返回 200 后发送非 TLS 数据""返回 200 后一直不响应"；同一个客户端连续发 500 次请求，断言：每次都在超时内以 `NET_PROXY_TUNNEL` 失败；假代理一侧统计到的连接在请求结束后**全部被客户端关闭**（不存在泄漏的挂起连接）；之后对正常的本地 HTTPS 服务的请求仍然成功。另有 `#[ignore]` 的长时间版本（2 小时，本机手动运行，X8） |
| | `bili23 dev net-probe`（第 9 项实现命令行，这里提供 app 层的诊断接口）：打印"跟随系统"模式下 reqwest 实际采用的代理与 NO_PROXY |
| 黄金样例 | 无（网络层没有必须等价项）；D1 的每条策略都有单元测试，用模拟的传输层注入错误码 |
| 命令 | `cargo fmt --check`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo nextest run --workspace`；`cargo xtask check-deps`；`cargo xtask check-compliance`；`cargo deny check`；`cargo build --target x86_64-unknown-linux-musl -p bili23-api`（CI 已有 musl 检查） |
| 验收 | 上述命令本机通过，CI 五项检查全绿；#509 测试在三个平台上通过；`check-deps` 中 api 没有新增适配器之间的边；覆盖率门槛（api ≥ 80%）通过 |
| 三平台代理实测 | Windows：本机对比 `bili23 dev net-probe` 与 `python -c "import urllib.request; print(urllib.request.getproxies())"` 在"系统代理开 / 关"两种状态下的结果。CI：三平台用环境变量（`HTTPS_PROXY`、`NO_PROXY`）测试探测结果。macOS / Linux 的系统设置部分由你运行（U2），没有条件就登记为推迟；不支持 PAC 的说明写进报告 |
| 风险 | ① aws-lc-sys 在 musl 或 Windows 上构建失败 → 按 Q3 换 ring。② reqwest 不公开连接池状态，"池容量不减少"只能从假代理一侧观察连接是否被关闭，再加"之后的请求仍成功"间接证明 → 报告中写明这个口径。③ 测试中起本地服务器，在 CI 上可能因端口或防火墙不稳定 → 一律绑定 `127.0.0.1:0`。④ 新的测试拉长 CI 时长 → 长时间版本只在本机跑 |
| 回滚 | 功能分支，丢弃即可；合并后 revert PR |
| 对外推送 | 是（X1） |

### 第 2 项　接口目录与端点检查（ADR-000 执行方式 1）

和第 1 项同一个分支。

| 项 | 内容 |
|---|---|
| 改动范围 | `crates/api/src/endpoints.rs`：**所有端点常量只能定义在这里**（R5 §5），每条带 `id`（沿用 R5 的 P01、S01 等编号）、域名、路径、方法、用途、鉴权、签名、风控依赖、Web 端依据、是否访问他人数据（R6，R5 §7.2 末尾）、2.x 出处、对应的录制目录。`xtask`：新增 `cargo xtask check-endpoints`，检查两件事：api 源码中出现的 `https://…bilibili…` 等主机加路径字面量都已登记；每条登记都有录制（`fixture` 字段指向的目录存在），暂时没有录制的条目必须标 `fixture = "pending"` 并写理由。加进 CI 的 `lint` job（不新增 job，所以不用改分支保护） |
| | `xtask/compliance-allowlist.toml`：登记 R5 §7.3 已知的 Web 端常量豁免（wbi 重排表、ticket 的 `key_id` 与 HMAC 密钥、ExClimbWuzhi 的 payload 常量），限定在 `api::wbi`、`api::risk` 的固定文件，附理由与 R5 链接 |
| 验收 | `check-endpoints` 通过；反向验证：在 parser 里临时写一个未登记的 URL 字面量 → 检查失败；把某条登记的录制目录改名 → 检查失败 |
| 风险 | 有的 URL 由服务端下发（CDN、字幕、短链跳转目标），无法登记 → 只检查源码中的字面量，下发地址在报告中说明不在检查范围 |
| 回滚 | 同第 1 项 |
| 对外推送 | 是（X1） |

### 第 3 项　风控与 wbi 密钥

分支 `feat/next-p2-risk-auth`。依赖第 1 项。

| 项 | 内容 |
|---|---|
| 改动范围 | `crates/api/src/risk/`：`buvid_fp`（对 UA 做 murmur3 x64_128，seed 31，手写实现，不引新依赖）；`ticket`（HMAC-SHA256 的 `hexsign`，有效期按响应中的 `created_at + ttl` 计算，F4）；`exclimbwuzhi`（payload 生成，做成可替换的模块，R5 §8.1 第 4 项）；`ids`（`_uuid`、`b_lsid`、`b_nut`）；`bootstrap`（启动顺序：spi（buvid 在有效期内则跳过）→ GenWebTicket → ExClimbWuzhi，**修正 2.x 在 buvid3 到手之前先调一次 ExClimbWuzhi 的问题**（R5 第 6 组"启动顺序"，属于有意差异，登记 D10））。`crates/api/src/wbi.rs` 增加 `KeyManager`（Q11）。`dm_img_*` 指纹参数集中放在 `risk::fingerprint` |
| | 新依赖：hmac、sha2、rand |
| 黄金样例 | `fixtures/golden/risk/` 14 个：`buvid_fp` 8 个、`hmac` 4 个逐字节一致；`exclimbwuzhi_payload` 按样例 notes 的要求先确认 JSON 写法再逐字节比对，做不到时解析两层 JSON 后按语义比对并登记理由；`uuid_b_lsid_format` 只比格式 |
| 测试 | 启动顺序用模拟传输层断言请求的先后与跳过条件；密钥刷新的节流与单飞（并发 10 个请求只触发 1 次 nav）；有效期边界 |
| 验收 | 风控黄金样例全部通过（或差异已登记）；合规豁免条目与代码命中一一对应（陈旧条目会让 `check-compliance` 失败） |
| 风险 | ExClimbWuzhi 的 payload 已随 Web 前端发版变化，回放能过、真实冒烟里 P21 仍可能 `-352` → 冒烟中按 R5 §8.1 以"激活后 P21 第 1 页能否成功"判断，失败时登记为 2.22 与 3.x 共同的问题，不算 3.x 的差异 |
| 回滚 | revert PR |
| 对外推送 | 是（X2） |

### 第 4 项　登录状态机（ADR-006 `login.*`，R2 §2.2）

和第 3 项同一个分支。

| 项 | 内容 |
|---|---|
| 改动范围 | `crates/api/src/auth/`：`qr`（L02 生成、L03 每秒轮询，**只在状态变化时**产出事件，`Expired` 后停止轮询，可取消）；`captcha`（L04 取 `gt / challenge / token`）；`sms`（L05 发送、L06 登录，返回 `{sms_ticket, resend_after_secs}`）；`cookie_import`（Q12 的两种格式，nav 校验）；`logout`（L07，本地清空凭据不依赖服务端返回值，与 2.x 一致）；`nav`（L01：登录态、用户信息、wbi 密钥）。`crates/domain`：登录相关的 DTO 与事件 payload（`AuthStateChanged`、`LoginQrStateChanged`），契约快照更新 |
| 测试 | 全部基于模拟服务器（tokio 本地 HTTP，验证 Set-Cookie 进入 `CookieStore` 并经 `CredentialVault` 持久化）：扫码五种状态迁移、过期停止轮询、取消；短信的成功、验证码错误、风控；Cookie 导入的两种格式与缺少 `SESSDATA`；登出后凭据清空 |
| 验收 | 测试全绿；登录相关代码不出现在日志中的 Cookie 值（测试断言日志输出中不含测试 Cookie 字符串） |
| 实测 | Cookie 导入：用测试账号（X8 期间）；扫码：U5（可选）；短信：推迟到 P5（Q12）；登出：不做真实测试 |
| 风险 | 扫码与短信的真实接口只有"仅参考"级别的等价要求，字段变化在 P2 发现不了 → 登记为 P5 的人工走查项 |
| 回滚 | revert PR |
| 对外推送 | 是（X2） |

### 第 5 项　录制回放与规范化树

分支 `feat/next-p2-replay`。不依赖第 1 项，可以和第 1 项并行。

| 项 | 内容 |
|---|---|
| 改动范围 | `crates/api/src/replay.rs`（feature `replay`）：Q7 的请求键算法（与 `net.py:25-61` 逐项对齐）+ 读取 `fixtures/api/<身份>/` 的 `Transport` 实现；找不到录制时报出完整的请求键，便于补录 |
| | `crates/testkit/src/norm.rs`：Q8 的 `NormTree v1` 与 2.x 黄金样例的转换（读 2.x 的 `attribute` 位、`related_titles`、`badge`，按 2.x `tree.py` 的定义映射到分组种类与可用性，引用处写明 2.x 文件:行号）；结构化 diff（输出路径 + 两侧的值） |
| | `tools/golden-export`：`fetch` 子命令（Q7，读请求清单，复用 `redact.py` 写入录制）；`record` / `export` 增加 `--samples <清单>` 与 `--store <目录>`、`--out <目录>`，用于第 10 项把冒烟结果写到 `.cache/` |
| 测试 | 请求键算法：对 `fixtures/api/` 中每一个录制文件，用文件里的 `request` 重新计算键摘要，必须等于文件名（93 个录制文件全部覆盖）；`norm`：29 个 parse 样例全部能转换，转换结果做快照 |
| 验收 | 上述测试通过；`python -m golden_export verify` 0 个问题；2.x 仓库 HEAD、状态、worktree 列表不变 |
| 风险 | 2.x 的 `attribute` 位组合有没想到的情况 → 转换遇到未知组合直接失败，不静默归类 |
| 回滚 | revert PR |
| 对外推送 | 是（X3） |

### 第 6 项　全部 parser（13 类链接）

分支 `feat/next-p2-parsers`。依赖第 1、3、5 项。

| 项 | 内容 |
|---|---|
| 改动范围 | `crates/api/src/parse/`：`video`（P01；分P、合集、互动视频标记、`redirect_url` 跳转）、`interactive`（P02 + D02 的 graph_version，增量探查，按 cid 去重）、`bangumi`（P03 `md` 换 season、P04；章节、预告不参与集号、过滤没有 bvid/cid 的章节并记录原因）、`cheese`（P05）、`lesson`（P06；章节名为空不建章节层；未更新小节保留并标 `Unknown`，有意差异）、`audio`（P07～P09，歌单分页取全，有意差异）、`favlist`（P10）、`space`（P21 + P22 名片缓存）、`list`（P17 系列探针 → P18 合集 / P19 系列；列表播放页的 sid 判定）、`popular`（P20）、`watch_later`（P16）、`history`（P15）、`b23`（P23，只跟随站内跳转）、`festival`（P24，`__INITIAL_STATE__`）。输出是 domain 中定义的解析结果 DTO（来源、分组、条目、分页、目标、元数据快照），不含 NodeId（NodeId 由 app 生成） |
| | `crates/domain`：解析结果 DTO、Node 相关类型（草案 01 §3），SourceKey 的 bv 变体（第 3 节）；`crates/api/src/bvid.rs`：BV↔AV 换算 |
| | 账号侧列表 P11～P13（本人的收藏夹、订阅合集、追番）只实现 api 层，用例名 `account.favorites` 等留到 P5 随界面定（R5 §9 第 2 项） |
| 黄金样例 | `parse` 29 个：经回放运行 3.x parser，转成 `NormTree` 后与 2.x 的 `NormTree` 比对。失败样例（`lesson.*` 两个）也要比对：3.x 给出的错误码与 2.x 的错误类别一致 |
| 测试 | BV↔AV：fixtures 中全部 `(aid, bvid)` 对 + 属性测试；目标定位、分页、`TargetOnly` 的结构性测试放在第 8 项（需要会话） |
| 验收 | 29 个样例全部通过或差异已登记（Q8）；api 覆盖率 ≥ 80% |
| 风险 | ① 2.x 的结构中有缺陷（例如合集残留空分组，草案 01 §8），3.x 按草案修正 → 逐条登记为有意差异并经你确认（与 P1 的 D6～D9 同样处理）。② 改动量大 → X4 可以拆成两个 PR |
| 回滚 | revert PR |
| 对外推送 | 是（X4） |

### 第 7 项　5 种取流接口与 `media.stream_options`

和第 6 项同一个分支。

| 项 | 内容 |
|---|---|
| 改动范围 | `crates/api/src/playurl/`：`ugc`（S01，`qn` 选"自动"时用 127，`fnval=4048`）、`pgc`（S02，`fnval=143312`，Q10）、`pugv`（S03）、`audio`（S04，format 固定为 m4a）、`lesson`（S05，包装成 durl 结构）；把响应整理成"可选流"DTO（画质、编码、音质、杜比 / 无损、是否 DRM，P1 domain 的码表）；DRM 稿件返回 `RES_DRM_PROTECTED`（R3）。**不包含 URL 签名或任何本地计算的鉴权参数**，CDN 地址原样来自服务端 |
| 黄金样例 | `streams` 13 个，逐项比对可用画质、编码、音质（样例不含 URL）；`cheese.*` 3 个失败样例比对错误类别 |
| U3（可选）抓包步骤 | 浏览器登录后打开任意一部番剧的播放页 → F12 → Network → 过滤 `playurl` → 记下请求路径（是否为 `/pgc/player/web/v2/playurl`）和 `fnval` 的值。只需要这两项，不要复制 Cookie 或完整请求 |
| 验收 | 13 个样例全部通过；接口目录中 S02、P06、S05 的 Web 端依据填写完毕或标"待核实" |
| 风险 | 课堂、会员购取流缺成功样例（F6）→ 取决于 U1 |
| 回滚 | 同第 6 项 |
| 对外推送 | 是（X4） |

### 第 8 项　`bili23-app`：多 ParseSession

分支 `feat/next-p2-app`。依赖第 4、6、7 项。

| 项 | 内容 |
|---|---|
| 改动范围 | **新 crate `crates/app`（`bili23-app`）**：`App` 句柄（`Arc` 内部状态，`Send + Sync`，方法都是 `async`，ADR-006 §1）；组合启动：`bili23-platform::paths::resolve` 取目录、`bili23-store::ConfigStore` 读配置、`bili23-platform::tz::local_time_zone` 提供时区、`CredentialVault` 的 platform 实现（Q1）；`ids`（UUIDv7 生成，`uuid` 在 app 中开 `v7`）；`events`（事件总线，Q16）；`parse`（`open_session`、`add_sources`、`replace_source`、`load_page` / `load_more` / `load_range` / `load_all`、`resolve_nodes`、`explore_interactive`、`refresh`、`close_session`、`list_sessions`、`session_snapshot`（树投影与平铺投影，支持区间读取）、`node_detail`）；`selection.resolve`（草案 01 §6 的表达式语法）；`media.stream_options`（R2 P4，代表条目的候选与回退在 core）；`login.*` 与 `login.status`；`cover.thumbnail`（Q13）；`operation.cancel`；会话休眠与恢复（W6）；退出协议的 P2 部分（取消令牌、有界等待、关闭连接池，ADR-003 §1） |
| | 目标定位（草案 01 §5）：`TargetLocated` / `TargetPending` / `TargetUnresolvable`，Pending 状态挂在 Source 上；NodeId 按草案 01 §3.3 的哈希规则生成，刷新与"未展开 → 已展开"后保持不变 |
| | `xtask/deps-rules.toml`：登记 app；`xtask/coverage-rules.toml`：app 只统计、不设门槛（含 IO 组合） |
| 黄金样例 | 无新的必须等价项；第 6 项的回放数据在会话层再跑一遍，确认会话快照转成 `NormTree` 后结果不变 |
| 测试 | **多会话互不干扰**：两个会话并发解析不同来源（回放传输层注入随机延迟），每个订阅只收到自己会话的事件；快照的 seq 与之后的增量之间不缺不重（重复 100 次）；关闭一个会话不影响另一个；`from_seq` 掉出缓冲区时收到 `Resync`。**#498 / `21829991`**：BV1NhWk6xEgR、BV1XrHy6BERF 批量解析，`TargetOnly` 只保留这两个稿件（多P保留全部分P），两个来源的元数据快照互相隔离（简介、标签不串）。**#497 前半**：单链接定位上述两个稿件；目标在后续页；连续加载。**#489**：跨页 `order` 连续，`all` 表达式先加载剩余页。**Q5**：一个会话遇到 412，另一个会话的自动翻页也暂停，手动重试放行。**`d98f76a5`**：收藏夹封面三种情况（有封面、无封面取第一个视频、空收藏夹）。**W6**：开启恢复后，重启只恢复查询和标签顺序 |
| 验收 | 上述测试全绿；`check-deps` 通过（apps 仍不依赖 api 等实现层）；三平台 CI 全绿 |
| 风险 | ① 事件模型与快照的实现复杂度高 → 先写 Q16 的不变式测试再实现。② 草案 01 中的 DTO 字段在实现时需要调整 → 草案 01 升 v0.3，在报告中列出改动。③ 测试中的并发时序不稳定 → 用 tokio 的暂停时钟（`start_paused`）控制时间 |
| 回滚 | revert PR |
| 对外推送 | 是（X5） |

### 第 9 项　`bili23 dev` 与差分工具

分支 `feat/next-p2-dev`。依赖第 8 项。

| 项 | 内容 |
|---|---|
| 改动范围 | `apps/cli`：引入 clap；feature `dev`（Q15）下增加 `bili23 dev parse <链接…> [--identity anon\|normal\|vip] [--replay <目录>] [--json] [--norm] [--record-missing <清单>]`（输出规范化树 JSON；`--record-missing` 生成第 5 项 `fetch` 用的请求清单）、`bili23 dev net-probe`、`bili23 dev login {qr,cookie}`（扫码时在终端打印二维码，用 `qrcode` crate）。release 工作流加一条检查：发布产物的 `bili23 --help` 中没有 `dev` |
| | `xtask`：`cargo xtask diff <2.x 目录> <3.x 目录>`：两侧都是 `NormTree` JSON，按链接配对，输出一致率、逐条差异（路径 + 两侧的值）、差异是否命中已登记的有意差异；`cargo xtask smoke --live`（Plan 10 的命名）：按 `smoke.toml` 依次调用 golden-export 与 `bili23 dev parse`，再调用 `diff`，全部输出到 `.cache/smoke-<日期>/`。**两条命令都不进 CI**（ADR-007） |
| | `tools/golden-export/smoke.toml`：约 100 条链接（Q9），只含公开内容与测试账号自己的列表；请求间隔 ≥ 3 秒；遇到 412 / `-412` / `-352` 不重试，剩余用例标"风控中止"后结束（R5 §8.2） |
| 测试 | `diff` 用构造的 `NormTree` 测试配对、一致率与有意差异匹配；`dev parse --replay` 对 29 个 parse 样例跑一遍，结果与第 6 项一致（这也是 CLI 走 app 这条路径的契约测试） |
| 验收 | 测试全绿；`bili23 dev parse --replay fixtures/api/anon https://www.bilibili.com/video/BV1GJ411x7h7 --norm` 输出与黄金样例的规范化结果相同 |
| 风险 | clap 与 qrcode 只进 `apps/cli`（D3 允许）；`dev` feature 误进发布产物 → release 工作流的检查兜底 |
| 回滚 | revert PR |
| 对外推送 | 是（X6） |

### 第 10 项　补录与真实接口冒烟（本机联网，X7、X8）

| 项 | 内容 |
|---|---|
| 补录 | `samples.toml` 新增：#497 的两个验收用例（单独与批量）；空间、合集列表、系列、收藏夹的第 2 页；歌单超过 100 首的一个公开歌单；U1 的课堂与会员购课程。先 `golden_export record`，再用 `bili23 dev parse --record-missing` 找出 3.x 独有的请求，用 `golden_export fetch` 补录。`verify` 通过、MANIFEST 刷新后走 X7 的 PR |
| 冒烟 | `cargo xtask smoke --live`：anon、normal、vip 三种身份；同一天内 2.22 与 3.x 各跑一次（Q9）；3.x 再用 HTTP/2 跑一次（Q4）。一致率按 Q9 计算，目标 ≥ 95%；每条差异在报告附录中登记类别（有意差异 / 2.x 缺陷 / 3.x 缺陷 / 内容在两次运行之间发生变化），3.x 缺陷在 P2 内修复后重跑 |
| 长时间压测 | 第 1 项 `proxy_leak` 的 2 小时版本（只连本机假代理） |
| 账号保护 | 每个请求间隔 ≥ 3 秒；风控即停；不轮询扫码、不发短信、不登出（R5 §8.2、Q12） |
| 验收 | 一致率 ≥ 95%，差异逐条登记；2 小时压测中连接全部被关闭、后续请求成功 |
| 风险 | ① 测试账号触发风控 → 风控即停，隔天再跑，报告中如实记录。② 两次运行之间内容变化（新投稿、播放页改版）→ 差异归为"内容变化"，可以对出问题的链接单独重跑确认 |
| 回滚 | 录制 PR 可 revert；冒烟输出在 `.cache/`，不进仓库 |
| 对外推送 | X7（录制 PR）；X8（联网，无推送） |

### 第 11 项　收尾

分支 `docs/next-p2-report`。

| 项 | 内容 |
|---|---|
| 改动范围 | `docs/phases/P2-report.md`；STATUS 第 1、2、3、4、6、8 节（第 6 节改写为 P3 的下一步）；porting-ledger 第 10 行（`21829991`）、第 15 行（`d98f76a5`）改为"已覆盖"并附测试路径，第 19 行（`27bd63cd`）注明 P2 部分已覆盖、1600 任务长测留在 P3，有意差异 D1 附上测试位置，新增 D10 起的有意差异；ADR-006 追加"P2 落地的细节"一节（第 3 节的命名、`NET_*` 细分、Q16 的 seq 语义）；草案 01 升 v0.3（W6、W7 结论与 DTO 调整）；R5 回填【待核实】项的结论 |
| 验收 | 第 6 节验收对照表中每一项都有结果；没通过的项经你同意后写进 STATUS 第 4 节 |
| 对外推送 | 是（X9） |

---

## 6. 验收对照（Plan 8.1 P2 行）

| 验收标准 | 证据 | 所在项 |
|---|---|---|
| 录制回放全绿 | `parse` 29 个、`streams` 13 个、`risk` 14 个，以及第 10 项新增的录制，全部通过或差异已登记 | 3、6、7、10 |
| 真实冒烟中 95% 以上与 2.22 一致，差异逐条登记 | `cargo xtask smoke --live` 的统计与报告附录 | 9、10 |
| 多会话并发解析互不干扰 | 第 8 项的多会话测试（事件隔离、快照与增量不缺不重、关闭互不影响、元数据隔离） | 8 |
| #509 场景不泄漏连接 | `proxy_leak` 三平台 CI 版本 + 本机 2 小时版本 | 1、10 |

## 7. 本阶段计划新增的依赖

都写进 `[workspace.dependencies]`，许可证以 `cargo deny check` 实测为准。

| 依赖 | 用于 | 说明 |
|---|---|---|
| `reqwest`（0.13，Q3 的 feature） | api | HTTP |
| `tokio`、`tokio-util`、`futures-util`、`bytes`、`http`、`url` | api、app | 运行时、取消令牌、流式响应 |
| `hmac`、`sha2`、`rand` | api | ticket 签名、封面缓存键、风控随机 ID |
| `uuid`（app 中开 `v7`） | app | ID 生成（P1 清单 Q6） |
| `clap`、`qrcode` | cli | `bili23 dev` |
| `tokio-rustls`、`rcgen`（dev） | api 测试 | 假代理与本地 HTTPS 服务 |

# 调研产出物

3.x 设计所依据的 2.x 事实材料。R1～R6 是**只读**调研：没有修改 2.x 仓库，也没有调用 B 站接口；文中区分【事实】与【推断】，关于 2.x 代码的事实都附有 2.x 的"文件:行号"作为证据。R7 是维护者在本机实测的性能数据（含真实下载，以及 P2、P3 的 3.x 对照）；R5 第 10 节是 P2 的录制与本机真实冒烟的回填。

| 编号 | 主题 | 主要结论 | 已回写到 |
|---|---|---|---|
| [R1](R1-field-dictionary.md) | 2.x 字段字典与 3.x 处置 | 共整理 274 个字段（TaskInfo 105、TreeItem 35、EpisodeData 附加字段 25、配置 109），列出 10 处与现有文档的冲突。配置项中 23 项应移到前端，17 项移入凭据库或缓存，4 项废弃 | 草案 01（会员购 SourceKey、三种时间分开存放、`task_state`、条目级 UP 主、bvid 换算）、草案 02（编号策略、`episode_number`、统一代码表、废弃 OVERWRITE）、草案 03（代码表）、ADR-003（代理密码）、ADR-008（界面偏好由 GUI 存储） |
| [R2](R2-signal-event-mapping.md) | signal_bus 信号 → 3.x Event 映射 | 共 35 个信号，新增 11 个事件；任务调度与"全部完成"的判定要从 GUI 收回到 core；事件补充为四类；封套增加 `operation_id`；缺少 `media.*` 接口 | ADR-006（用例清单、事件模型）、草案 01（事件 payload）、草案 03（`AwaitingDecision`） |
| [R3](R3-live-recording-v1.md) | 1.x 直播录制实现 | 1.x 前后有两代实现，最后一代直接写 HTTP-FLV；缺少重连、开播检测和弹幕录制；直播功能在 2.x 的 `045be665` 中被移除，没有找到移除原因的记录；列出了 Source 抽象需要预留的 L1–L14 项能力 | ADR-005（FFmpeg 组件说明） |
| [R4](R4-dependencies-licenses.md) | 依赖与许可证对照 | 依赖图中没有 OpenSSL；7 个 MPL-2.0 包按 crate 设例外；`refinery` 与 rusqlite 冲突，改用 `rusqlite_migration`；tauri-specta 只有 RC 版；`ttf-parser` 停止维护，改用 skrifa；`directories` 已归档，改用 `dirs`；不使用 verhub-sdk；FFmpeg 推断为 GPL-2.0-or-later | ADR-002/003/004/005/008、Plan 第 9.4 节 |
| [R5](R5-api-catalog.md) | B 站接口目录与禁用关键字初稿 | 共 49 个接口；没有发现违反 R1–R6 的情况；取流接口实际有 5 种；2.x 遇到风控错误会重试，这与 ADR-003 冲突 | ADR-003（按错误码分别处理）、Plan 第 4 节、ADR-000（禁用关键字初稿） |
| [R6](R6-open-items-check.md) | 待确认项复核与标识核实 | #494 已满足；#486 根因未能复现，给出了 7 条验收标准；#509 和 #507 合入 main 后会自动关闭；Windows 上 1.x 与 2.x 共用 AppId；2.x 的 macOS 应用包名是 `Bili23-Downloader.app`；WebView2 的数据目录位于缓存根目录下 | Plan 第 6.2、6.4、9.4 节，ADR-002 |
| [R7](R7-perf-baseline-v2.22.md) | 2.22 性能基线（P0） | 冷启动中位数 1.43 s、常驻 181 MB；core 解析 1282 集 0.049 s；已完成列表首批 2.4 ms；1080p 10 分钟合并 0.4～0.6 s。2.22 的 1600 任务长测（约 78 分钟）与下载吞吐见 §2.5、§2.6；3.x 的对照结果见 §5（1600 任务经代理 2 小时长测未测，推迟事项 MAN-03） | Plan 第 4 节、P3 / P5 验收 |

> 2026-12-04：R1～R7 都按 2.x 的冻结点 `492b87eb` 写成，正文保留原样。3.x 的对照基准现在是 v2.22.0（2.x 的最后一个版本），两者之间的改动见 porting-ledger 第 22～29 行；R1、R2、R5、R6、R7 的表头已注明，R6 文末补上了 v2.22.0 发布后的核对结果。

另见 [porting-ledger](../porting-ledger.md)：逐个对照 2.x 的修复与 3.x 的待办，以及 3.x 有意与 2.x 不同的行为（有意差异，D1 起编号，持续增加）。

> 2026-11-28 的决定：R5 第 8.2 节的"夜间冒烟"方案改为**在本地手动运行**，不在 CI 中设定时任务（ADR-007）。

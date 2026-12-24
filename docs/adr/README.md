# 架构决策记录（ADR）

这里记录 Bili23 Downloader 3.x（代号 Next）的架构决策。每份 ADR 回答四个问题：为什么要做这个决定、决定是什么、考虑过哪些替代方案、会带来什么后果。

- 总体规划见 [../00-refactor-research-plan.md](../00-refactor-research-plan.md)（下文简称 Plan）。
- ADR 一经"已接受"，不在原文上改写结论。要推翻时，新开一份 ADR 并标注"取代 ADR-xxx"，原 ADR 的状态改为"已被取代"。
- 状态取值：
  - **提议**：草案，等待评审。
  - **已接受**：结论已定。
  - **部分接受**：一部分条目已定，其余待确认，正文中逐条标注。
  - **已被取代**：由更新的 ADR 替代。
- 部分取代：新 ADR 只取代旧 ADR 的某几条时，旧 ADR 保持原状态，在文件头注明"§x 第 n 条由 ADR-yyy 取代"（例如 ADR-005）。
- 已接受的 ADR 需要补充实现细节或更正与实现的出入时，不改原文，在文末追加"Pn 落地的细节"或"文档核对注记"一节。STATUS 第 3 节的待定事项（W 项）定下后的结论、阶段合并后的补丁，同样以追加节记录（例如 ADR-006 的"W21 的结论""P4 合并后的补丁"）；追加节可以细化或局部修订上文，以追加节与源码为准。要整体推翻某条结论，仍然新开 ADR。注记一律放在文末，不插在正文中。

## 索引

| 编号 | 标题 | 状态 | 依据 |
|---|---|---|---|
| [ADR-000](ADR-000-compliance.md) | 合规原则与红线 | 已接受（R1–R6 全部采纳） | 补充 7 |
| [ADR-001](ADR-001-coexistence-and-oracle.md) | 共存路线 D 与行为对照范围 | 已接受 | 补充 3/4/5、Plan 9.1 |
| [ADR-002](ADR-002-identity-and-data.md) | 应用标识、数据目录，以及不继承 2.x 数据 | 已接受（含 Windows 便携版） | 补充 4、P0-1、P1-15、P1-16 |
| [ADR-003](ADR-003-runtime-http-storage.md) | 异步运行时、HTTP 与存储栈 | 已接受（2026-11-29；时间库用 jiff，迁移库用 rusqlite_migration，手动代理只做 HTTP，风控错误按错误码分别处理） | Plan A5、#509 |
| [ADR-004](ADR-004-workspace-and-dependency-rules.md) | Workspace 布局、crate 划分与依赖规则 | 已接受（2026-11-29，含 P0 落地细节） | Plan 7.2/7.3 |
| [ADR-005](ADR-005-platforms-and-artifacts.md) | 平台、产物与签名矩阵 | 已接受（2026-11-29，含签名流程与 P0 实测结果；§3 第 5 条由 ADR-009 取代） | P0-3、签名试运行 |
| [ADR-006](ADR-006-core-api-and-errors.md) | Core API 形态（Command / Query / Event）与错误码 | 已接受（2026-11-29；进度事件频率等待定项按阶段确定；文末有 P2～P4 落地的细节、W21 与 W22 的结论、P4 合并后的补丁，其中 W21-b 局部修订了 §1、§3） | Plan 7.7、9.3 |
| [ADR-007](ADR-007-repository-and-branching.md) | 仓库与分支策略 | 已接受 | P0-2 |
| [ADR-008](ADR-008-frontend-stack.md) | 前端技术栈 | 部分接受（React 与 Fluent UI 已定，其余库为提议） | P1-8 |
| [ADR-009](ADR-009-local-tests-and-fixtures.md) | 测试数据只留在本地，CI 只做静态检查 | 已接受（2026-11-30；取代 ADR-005 §3 第 5 条） | 半期审计 |
| [ADR-010](ADR-010-mcp-server.md) | MCP 服务器：运行方式、传输与安全边界 | 已接受（2026-12-24；修订 Plan P0-4） | Plan P0-4、P7-mcp 清单 |

## 模板

```markdown
# ADR-xxx 标题

| 项 | 内容 |
|---|---|
| 状态 | 提议 / 已接受 / 部分接受 / 已被取代（由 ADR-yyy） |
| 日期 | YYYY-MM-DD |
| 关联 | Plan 章节、issue、其他 ADR |

## 背景
## 决策
## 考虑过的替代方案
## 后果
## 验证方式（怎么判断这个决策在执行中成立）
## 待定事项
```

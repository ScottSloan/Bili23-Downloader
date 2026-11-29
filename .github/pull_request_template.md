## 概要

<!-- 这个 PR 做了什么、为什么。关联的 issue / ADR / 设计草案 -->

## 验证

<!-- 跑了哪些检查、怎么验证的 -->

- [ ] `cargo fmt --all --check`、`cargo clippy`、`cargo nextest run`
- [ ] `cargo xtask check-deps`、`cargo xtask check-compliance`、`cargo deny check`

## 合规自查（ADR-000）

- [ ] 我确认本 PR 不涉及 ADR-000 的红线 R1～R6
- [ ] 是否新增接口调用：否 / 是（是则列出端点，并确认属于 Web 端接口、已登记到接口目录）
- [ ] 是否访问他人数据：否 / 是（是则说明访问的是公开数据）
- [ ] 不包含真实的 Cookie、令牌、账号信息或用户数据

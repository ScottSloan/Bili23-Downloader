## 概要

<!-- 这个 PR 做了什么、为什么。关联的 issue / ADR / 设计草案 -->

## 验证

<!-- 跑了哪些检查、怎么验证的 -->

- [ ] CONTRIBUTING 第 4 节的静态检查：`cargo fmt --all --check`；`cargo clippy --workspace --all-targets --locked -- -D warnings`；`cargo clippy -p bili23-cli --features dev --all-targets --locked -- -D warnings`（CI 每次都跑）；`cargo doc --workspace --no-deps --locked`（`RUSTDOCFLAGS=-D warnings`）
- [ ] `cargo xtask check-deps`、`cargo xtask check-compliance`、`cargo xtask check-endpoints`、`cargo deny check`
- [ ] 本机测试（CI 不运行测试，ADR-009）：与改动相关的 `cargo nextest run`；阶段收尾的 PR 写明在主检出目录运行 `cargo xtask pre-release --skip-realfs` 的结果

## 合规自查（ADR-000）

- [ ] 我确认本 PR 不涉及 ADR-000 的红线 R1～R6
- [ ] 是否新增接口调用：否 / 是（是则列出端点，并确认属于 Web 端接口、已登记到接口目录）
- [ ] 是否访问他人数据：否 / 是（是则说明访问的是公开数据）
- [ ] 不包含真实的 Cookie、令牌、账号信息或用户数据

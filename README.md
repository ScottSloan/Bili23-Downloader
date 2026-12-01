# Bili23 Downloader 3.x（代号 Next）

> **开发中，尚不可用。** 正式版请使用 2.x：见本仓库的 [`main`](https://github.com/ScottSloan/Bili23-Downloader/tree/main) 分支与 [Releases](https://github.com/ScottSloan/Bili23-Downloader/releases)。

`next` 分支是 Bili23 Downloader 3.x 的开发主线，用 Rust + Tauri 2 + React 重写。它与 2.x 的历史相互独立，不影响 2.x 的开发与发布。

- 进度看板：[STATUS.md](STATUS.md)
- 总体规划：[docs/00-refactor-research-plan.md](docs/00-refactor-research-plan.md)
- 架构决策：[docs/adr/](docs/adr/)
- 命令行（CLI alpha，只供内部试用，需从源码构建）：[docs/cli.md](docs/cli.md)
- 参与贡献：[CONTRIBUTING.md](CONTRIBUTING.md)

3.x 不迁移 2.x 的配置与数据，设计上可以与 2.x 并存安装（在 P5 验收）。

## 合规

本项目只获取登录账号在 Web 端本来就能播放的内容和清晰度。不接入 TV 端接口，不做去水印，不绕过付费、会员、地区限制或 DRM。详见 [ADR-000](docs/adr/ADR-000-compliance.md)。

## 许可证

[GPL-3.0](LICENSE)

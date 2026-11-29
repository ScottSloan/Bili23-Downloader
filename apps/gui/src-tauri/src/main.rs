//! Bili23 Downloader Next 的图形界面。
//!
//! P0 阶段只是一个空窗口，用来验证三平台构建、打包、签名与公证流程（ADR-005）。
//! 正式界面在 P5 实现，前端改用 React + Fluent UI（ADR-008）。

// 发布版在 Windows 上不弹出控制台窗口
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("Tauri 运行失败");
}

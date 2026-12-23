//! 系统的界面语言。

/// 系统设置的首选语言标签（例如 `zh-CN`）；取不到时为 `None`。
pub fn system_locale() -> Option<String> {
    sys_locale::get_locale()
}

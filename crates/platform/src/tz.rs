//! 本地时区（W3）：命名引擎的时间变量默认按系统本地时区渲染。系统时区由这里读取后作为
//! `jiff::tz::TimeZone` 传给 `bili23-naming`（naming 自身不做 IO，D2）。

use jiff::tz::TimeZone;

/// 系统本地时区；读取失败时退回 UTC（并由调用方记录日志）。
///
/// # Errors
///
/// 读取失败时返回 `Err(UTC)`，调用方可以直接使用其中的 UTC，并记录日志。
pub fn local_time_zone() -> Result<TimeZone, TimeZone> {
    TimeZone::try_system().map_err(|_| TimeZone::UTC)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_tz_is_usable() {
        let tz = local_time_zone().unwrap_or_else(|utc| utc);
        // 无论系统时区是什么，换算都不应失败
        let ts = jiff::Timestamp::from_second(1_772_841_600).unwrap();
        let dt = tz.to_datetime(ts);
        assert_eq!(dt.year(), 2026);
    }
}

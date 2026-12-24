//! 恢复窗口位置前的校正：上次用的显示器可能已经拔掉，或者改了分辨率、缩放，照搬会让窗口落到屏幕外。

use serde::{Deserialize, Serialize};

/// 窗口普通状态下的位置与大小（物理像素）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowState {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub maximized: bool,
}

/// 显示器的可用区域（物理像素，不含任务栏）。
#[derive(Debug, Clone, Copy)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// 标题栏的高度：窗口能不能拖回来，只看这一条露出多少。
const TITLE_HEIGHT: u32 = 40;
/// 标题栏至少要露出的宽与高。
const MIN_VISIBLE: (i64, i64) = (160, 20);

/// 两段区间重叠的长度。
fn overlap(a: i32, a_len: u32, b: i32, b_len: u32) -> i64 {
    let (a, b) = (i64::from(a), i64::from(b));
    (a + i64::from(a_len)).min(b + i64::from(b_len)) - a.max(b)
}

/// 校正后的位置：标题栏还在某个显示器里、大小也放得下时原样返回；否则缩到放得下，在 `areas` 的第一个
/// （主显示器）中居中。没有显示器信息或记录无效时返回 `None`，用默认的位置与大小。
pub fn fit(saved: WindowState, areas: &[Area]) -> Option<WindowState> {
    if saved.width == 0 || saved.height == 0 {
        return None;
    }
    let reachable = areas.iter().any(|a| {
        saved.width <= a.width
            && saved.height <= a.height
            && overlap(saved.x, saved.width, a.x, a.width) >= MIN_VISIBLE.0
            && overlap(saved.y, TITLE_HEIGHT, a.y, a.height) >= MIN_VISIBLE.1
    });
    if reachable {
        return Some(saved);
    }
    let a = areas.first()?;
    let (width, height) = (saved.width.min(a.width), saved.height.min(a.height));
    let center = |start: i32, len: u32| start.saturating_add(i32::try_from(len / 2).unwrap_or(0));
    Some(WindowState {
        x: center(a.x, a.width - width),
        y: center(a.y, a.height - height),
        width,
        height,
        ..saved
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIMARY: Area = Area {
        x: 0,
        y: 0,
        width: 1920,
        height: 1040,
    };
    /// 主显示器左边的一块，坐标是负的
    const LEFT: Area = Area {
        x: -2560,
        y: -200,
        width: 2560,
        height: 1400,
    };

    fn at(x: i32, y: i32, width: u32, height: u32) -> WindowState {
        WindowState {
            x,
            y,
            width,
            height,
            maximized: true,
        }
    }

    #[test]
    fn reachable_windows_stay_put() {
        for s in [
            at(100, 100, 1280, 800),
            at(-8, 0, 960, 1040),
            // 右半边、下半边在屏幕外，标题栏还拖得到
            at(1700, 900, 1280, 800),
        ] {
            assert_eq!(fit(s, &[PRIMARY]), Some(s));
        }
        let s = at(-2000, 0, 2000, 1200);
        assert_eq!(fit(s, &[PRIMARY, LEFT]), Some(s));
    }

    #[test]
    fn lost_windows_return_to_the_primary_monitor() {
        // 左边的显示器拔掉了；标题栏在屏幕上方；只露出一条边
        for s in [
            at(-2000, 0, 1280, 800),
            at(100, -30, 1280, 800),
            at(1900, 100, 1280, 800),
            at(100, 1035, 1280, 800),
        ] {
            assert_eq!(fit(s, &[PRIMARY]), Some(at(320, 120, 1280, 800)));
        }
        // 比屏幕还大（换成了低分辨率）：关闭按钮会在屏幕外，缩小
        assert_eq!(
            fit(at(0, 0, 2500, 1300), &[PRIMARY]),
            Some(at(0, 0, 1920, 1040))
        );
        assert_eq!(
            fit(at(i32::MAX, i32::MIN, 1280, 800), &[PRIMARY]),
            Some(at(320, 120, 1280, 800))
        );
    }

    #[test]
    fn useless_records_are_dropped() {
        assert_eq!(fit(at(0, 0, 0, 800), &[PRIMARY]), None);
        assert_eq!(fit(at(0, 0, 1280, 800), &[]), None);
    }
}

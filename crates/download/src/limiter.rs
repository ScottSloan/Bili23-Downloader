//! 全局限速（令牌桶，对应 2.x `downloader.py:37-79` 的 `TokenBucket`）。作用于全部点播任务；
//! 直播录制以后不受它约束（R3 §6.4 L9）。

use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug)]
struct State {
    rate: Option<f64>,
    tokens: f64,
    last: Instant,
}

/// 令牌桶：速率单位为字节每秒，突发容量为 1 秒的量。
#[derive(Debug)]
pub struct RateLimiter {
    state: Mutex<State>,
}

impl RateLimiter {
    /// 新建；`rate` 为 `None` 表示不限速。
    pub fn new(rate: Option<f64>) -> Self {
        Self {
            state: Mutex::new(State {
                rate: rate.filter(|r| *r > 0.0),
                tokens: rate.unwrap_or(0.0).max(0.0),
                last: Instant::now(),
            }),
        }
    }

    /// 运行中修改速率。
    pub fn set_rate(&self, rate: Option<f64>) {
        let mut st = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.rate = rate.filter(|r| *r > 0.0);
        st.tokens = st.tokens.min(st.rate.unwrap_or(0.0));
        st.last = Instant::now();
    }

    /// 当前速率。
    pub fn rate(&self) -> Option<f64> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .rate
    }

    /// 消耗 `n` 字节的令牌；不够时等待。允许欠账（一次取的量可以超过桶容量），欠多少等多久。
    #[allow(clippy::cast_precision_loss)] // 字节数远小于 2^52
    pub async fn acquire(&self, n: usize) {
        let wait = {
            let mut st = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let Some(rate) = st.rate else {
                return;
            };
            let now = Instant::now();
            let elapsed = now.duration_since(st.last).as_secs_f64();
            st.last = now;
            st.tokens = (st.tokens + elapsed * rate).min(rate);
            st.tokens -= n as f64;
            if st.tokens >= 0.0 {
                return;
            }
            Duration::from_secs_f64(-st.tokens / rate)
        };
        tokio::time::sleep(wait).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn limits_rate() {
        let lim = RateLimiter::new(Some(1000.0));
        let t = tokio::time::Instant::now();
        // 桶满：先拿 1000 不用等；再拿 3000 要欠 3 秒
        lim.acquire(1000).await;
        lim.acquire(3000).await;
        let waited = t.elapsed();
        assert!(waited >= Duration::from_millis(2900), "{waited:?}");
        lim.set_rate(None);
        assert_eq!(lim.rate(), None);
        let t = tokio::time::Instant::now();
        lim.acquire(1 << 30).await;
        assert!(t.elapsed() < Duration::from_millis(1));
        lim.set_rate(Some(-1.0));
        assert_eq!(lim.rate(), None);
        assert_eq!(RateLimiter::new(Some(0.0)).rate(), None);
    }
}

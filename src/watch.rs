//! Foreground watch loop for reconnecting the campus network.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tracing::{debug, error, info, warn};

use crate::client::CampusLoginClient;
use crate::error::LoginError;

/// Continuously monitor network state and reconnect when needed.
pub struct WatchRunner {
    client: CampusLoginClient,
    running: Arc<AtomicBool>,
}

impl WatchRunner {
    /// Create a new watch runner.
    ///
    /// # Panics
    ///
    /// Panics if the Ctrl+C signal handler cannot be set.
    #[must_use]
    pub fn new(client: CampusLoginClient) -> Self {
        let running = Arc::new(AtomicBool::new(true));

        let running_clone = running.clone();
        ctrlc::set_handler(move || {
            info!("收到退出信号，正在停止 watch 模式。");
            running_clone.store(false, Ordering::SeqCst);
        })
        .expect("无法设置信号处理器");

        Self { client, running }
    }

    /// Run the watch loop.
    ///
    /// # Errors
    ///
    /// Returns `LoginError` if the watch loop encounters a fatal error.
    pub fn run(&mut self) -> Result<(), LoginError> {
        info!("watch 模式已启动");
        info!("检测间隔: {} 秒", self.client.config.check_interval);
        info!("检测 URL: {}", self.client.config.check_url);

        let mut consecutive_failures = 0u32;

        while self.running.load(Ordering::SeqCst) {
            if self.client.check_internet(5) {
                consecutive_failures = 0;
                debug!("网络正常");
            } else {
                consecutive_failures += 1;
                warn!("网络检测失败（连续 {consecutive_failures} 次）");
                if consecutive_failures >= 2 {
                    info!("检测到网络断开，尝试重新登录");
                    match self.client.login_with_retry() {
                        Ok(true) => {
                            consecutive_failures = 0;
                            info!("重新登录成功");
                        }
                        Ok(false) => {
                            error!("重新登录失败，将继续监控");
                        }
                        Err(e) => {
                            error!("重新登录失败: {e}，将继续监控");
                        }
                    }
                }
            }

            for _ in 0..self.client.config.check_interval {
                if !self.running.load(Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        }

        info!("watch 模式已退出");
        Ok(())
    }
}

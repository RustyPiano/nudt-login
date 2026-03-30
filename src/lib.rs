//! 校园网自动登录工具
//!
//! 适用于 Eportal 动态公钥认证流程的校园网登录工具。

pub mod cli;
pub mod client;
pub mod config;
pub mod error;
pub mod security;
pub mod watch;

pub use client::CampusLoginClient;
pub use config::Config;
pub use error::LoginError;

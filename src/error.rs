use std::path::PathBuf;

/// Unified error type for nudt-login operations.
#[derive(Debug, thiserror::Error)]
pub enum LoginError {
    #[error("网络请求失败: {0}")]
    Network(#[from] reqwest::Error),

    #[error("配置解析失败: {0}")]
    Config(String),

    #[error("配置文件权限不安全: {path:?}, 权限 {mode:o}")]
    InsecureConfigPermissions { path: PathBuf, mode: u32 },

    #[error("RSA 加密失败: {0}")]
    Encryption(String),

    #[error("登录失败: {message}")]
    LoginFailed { message: String },

    #[error("未找到登录页面")]
    LoginPageNotFound,

    #[error("pageInfo 缺少 publicKeyModulus")]
    MissingPublicKey,

    #[error("JSON 解析失败: {0}")]
    Json(#[from] serde_json::Error),

    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),

    #[error("gzip 解压失败: {0}")]
    Gzip(String),

    #[error("当前未在线，无需退出")]
    NotOnline,
}

//! Configuration loading and validation.

use std::collections::HashMap;
use std::env;
use std::path::{Path, PathBuf};

use crate::error::LoginError;

const DEFAULT_TRIGGER_URL: &str = "http://172.16.128.139/";
const DEFAULT_INTERNET_CHECK_URL: &str = "https://www.baidu.com";
const DEFAULT_CHECK_INTERVAL: u32 = 30;
const DEFAULT_MAX_RETRIES: u32 = 3;

const ENV_CONFIG_PATH: &str = "NUDT_LOGIN_CONFIG";
const ENV_USERNAME: &str = "NUDT_LOGIN_USERNAME";
const ENV_PASSWORD: &str = "NUDT_LOGIN_PASSWORD";
const ENV_CHECK_URL: &str = "NUDT_LOGIN_CHECK_URL";
const ENV_INTERVAL: &str = "NUDT_LOGIN_INTERVAL";
const ENV_RETRIES: &str = "NUDT_LOGIN_RETRIES";

const CONFIG_TEMPLATE: &str = r"# 校园网自动登录配置文件
# 凭证以明文保存，仅建议在可信设备上使用，并将权限限制为 600。

[credentials]
# username = your_username
# password = your_password

[settings]
# 用于检测是否已联网；默认值通常够用
check_url = https://www.baidu.com

# watch 模式下的检测间隔（秒）
check_interval = 30

# 登录失败时的最大重试次数
max_retries = 3
";

/// Resolved runtime configuration.
#[derive(Debug, Clone)]
pub struct Config {
    pub username: String,
    pub password: String,
    pub check_url: String,
    pub check_interval: u32,
    pub max_retries: u32,
    pub trigger_url: String,
    pub config_path: PathBuf,
}

impl Config {
    /// Load configuration from CLI args, environment variables, and config file.
    ///
    /// # Errors
    ///
    /// Returns `LoginError::Config` if the configuration is invalid.
    /// Returns `LoginError::InsecureConfigPermissions` if the config file has insecure permissions.
    /// Returns `LoginError::Io` if there are I/O errors reading the config file.
    pub fn load(
        cli_username: Option<&str>,
        cli_password: Option<&str>,
        cli_check_url: Option<&str>,
        cli_check_interval: Option<u32>,
        cli_max_retries: Option<u32>,
        config_path: Option<&str>,
    ) -> Result<Self, LoginError> {
        let config_path = resolve_config_path(config_path);
        let file_values = read_config_file(&config_path)?;
        let env_values = read_env();

        let username = cli_username
            .map(String::from)
            .or(env_values.get("username").cloned())
            .or(file_values.get("username").cloned())
            .unwrap_or_default();

        let password = cli_password
            .map(String::from)
            .or(env_values.get("password").cloned())
            .or(file_values.get("password").cloned())
            .unwrap_or_default();

        let check_url = cli_check_url
            .map(String::from)
            .or(env_values.get("check_url").cloned())
            .or(file_values.get("check_url").cloned())
            .unwrap_or_else(|| DEFAULT_INTERNET_CHECK_URL.to_string());

        let check_interval = cli_check_interval
            .or(env_values
                .get("check_interval")
                .and_then(|s| s.parse().ok()))
            .or(file_values
                .get("check_interval")
                .and_then(|s| s.parse().ok()))
            .unwrap_or(DEFAULT_CHECK_INTERVAL);

        let max_retries = cli_max_retries
            .or(env_values.get("max_retries").and_then(|s| s.parse().ok()))
            .or(file_values.get("max_retries").and_then(|s| s.parse().ok()))
            .unwrap_or(DEFAULT_MAX_RETRIES);

        if check_interval == 0 {
            return Err(LoginError::Config("检测间隔必须是正整数".to_string()));
        }
        if max_retries == 0 {
            return Err(LoginError::Config("最大重试次数必须是正整数".to_string()));
        }

        // Check config file permissions if password is stored there
        if file_values.contains_key("password") {
            check_config_permissions(&config_path)?;
        }

        Ok(Self {
            username,
            password,
            check_url,
            check_interval,
            max_retries,
            trigger_url: DEFAULT_TRIGGER_URL.to_string(),
            config_path,
        })
    }

    /// Create a starter configuration file.
    ///
    /// # Errors
    ///
    /// Returns `LoginError::Config` if the config file already exists and `force` is false.
    /// Returns `LoginError::Io` if there are I/O errors creating the file.
    pub fn init_config(path: Option<&str>, force: bool) -> Result<PathBuf, LoginError> {
        let config_path = resolve_config_path(path);
        if config_path.exists() && !force {
            return Err(LoginError::Config(format!(
                "配置文件已存在: {}。如需覆盖，请使用 --force。",
                config_path.display()
            )));
        }

        if let Some(parent) = config_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        std::fs::write(&config_path, CONFIG_TEMPLATE)?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = std::fs::Permissions::from_mode(0o600);
            let _ = std::fs::set_permissions(&config_path, perms);
        }

        Ok(config_path)
    }
}

fn resolve_config_path(cli_path: Option<&str>) -> PathBuf {
    if let Some(path) = cli_path {
        return PathBuf::from(path);
    }
    if let Ok(path) = env::var(ENV_CONFIG_PATH) {
        return PathBuf::from(path);
    }
    dirs_home().join(".nudt_login.conf")
}

fn dirs_home() -> PathBuf {
    env::var("HOME")
        .or_else(|_| env::var("USERPROFILE"))
        .map_or_else(|_| PathBuf::from("."), PathBuf::from)
}

fn read_config_file(path: &Path) -> Result<HashMap<String, String>, LoginError> {
    if !path.exists() {
        return Ok(HashMap::new());
    }

    let content = std::fs::read_to_string(path)?;
    let mut credentials: HashMap<String, String> = HashMap::new();
    let mut settings: HashMap<String, String> = HashMap::new();
    let mut current_section = "";

    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            current_section = &line[1..line.len() - 1];
            continue;
        }

        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim().to_string();
            let value = value.trim().to_string();
            if !value.is_empty() {
                match current_section {
                    "credentials" => {
                        credentials.insert(key, value);
                    }
                    "settings" => {
                        settings.insert(key, value);
                    }
                    _ => {}
                }
            }
        }
    }

    let mut result = HashMap::new();
    for (k, v) in credentials {
        result.insert(k, v);
    }
    for (k, v) in settings {
        result.insert(k, v);
    }
    Ok(result)
}

fn read_env() -> HashMap<String, String> {
    let mut result = HashMap::new();

    if let Ok(v) = env::var(ENV_USERNAME) {
        if !v.trim().is_empty() {
            result.insert("username".to_string(), v);
        }
    }
    if let Ok(v) = env::var(ENV_PASSWORD) {
        if !v.trim().is_empty() {
            result.insert("password".to_string(), v);
        }
    }
    if let Ok(v) = env::var(ENV_CHECK_URL) {
        if !v.trim().is_empty() {
            result.insert("check_url".to_string(), v);
        }
    }
    if let Ok(v) = env::var(ENV_INTERVAL) {
        if !v.trim().is_empty() {
            result.insert("check_interval".to_string(), v);
        }
    }
    if let Ok(v) = env::var(ENV_RETRIES) {
        if !v.trim().is_empty() {
            result.insert("max_retries".to_string(), v);
        }
    }

    result
}

#[cfg(unix)]
fn check_config_permissions(path: &Path) -> Result<(), LoginError> {
    use std::os::unix::fs::PermissionsExt;

    let metadata = std::fs::metadata(path)?;
    let mode = metadata.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(LoginError::InsecureConfigPermissions {
            path: path.to_path_buf(),
            mode,
        });
    }
    Ok(())
}

#[cfg(not(unix))]
fn check_config_permissions(_path: &Path) -> Result<(), LoginError> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    mod resolve_config_path {
        use super::*;

        #[test]
        fn should_use_cli_path_when_provided() {
            let result = resolve_config_path(Some("/custom/path.conf"));
            assert_eq!(result, PathBuf::from("/custom/path.conf"));
        }
    }

    mod read_config_file {
        use super::*;

        #[test]
        fn should_return_empty_for_nonexistent_file() {
            let result = read_config_file(Path::new("/nonexistent/path.conf"));
            assert!(result.is_ok());
            assert!(result.unwrap().is_empty());
        }
    }
}

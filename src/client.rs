//! Core network client for the Eportal login flow.

use std::io::Read;

use regex::Regex;
use reqwest::blocking::Client;
use tracing::{debug, info, warn};

use crate::config::Config;
use crate::error::LoginError;
use crate::security::encrypt_password;

/// Campus network login client.
pub struct CampusLoginClient {
    pub config: Config,
    client: Client,
    last_user_index: Option<String>,
}

impl CampusLoginClient {
    /// Create a new client with the given configuration.
    #[must_use]
    pub fn new(config: Config) -> Self {
        let client = Client::builder()
            .gzip(true)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_default();

        Self {
            config,
            client,
            last_user_index: None,
        }
    }

    /// Check whether the configured probe URL is reachable.
    pub fn check_internet(&self, timeout: u64) -> bool {
        match self
            .client
            .get(&self.config.check_url)
            .timeout(std::time::Duration::from_secs(timeout))
            .send()
        {
            Ok(response) => response.status().is_success(),
            Err(e) => {
                debug!("网络检测失败: {}", e);
                false
            }
        }
    }

    /// Execute the full login flow.
    ///
    /// # Errors
    ///
    /// Returns `LoginError` if the login process fails.
    pub fn login(&mut self) -> Result<bool, LoginError> {
        info!("开始校园网登录");
        debug!("用户名: {}", mask_value(&self.config.username));

        let login_page_url = self.get_login_page_url()?;
        let parsed_url = url::Url::parse(&login_page_url)
            .map_err(|e| LoginError::Config(format!("URL 解析失败: {e}")))?;

        let query_params: HashMap<String, String> = parsed_url.query_pairs().into_owned().collect();

        let query_string = parsed_url.query().unwrap_or("").to_string();
        let mac_address = query_params
            .get("mac")
            .ok_or_else(|| LoginError::Config("登录页参数缺少 mac".to_string()))?;
        let service = query_params.get("service").cloned().unwrap_or_default();

        debug!("已解析登录页查询串，mac: {}", mask_value(mac_address));

        // Get page info for public key
        let page_info = self.get_page_info(&login_page_url, &query_string)?;
        let public_key_modulus = page_info
            .get("publicKeyModulus")
            .and_then(|v| v.as_str())
            .ok_or(LoginError::MissingPublicKey)?;
        let public_key_exponent = page_info
            .get("publicKeyExponent")
            .and_then(|v| v.as_str())
            .unwrap_or("10001");

        info!("正在加密密码");
        let encrypted_password = encrypt_password(
            &self.config.password,
            public_key_exponent,
            public_key_modulus,
            mac_address,
        )?;

        // Submit login
        let (success, message) = self.submit_login(
            &login_page_url,
            &query_string,
            &encrypted_password,
            &service,
        )?;

        if success {
            info!("登录成功");
            if !message.is_empty() && message != "登录成功" {
                debug!("登录消息: {}", message);
            }
            return Ok(true);
        }

        Err(LoginError::LoginFailed { message })
    }

    /// Retry login with exponential backoff.
    ///
    /// # Errors
    ///
    /// Returns `LoginError` if all retry attempts fail.
    pub fn login_with_retry(&mut self) -> Result<bool, LoginError> {
        for attempt in 1..=self.config.max_retries {
            info!("登录尝试 {attempt}/{}", self.config.max_retries);
            if let Ok(true) = self.login() {
                std::thread::sleep(std::time::Duration::from_secs(2));
                if self.check_internet(5) {
                    info!("登录后网络验证成功");
                    return Ok(true);
                }
                warn!("登录成功但网络验证尚未通过，稍后再试一次。");
                std::thread::sleep(std::time::Duration::from_secs(3));
                if self.check_internet(5) {
                    info!("延迟复检成功");
                    return Ok(true);
                }
            }

            if attempt < self.config.max_retries {
                let wait_time = 2u64.pow(attempt);
                info!("等待 {wait_time} 秒后重试");
                std::thread::sleep(std::time::Duration::from_secs(wait_time));
            }
        }

        Err(LoginError::LoginFailed {
            message: format!(
                "登录失败，已重试 {} 次。建议使用 `nudt-login doctor` 检查配置和网络环境。",
                self.config.max_retries
            ),
        })
    }

    /// Log out the current campus network session.
    ///
    /// # Errors
    ///
    /// Returns `LoginError` if the logout process fails.
    pub fn logout(&mut self, user_index: Option<&str>) -> Result<bool, LoginError> {
        info!("开始校园网退出登录");

        let resolved_user_index = if let Some(idx) = user_index {
            idx.to_string()
        } else if let Some(idx) = self.discover_user_index()? {
            idx
        } else {
            info!("当前未检测到在线会话，无需退出。");
            return Ok(true);
        };

        // Try to get online user info
        let info = self.get_online_user_info(&resolved_user_index)?;
        if let Some(result) = info.get("result").and_then(|v| v.as_str()) {
            if result != "success" {
                let message = info
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("获取在线状态失败");
                if looks_like_not_online(message) {
                    info!("当前未检测到在线会话，无需退出。");
                    return Ok(true);
                }
                return Err(LoginError::LoginFailed {
                    message: message.to_string(),
                });
            }
        }

        info!("检测到在线会话，正在提交退出请求。");
        let payload = self.post_interface_json("logout", &[("userIndex", &resolved_user_index)])?;

        if let Some(result) = payload.get("result").and_then(|v| v.as_str()) {
            if result == "success" {
                let message = payload
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("下线成功");
                info!("{}", message);
                self.last_user_index = None;
                return Ok(true);
            }

            let message = payload
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("退出登录失败");
            if looks_like_not_online(message) {
                info!("当前未检测到在线会话，无需退出。");
                return Ok(true);
            }
            return Err(LoginError::LoginFailed {
                message: message.to_string(),
            });
        }

        Err(LoginError::LoginFailed {
            message: "退出登录失败，无法解析响应".to_string(),
        })
    }

    fn get_login_page_url(&self) -> Result<String, LoginError> {
        info!("正在访问认证触发地址");
        debug!("认证触发地址: {}", self.config.trigger_url);

        let response = self
            .client
            .get(&self.config.trigger_url)
            .timeout(std::time::Duration::from_secs(15))
            .send()?;

        // Check all redirect URLs
        let mut urls = Vec::new();
        urls.push(response.url().to_string());

        if let Some(location) = response.headers().get("Location") {
            if let Ok(loc) = location.to_str() {
                urls.push(loc.to_string());
            }
        }

        // Check body for redirect
        let body = decode_response(response)?;
        if let Some(redirect) = extract_redirect_url(&body) {
            urls.push(redirect);
        }

        for url in &urls {
            if looks_like_login_page_url(url) {
                info!("已发现登录页面");
                return Ok(url.clone());
            }
        }

        Err(LoginError::LoginPageNotFound)
    }

    fn get_page_info(
        &self,
        login_page_url: &str,
        query_string: &str,
    ) -> Result<serde_json::Value, LoginError> {
        info!("正在获取 pageInfo 公钥信息");

        let url = format!("{login_page_url}/eportal/InterFace.do?method=pageInfo");
        let response = self
            .client
            .post(&url)
            .header(
                "Content-Type",
                "application/x-www-form-urlencoded; charset=UTF-8",
            )
            .header("Referer", login_page_url)
            .body(format!("queryString={}", urlencoding::encode(query_string)))
            .timeout(std::time::Duration::from_secs(15))
            .send()?;

        let body = decode_response(response)?;
        let payload: serde_json::Value = serde_json::from_str(&body)?;
        Ok(payload)
    }

    fn submit_login(
        &self,
        login_page_url: &str,
        query_string: &str,
        encrypted_password: &str,
        service: &str,
    ) -> Result<(bool, String), LoginError> {
        info!("正在提交登录请求");

        let url = format!("{login_page_url}/eportal/InterFace.do?method=login");
        let body = format!(
            "userId={}&password={}&service={}&queryString={}&operatorPwd=&operatorUserId=&validcode=&passwordEncrypt=true",
            urlencoding::encode(&self.config.username),
            urlencoding::encode(encrypted_password),
            urlencoding::encode(service),
            urlencoding::encode(query_string),
        );

        let response = self
            .client
            .post(&url)
            .header(
                "Content-Type",
                "application/x-www-form-urlencoded; charset=UTF-8",
            )
            .header("Referer", login_page_url)
            .body(body)
            .timeout(std::time::Duration::from_secs(20))
            .send()?;

        let content = decode_response(response)?;
        debug!("登录响应片段: {}", truncate_text(&content, 160));

        // Try to parse as JSON
        if let Ok(payload) = serde_json::from_str::<serde_json::Value>(&content) {
            if payload.get("result").and_then(|v| v.as_str()) == Some("success") {
                let message = payload
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("登录成功")
                    .to_string();
                return Ok((true, message));
            }
            let message = payload
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("登录失败")
                .to_string();
            return Ok((false, message));
        }

        // Fallback: check text content
        let lowered = content.to_lowercase();
        if lowered.contains("success") || content.contains("成功") {
            return Ok((true, "登录成功（通过响应文本识别）".to_string()));
        }

        Ok((
            false,
            format!(
                "无法识别登录响应。响应片段: {}",
                truncate_text(&content, 80)
            ),
        ))
    }

    fn discover_user_index(&self) -> Result<Option<String>, LoginError> {
        info!("正在发现当前在线会话的 userIndex");

        let response = self
            .client
            .get(&self.config.trigger_url)
            .timeout(std::time::Duration::from_secs(15))
            .send()?;

        let response_url = response.url().to_string();
        let body = decode_response(response)?;

        // Try to find userIndex in URL
        let re_url = Regex::new(r"userIndex=([0-9a-fA-F]+)").unwrap();
        if let Some(captures) = re_url.captures(&response_url) {
            if let Some(idx) = captures.get(1) {
                return Ok(Some(idx.as_str().to_string()));
            }
        }

        // Try to find in body
        let re_body = Regex::new(r#""userIndex"\s*:\s*"([0-9a-fA-F]+)""#).unwrap();
        if let Some(captures) = re_body.captures(&body) {
            if let Some(idx) = captures.get(1) {
                return Ok(Some(idx.as_str().to_string()));
            }
        }

        // Check if it's a login page (not online)
        if looks_like_login_page_url(&response_url) {
            return Ok(None);
        }

        Ok(None)
    }

    fn get_online_user_info(&self, user_index: &str) -> Result<serde_json::Value, LoginError> {
        self.post_interface_json("getOnlineUserInfo", &[("userIndex", user_index)])
    }

    fn post_interface_json(
        &self,
        method: &str,
        data: &[(&str, &str)],
    ) -> Result<serde_json::Value, LoginError> {
        let url = format!(
            "{}/eportal/InterFace.do?method={}",
            self.config.trigger_url, method
        );
        let body: String = data
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("&");

        let response = self
            .client
            .post(&url)
            .header(
                "Content-Type",
                "application/x-www-form-urlencoded; charset=UTF-8",
            )
            .body(body)
            .timeout(std::time::Duration::from_secs(15))
            .send()?;

        let content = decode_response(response)?;
        let payload: serde_json::Value = serde_json::from_str(&content)?;
        Ok(payload)
    }
}

fn decode_response(response: reqwest::blocking::Response) -> Result<String, LoginError> {
    let content_encoding = response
        .headers()
        .get("Content-Encoding")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();

    let raw_bytes = response.bytes()?;

    let payload = if content_encoding == "gzip" {
        let mut decoder = flate2::read::GzDecoder::new(raw_bytes.as_ref());
        let mut decompressed = Vec::new();
        decoder
            .read_to_end(&mut decompressed)
            .map_err(|e| LoginError::Gzip(e.to_string()))?;
        decompressed
    } else {
        raw_bytes.to_vec()
    };

    // Try UTF-8 first, then fallback
    String::from_utf8(payload.clone())
        .or_else(|_| {
            // Simple fallback: lossy conversion
            Ok::<String, std::string::FromUtf8Error>(String::from_utf8_lossy(&payload).to_string())
        })
        .map_err(|e| LoginError::Config(format!("编码错误: {e}")))
}

fn extract_redirect_url(content: &str) -> Option<String> {
    let patterns = [
        r"top\.self\.location\.href='(.*?)'",
        r#"top\.self\.location\.href="(.*?)""#,
        r"location\.href\s*=\s*'(.*?)'",
        r#"location\.href\s*=\s*"(.*?)""#,
    ];

    for pattern in &patterns {
        let re = Regex::new(pattern).ok()?;
        if let Some(captures) = re.captures(content) {
            if let Some(url) = captures.get(1) {
                return Some(url.as_str().to_string());
            }
        }
    }
    None
}

fn looks_like_login_page_url(url: &str) -> bool {
    if let Ok(parsed) = url::Url::parse(url) {
        if parsed.path().ends_with("/eportal/index.jsp") {
            let query: std::collections::HashMap<String, String> =
                parsed.query_pairs().into_owned().collect();
            return query.contains_key("wlanuserip")
                || query.contains_key("nasip")
                || query.contains_key("mac");
        }
    }
    false
}

fn looks_like_not_online(message: &str) -> bool {
    let patterns = [
        "未在线",
        "不在线",
        "已下线",
        "不存在",
        "not online",
        "offline",
    ];
    patterns.iter().any(|p| message.contains(p))
}

fn mask_value(value: &str) -> String {
    if value.is_empty() {
        return "<empty>".to_string();
    }
    if value.len() <= 4 {
        return "*".repeat(value.len());
    }
    format!(
        "{}{}{}",
        &value[..2],
        "*".repeat(value.len() - 4),
        &value[value.len() - 2..]
    )
}

fn truncate_text(content: &str, limit: usize) -> String {
    if content.len() <= limit {
        content.to_string()
    } else {
        format!("{}...", &content[..limit])
    }
}

use std::collections::HashMap;

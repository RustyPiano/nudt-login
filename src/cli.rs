//! Command line interface for nudt-login.

use std::io::{self, Read};

use clap::{Parser, Subcommand};
use tracing::{info, warn};

use crate::client::CampusLoginClient;
use crate::config::Config;
use crate::error::LoginError;
use crate::watch::WatchRunner;

/// 校园网自动登录工具（Eportal 动态公钥型）
#[derive(Parser)]
#[command(name = "nudt-login", version, about)]
pub struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 执行一次登录
    Login(LoginArgs),

    /// 退出当前校园网会话
    Logout(LogoutArgs),

    /// 持续监控网络并在断网时自动重连
    Watch(LoginArgs),

    /// 检查配置、安全性和当前网络环境
    Doctor(DoctorArgs),

    /// 生成示例配置文件
    InitConfig(InitConfigArgs),
}

#[derive(clap::Args)]
struct LoginArgs {
    /// 校园网用户名
    #[arg(short, long)]
    username: Option<String>,

    /// 从标准输入读取密码
    #[arg(long)]
    password_stdin: bool,

    /// 配置文件路径
    #[arg(long)]
    config: Option<String>,

    /// 网络检测 URL
    #[arg(long)]
    check_url: Option<String>,

    /// 检测间隔（秒）
    #[arg(long)]
    interval: Option<u32>,

    /// 最大重试次数
    #[arg(long)]
    retries: Option<u32>,

    /// 跳过登录前的联网检测
    #[arg(long)]
    force: bool,

    /// 输出调试日志
    #[arg(short, long)]
    verbose: bool,
}

#[derive(clap::Args)]
struct LogoutArgs {
    /// 配置文件路径
    #[arg(long)]
    config: Option<String>,

    /// 直接指定 userIndex，跳过本地自动发现
    #[arg(long)]
    user_index: Option<String>,

    /// 输出调试日志
    #[arg(short, long)]
    verbose: bool,
}

#[derive(clap::Args)]
struct DoctorArgs {
    /// 配置文件路径
    #[arg(long)]
    config: Option<String>,

    /// 网络检测超时（秒）
    #[arg(long, default_value = "5")]
    timeout: u64,

    /// 输出调试日志
    #[arg(short, long)]
    verbose: bool,
}

#[derive(clap::Args)]
struct InitConfigArgs {
    /// 输出路径
    #[arg(long)]
    config: Option<String>,

    /// 覆盖已有配置文件
    #[arg(long)]
    force: bool,

    /// 输出调试日志
    #[arg(short, long)]
    verbose: bool,
}

/// Run the CLI.
///
/// # Errors
///
/// Returns `LoginError` if any operation fails.
pub fn run() -> Result<(), LoginError> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Login(args) => handle_login(&args),
        Commands::Logout(args) => handle_logout(&args),
        Commands::Watch(args) => handle_watch(&args),
        Commands::Doctor(args) => handle_doctor(&args),
        Commands::InitConfig(args) => handle_init_config(&args),
    }
}

fn setup_logging(verbose: bool) {
    use tracing_subscriber::EnvFilter;

    let filter = if verbose {
        "nudt_login=debug,reqwest=debug"
    } else {
        "nudt_login=info"
    };

    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::new(filter))
        .with_timer(tracing_subscriber::fmt::time::time())
        .init();
}

fn handle_login(args: &LoginArgs) -> Result<(), LoginError> {
    setup_logging(args.verbose);

    let password = if args.password_stdin {
        let mut buf = String::new();
        io::stdin().read_to_string(&mut buf)?;
        let pwd = buf.trim().to_string();
        if pwd.is_empty() {
            return Err(LoginError::Config(
                "--password-stdin 已启用，但标准输入中没有读取到密码。".to_string(),
            ));
        }
        Some(pwd)
    } else {
        None
    };

    let config = Config::load(
        args.username.as_deref(),
        password.as_deref(),
        args.check_url.as_deref(),
        args.interval,
        args.retries,
        args.config.as_deref(),
    )?;

    if config.username.is_empty() {
        return Err(LoginError::Config(
            "未找到校园网用户名。请使用 --username、环境变量或配置文件提供。".to_string(),
        ));
    }
    if config.password.is_empty() {
        return Err(LoginError::Config(
            "未找到校园网密码。请使用 --password-stdin、环境变量或配置文件提供。".to_string(),
        ));
    }

    let mut client = CampusLoginClient::new(config);

    if !args.force {
        info!("正在检测网络连通性");
        if client.check_internet(5) {
            info!("网络已连接，无需登录。");
            return Ok(());
        }
    }

    client.login_with_retry()?;
    Ok(())
}

fn handle_logout(args: &LogoutArgs) -> Result<(), LoginError> {
    setup_logging(args.verbose);

    let config = Config::load(None, None, None, None, None, args.config.as_deref())?;
    let mut client = CampusLoginClient::new(config);
    client.logout(args.user_index.as_deref())?;
    Ok(())
}

fn handle_watch(args: &LoginArgs) -> Result<(), LoginError> {
    setup_logging(args.verbose);

    let password = if args.password_stdin {
        let mut buf = String::new();
        io::stdin().read_to_string(&mut buf)?;
        Some(buf.trim().to_string())
    } else {
        None
    };

    let config = Config::load(
        args.username.as_deref(),
        password.as_deref(),
        args.check_url.as_deref(),
        args.interval,
        args.retries,
        args.config.as_deref(),
    )?;

    if config.username.is_empty() || config.password.is_empty() {
        return Err(LoginError::Config(
            "watch 模式需要配置用户名和密码。".to_string(),
        ));
    }

    let mut client = CampusLoginClient::new(config);

    if !args.force {
        info!("正在检测网络连通性");
        if client.check_internet(5) {
            info!("网络已连接，watch 模式将继续监控。");
        } else {
            info!("当前未联网，watch 模式会先尝试登录。");
            let _ = client.login_with_retry();
        }
    }

    let mut runner = WatchRunner::new(client);
    runner.run()
}

fn handle_doctor(args: &DoctorArgs) -> Result<(), LoginError> {
    setup_logging(args.verbose);

    let config = Config::load(None, None, None, None, None, args.config.as_deref())?;

    info!("配置文件路径: {}", config.config_path.display());

    if config.username.is_empty() {
        warn!("未检测到用户名，请配置 --username、环境变量或配置文件。");
    } else {
        info!("用户名已配置");
    }

    if config.password.is_empty() {
        warn!("未检测到密码，请使用 --password-stdin、环境变量或配置文件。");
    } else {
        info!("密码已配置");
    }

    let client = CampusLoginClient::new(config);

    info!("正在检查互联网探测地址");
    if client.check_internet(args.timeout) {
        info!("互联网探测通过，当前看起来已经联网。");
    } else {
        warn!("互联网探测未通过，这通常表示尚未登录，或当前不在校园网环境。");
    }

    info!("doctor 检查完成");
    Ok(())
}

fn handle_init_config(args: &InitConfigArgs) -> Result<(), LoginError> {
    setup_logging(args.verbose);

    let path = Config::init_config(args.config.as_deref(), args.force)?;
    info!("已生成配置文件模板: {}", path.display());
    info!("如需保存密码，请确认文件权限保持为 600。");
    Ok(())
}

# nudt-login

校园网自动登录工具（Rust 版），适用于 Eportal 动态公钥认证流程。

> 这是 [campus-login](https://github.com/RustyPiano/campus-login) 的 Rust 重写版本，启动更快，无需 Python 运行环境。

## 特性

- **极速启动** - 单二进制文件，启动时间 <10ms
- **跨平台** - 支持 macOS、Linux、Windows
- **零依赖** - 无需安装 Python 或任何运行时
- **配置兼容** - 支持环境变量、配置文件、命令行参数
- **自动重连** - watch 模式持续监控网络状态

## 安装

### 从 Release 下载

从 [GitHub Releases](https://github.com/RustyPiano/nudt-login/releases) 下载对应平台的二进制文件：

| 平台 | 文件名 |
|------|--------|
| macOS (Apple Silicon) | `nudt-login-aarch64-apple-darwin.tar.gz` |
| macOS (Intel) | `nudt-login-x86_64-apple-darwin.tar.gz` |
| Linux (x86_64) | `nudt-login-x86_64-unknown-linux-gnu.tar.gz` |
| Windows (x86_64) | `nudt-login-x86_64-pc-windows-msvc.zip` |

下载后解压，将可执行文件放到 PATH 中：

```bash
# macOS / Linux
chmod +x nudt-login
sudo mv nudt-login /usr/local/bin/

# Windows
# 将 nudt-login.exe 移动到 PATH 中的目录
```

### 从源码构建

```bash
git clone https://github.com/RustyPiano/nudt-login.git
cd nudt-login
cargo build --release
./target/release/nudt-login --version
```

## 快速开始

1. 生成配置文件：

```bash
nudt-login init-config
```

2. 编辑配置文件 `~/.nudt_login.conf`，填入用户名和密码：

```ini
[credentials]
username = your_username
password = your_password

[settings]
check_url = https://www.baidu.com
check_interval = 30
max_retries = 3
```

3. 运行诊断检查：

```bash
nudt-login doctor
```

4. 执行登录：

```bash
nudt-login login
```

## 命令说明

### `nudt-login login`

执行一次完整登录流程。

```bash
# 使用配置文件中的凭证
nudt-login login

# 指定用户名
nudt-login login -u your_username

# 从标准输入读取密码（推荐，适合密码管理器）
echo "your_password" | nudt-login login --password-stdin

# 跳过联网检测，直接登录
nudt-login login --force

# 启用调试日志
nudt-login login -v
```

### `nudt-login watch`

前台持续监控网络状态，断网时自动重连。

```bash
nudt-login watch

# 自定义检测间隔
nudt-login watch --interval 60

# 启动时跳过联网检测
nudt-login watch --force
```

### `nudt-login logout`

退出当前校园网会话。

```bash
# 自动发现当前会话
nudt-login logout

# 手动指定 userIndex
nudt-login logout --user-index abc123
```

### `nudt-login doctor`

检查配置和网络环境。

```bash
nudt-login doctor

# 自定义超时时间
nudt-login doctor --timeout 10
```

### `nudt-login init-config`

生成配置文件模板。

```bash
# 使用默认路径
nudt-login init-config

# 指定路径
nudt-login init-config --config ./my_config.conf

# 覆盖已有文件
nudt-login init-config --force
```

## 配置说明

### 配置优先级

```
CLI 参数 > 环境变量 > 配置文件 > 默认值
```

### 环境变量

| 变量名 | 说明 |
|--------|------|
| `NUDT_LOGIN_CONFIG` | 配置文件路径 |
| `NUDT_LOGIN_USERNAME` | 用户名 |
| `NUDT_LOGIN_PASSWORD` | 密码 |
| `NUDT_LOGIN_CHECK_URL` | 网络检测 URL |
| `NUDT_LOGIN_INTERVAL` | 检测间隔（秒） |
| `NUDT_LOGIN_RETRIES` | 最大重试次数 |

### 配置文件

默认路径：`~/.nudt_login.conf`

```ini
[credentials]
# 用户名和密码
username = your_username
password = your_password

[settings]
# 网络检测地址
check_url = https://www.baidu.com

# watch 模式检测间隔（秒）
check_interval = 30

# 登录失败最大重试次数
max_retries = 3
```

> **安全提示**：如果配置文件中保存了密码，在 Linux/macOS 上权限必须是 `600`，否则程序会拒绝读取。

## 故障排查

### 登录失败

1. 运行 `nudt-login doctor` 检查配置和网络
2. 使用 `-v` 参数查看详细日志
3. 检查用户名密码是否正确

### 认证触发地址解析失败

可能原因：
- 认证页跳转脚本格式变化
- 当前网络不需要认证
- 学校更新了协议

### 配置文件权限错误

```bash
# 修复权限
chmod 600 ~/.nudt_login.conf
```

## 开发

### 依赖

- Rust 1.70+

### 构建

```bash
# 开发构建
cargo build

# Release 构建
cargo build --release

# 运行测试
cargo test

# 代码检查
cargo clippy -- -D warnings
```

### 项目结构

```
src/
├── main.rs          # 程序入口
├── lib.rs           # 公共 API
├── cli.rs           # CLI 命令处理
├── config.rs        # 配置加载
├── client.rs        # HTTP 客户端
├── security.rs      # RSA 加密
├── watch.rs         # 监控循环
└── error.rs         # 错误类型
```

## 与 Python 版的关系

nudt-login 是 campus-login 的独立 Rust 重写版本：

| 特性 | campus-login (Python) | nudt-login (Rust) |
|------|----------------------|-------------------|
| 启动时间 | ~100ms | <10ms |
| 二进制大小 | 需要 Python 环境 | ~3MB |
| 配置格式 | INI | INI (兼容) |
| 认证流程 | 相同 | 相同 |

两个项目独立维护，可以共存。

## 许可证

MIT License

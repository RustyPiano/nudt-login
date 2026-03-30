fn main() {
    if let Err(e) = nudt_login::cli::run() {
        eprintln!("错误: {e}");
        std::process::exit(1);
    }
}

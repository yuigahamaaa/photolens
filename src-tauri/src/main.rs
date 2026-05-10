// PhotoLens 入口
//
// 启动模式：
//   photolens              → GUI 模式（图形界面）
//   photolens <command>    → CLI 模式（命令行，AI Agent 友好）
//   photolens serve        → HTTP API 服务模式
//
// Windows 下使用 FreeConsole 避免 GUI 模式闪现控制台窗口。

fn main() {
    // 已知的 CLI 子命令
    const CLI_COMMANDS: &[&str] = &[
        "scan", "open", "list", "gallery", "stats", "detail",
        "delete", "delete-project", "import", "serve", "help", "version",
    ];

    let args: Vec<String> = std::env::args().collect();
    let is_cli = args.get(1).map_or(false, |arg| {
        CLI_COMMANDS.iter().any(|cmd| cmd == &arg.to_lowercase())
    });

    if is_cli {
        // CLI 模式：直接使用控制台输出
        app_lib::cli::run_cli();
    } else {
        // GUI 模式：脱离控制台，避免闪现黑窗口
        #[cfg(target_os = "windows")]
        unsafe {
            extern "system" {
                fn FreeConsole() -> i32;
            }
            FreeConsole();
        }
        app_lib::run();
    }
}

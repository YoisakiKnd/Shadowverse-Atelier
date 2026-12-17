//! 命令行入口，负责参数解析和结果展示，后续通过 atelier-core 执行操作。

use std::process::ExitCode;

const HELP: &str = "atelier-cli (Phase 0)\n\
Usage: atelier-cli [--help | --version]\n\n\
Options:\n  -h, --help     Show this help\n  -V, --version  Show version";

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => println!("{HELP}"),
        [flag] if flag == "--help" || flag == "-h" => println!("{HELP}"),
        [flag] if flag == "--version" || flag == "-V" => {
            println!("atelier-cli {}", atelier_core::VERSION)
        }
        _ => {
            eprintln!("Invalid arguments. Try 'atelier-cli --help'.");
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}

#[test]
fn version_matches_core() {
    assert_eq!(env!("CARGO_PKG_VERSION"), atelier_core::VERSION);
}

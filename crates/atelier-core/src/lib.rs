//! 为 CLI 和桌面端编排多服资源、编辑事务与配置包。
//! 由各格式库处理二进制读写，核心层独立于界面。

/// 两个前端共用的工作区版本。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[test]
fn package_identity() {
    assert_eq!(env!("CARGO_PKG_NAME"), "atelier-core");
}

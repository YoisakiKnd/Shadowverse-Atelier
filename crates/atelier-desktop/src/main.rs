//! 桌面端入口。Phase 3 接入 egui 界面，业务操作交给 atelier-core。

fn main() {
    println!("atelier-desktop {} (Phase 0)", atelier_core::VERSION);
}

#[test]
fn version_matches_core() {
    assert_eq!(env!("CARGO_PKG_VERSION"), atelier_core::VERSION);
}

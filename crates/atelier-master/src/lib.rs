//! 负责资源 XOR、Rijndael-256、sqlite3mc 与 MasterMemory 读写。
//! 卡牌编辑规则和跨文件事务由 atelier-core 编排。

#[test]
fn package_identity() {
    assert_eq!(env!("CARGO_PKG_NAME"), "atelier-master");
}

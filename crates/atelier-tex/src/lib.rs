//! 负责 BC1、BC7、ASTC 纹理编解码、Cubemap 投影与横幅对齐。
//! 输入输出限于纹理数据，Unity 容器由 atelier-unity 处理。

#[test]
fn package_identity() {
    assert_eq!(env!("CARGO_PKG_NAME"), "atelier-tex");
}

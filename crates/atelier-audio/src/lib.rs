//! 负责 Wwise `.pck`、`.bnk` 的解析、回写和音频编解码桥接。
//! 卡牌与语音资源的关联由 atelier-core 管理。

#[test]
fn package_identity() {
    assert_eq!(env!("CARGO_PKG_NAME"), "atelier-audio");
}

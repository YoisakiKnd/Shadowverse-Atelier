//! 负责 UnityFS v8、SerializedFile v22、TypeTree 与 CAB 扁平化。
//! 纹理像素编解码交给 atelier-tex。

#[test]
fn package_identity() {
    assert_eq!(env!("CARGO_PKG_NAME"), "atelier-unity");
}

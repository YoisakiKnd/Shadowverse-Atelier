# Phase 1–2 差分测试

在仓库根目录运行。Phase 0 的 `atelier-cli` 仅提供 `--help` 和 `--version`。当前由 Python 生成合成输入、调用 `desktop_app/` 的读写函数并校验结果。全程无需游戏安装目录。

## 复现基线

以下是已验证的 Python 3.13 环境。旧模块直接导入 `UnityPy` 和 `pip._vendor.msgpack`，生成器另用独立的 `msgpack` 编码。

```sh
python3.13 -m venv .venv
.venv/bin/python -m pip install pip==24.3.1
.venv/bin/python -m pip install lz4==4.4.5 msgpack==1.2.4 pycryptodomex==3.24.2 UnityPy==1.25.4
.venv/bin/python shared/fixtures/generate_fixtures.py --verify
cargo build --offline -p atelier-cli
target/debug/atelier-cli --version
```

安装依赖后可离线运行。`--verify` 在内存和临时目录中重建并自检，逐字节比较 `shared/fixtures/generated/` 中的全部预期文件，差异会导致非零退出。仅在有意更新向量时运行 `--generate`，同时审阅脚本、产物和 `golden.json` 的变化。固定的 salt 和 nonce 仅用于该测试向量。

## 接入后续 CLI 子命令

1. 在 `tests/differential/` 添加驱动脚本，先运行 `--verify`。使用 `subprocess.run` 调用 `target/debug/atelier-cli`，传入相同的合成输入和 `golden.json` 中的参数。所有写入都使用临时副本，保留原夹具和旧源码。Python 端用 `-B` 禁用字节码缓存。
2. **Phase 1** 对拍二进制读取。将两种 seed 按有符号 i64 读取，和 `wbtool.decrypt_bytes` 逐字节比较，检查 `0x100` 边界。用 `game_data.table` 对照七张表。用 `banks.entries`、`labels`、`media_slots` 对照索引、事件标签及各槽的 SHA-256。旧代码对小写事件名先乘再异或，使用 FNV-1。
3. **Phase 2** 对拍写入。用 `battle_field.fields` 读回 12 个 float32，核对 `linked_cards` 和未变的 `crest`。依次调用 `rename_card`、`rename_summon` 并核对 `renamed_labels`。比较解压后的表内容，允许 LZ4 压缩字节不同。用 `banks.replace_media` 替换外置和内嵌媒体，核对重排后的索引、槽内容和标签。用 `config_pack.crypt_file` 解密固定配置包，与 `sample_pack.zip` 逐字节比较。
4. 失败时报告输入名、参数、退出码、首个不同的字节偏移或表名与行键。保留失败输出供排查，避免用重新生成覆盖差异。

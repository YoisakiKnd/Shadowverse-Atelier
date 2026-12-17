use atelier_core::pack_crypto::{decrypt_pack_file, encrypt_pack_file};
use clap::Subcommand;
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum Pack {
    Decrypt {
        #[arg(long = "in")]
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    Encrypt {
        #[arg(long = "in")]
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
        /// 仅供确定性测试，不要重复使用相同的 salt 和 nonce
        #[arg(long, requires="nonce_hex", value_parser=parse_hex::<16>)]
        salt_hex: Option<[u8; 16]>,
        #[arg(long, requires="salt_hex", value_parser=parse_hex::<12>)]
        nonce_hex: Option<[u8; 12]>,
    },
}
fn parse_hex<const N: usize>(s: &str) -> Result<[u8; N], String> {
    let mut bytes = [0; N];
    hex::decode_to_slice(s, &mut bytes).map_err(|_| format!("需要 {} 位十六进制", 2 * N))?;
    Ok(bytes)
}
impl Pack {
    pub fn run(self) -> atelier_core::Result<()> {
        match self {
            Self::Decrypt { input, out } => decrypt_pack_file(&input, &out),
            Self::Encrypt {
                input,
                out,
                salt_hex,
                nonce_hex,
            } => encrypt_pack_file(&input, &out, salt_hex.zip(nonce_hex)),
        }
    }
}

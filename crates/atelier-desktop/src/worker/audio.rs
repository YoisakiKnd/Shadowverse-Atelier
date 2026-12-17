//! The worker owns both the player and its temporary WAV until playback stops.
use anyhow::{ensure, Context, Result};
use atelier_audio::{
    codec::{ExternalTools, WavInfo},
    pck,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn executable(dir: Option<&Path>, name: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", env::consts::EXE_SUFFIX);
    dir.map(Path::to_owned)
        .into_iter()
        .chain(
            env::var_os("PATH")
                .into_iter()
                .flat_map(|p| env::split_paths(&p).collect::<Vec<_>>()),
        )
        .map(|root| root.join(&file))
        .find(|p| p.is_file())
}

fn tools(dir: Option<&Path>, encode: bool) -> Result<ExternalTools> {
    let vgmstream = executable(dir, "vgmstream-cli")
        .or_else(|| executable(dir, "vgmstream"))
        .context(
            "未找到 vgmstream-cli，请将对应平台的解码工具放到 audio 目录或 PATH 后再试听或转换。",
        )?;
    let wav2wem = if encode {
        executable(dir, "wav2wem").context("缺少 wav2wem，请安装转换工具或直接选择 WEM 文件。")?
    } else {
        PathBuf::new()
    };
    Ok(ExternalTools { vgmstream, wav2wem })
}

pub fn convert(
    dir: Option<&Path>,
    path: &Path,
    template: impl FnOnce() -> Result<Vec<u8>>,
) -> Result<Vec<u8>> {
    let bytes = fs::read(path)?;
    match path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "wem" => {
            pck::validate_wem(&bytes)?;
            Ok(bytes)
        }
        "wav" => Ok(tools(dir, true)?.convert_wav_to_wem(&bytes, &template()?)?),
        _ => anyhow::bail!("请选择 WEM 或 WAV 文件"),
    }
}

fn waveform(wav: &[u8]) -> Result<(Vec<f32>, f64)> {
    let info = WavInfo::parse(wav)?;
    let mut chunks = &wav[12..];
    while chunks.len() >= 8 {
        let len = u32::from_le_bytes(chunks[4..8].try_into()?) as usize;
        if &chunks[..4] == b"data" {
            let mut bars = vec![0f32; 96];
            for (i, sample) in chunks[8..8 + len].as_chunks::<2>().0.iter().enumerate() {
                let peak =
                    i16::from_le_bytes([sample[0], sample[1]]).unsigned_abs() as f32 / 32768.;
                let index = i * bars.len() / (len / 2);
                bars[index] = bars[index].max(peak);
            }
            return Ok((bars, info.duration_secs));
        }
        chunks = &chunks[8 + len + len % 2..];
    }
    anyhow::bail!("未找到 WAV 采样数据")
}

#[derive(Default)]
pub struct Player {
    file: Option<tempfile::NamedTempFile>,
    #[cfg(not(windows))]
    child: Option<std::process::Child>,
}
impl Player {
    pub fn preview(&mut self, dir: Option<&Path>, wem: &[u8]) -> Result<(Vec<f32>, f64)> {
        let wav = tools(dir, false)?.decode_wem_to_wav(wem)?;
        let peaks = waveform(&wav)?;
        let file = tempfile::Builder::new().suffix(".wav").tempfile()?;
        fs::write(file.path(), wav)?;
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::Media::Audio::*;
            let name: Vec<_> = file.path().as_os_str().encode_wide().chain([0]).collect();
            // SAFETY: PlaySoundW takes a NUL-terminated filename and no module handle.
            let ok = unsafe {
                PlaySoundW(
                    name.as_ptr(),
                    std::ptr::null_mut(),
                    SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
                )
            };
            ensure!(ok != 0, "无法播放 WAV，请检查音频输出设备");
        }
        #[cfg(not(windows))]
        {
            let program = if cfg!(target_os = "macos") {
                "/usr/bin/afplay"
            } else {
                "aplay"
            };
            let mut child = std::process::Command::new(program)
                .arg(file.path())
                .spawn()
                .context("无法启动本地音频播放器")?;
            ensure!(
                child.try_wait()?.is_none(),
                "无法播放 WAV，请检查音频输出设备"
            );
            self.child = Some(child);
        }
        self.file = Some(file);
        Ok(peaks)
    }
    pub fn stop(&mut self) {
        #[cfg(windows)]
        if self.file.is_some() {
            // SAFETY: NULL is the documented stop request for PlaySoundW.
            unsafe {
                windows_sys::Win32::Media::Audio::PlaySoundW(
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    0,
                );
            }
        }
        #[cfg(not(windows))]
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.file = None;
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

#[test]
fn waveform_reads_pcm_chunks_and_peaks() {
    let mut wav = b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x04\0\0\0\0\x80\0\x40".to_vec();
    let (bars, _) = waveform(&wav).unwrap();
    assert_eq!((bars[0], bars[48]), (1., 0.5));
    wav.pop();
    assert!(waveform(&wav).is_err());
}

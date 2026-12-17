//! PCM WAV 输入检查与外部 Wwise Vorbis 编解码工具。
use crate::{pck::validate_wem, u32_at, Error, Result};
use std::{
    ffi::OsString,
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WavInfo {
    pub channels: u16,
    pub sample_rate: u32,
    pub bits_per_sample: u16,
    pub num_frames: u32,
    pub duration_secs: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WemTemplateInfo {
    pub codec: u16,
    pub channels: u16,
    pub sample_rate: u32,
}

fn u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*bytes.get(offset..)?.first_chunk()?))
}

fn format_header(fmt: &[u8]) -> Option<(u16, u16, u32)> {
    Some((u16_at(fmt, 0)?, u16_at(fmt, 2)?, u32_at(fmt, 4)?))
}

impl WavInfo {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        validate_wem(bytes).map_err(|_| Error::Wav("RIFF/WAVE 文件头或长度错误"))?;
        let mut rest = &bytes[12..];
        let mut format = None;
        while !rest.is_empty() {
            let size = u32_at(rest, 4).ok_or(Error::Wav("区块头不完整"))? as usize;
            let (chunk, tail) = rest[8..]
                .split_at_checked(size)
                .ok_or(Error::Wav("区块长度越界"))?;
            match &rest[..4] {
                b"fmt " => format = Some(chunk),
                b"data" => {
                    let fmt = format.ok_or(Error::Wav("data 前缺少 fmt"))?;
                    return Self::from_pcm(fmt, size as u32);
                }
                _ => {}
            }
            rest = tail.get(size % 2..).ok_or(Error::Wav("缺少区块对齐字节"))?;
        }
        Err(Error::Wav("缺少 data"))
    }

    fn from_pcm(fmt: &[u8], size: u32) -> Result<Self> {
        let (codec, channels, sample_rate) = format_header(fmt).ok_or(Error::Wav("fmt 不完整"))?;
        let bits_per_sample = u16_at(fmt, 14).ok_or(Error::Wav("缺少位深"))?;
        // Python wave 也接受 WAVE_FORMAT_EXTENSIBLE 的 PCM 子格式。
        const PCM_GUID: [u8; 16] = [1, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113];
        let pcm = codec == 1 || (codec == 0xfffe && fmt.get(24..40) == Some(&PCM_GUID));
        if !pcm || !matches!(channels, 1 | 2) || bits_per_sample != 16 {
            return Err(Error::Wav("音频必须为单声道或双声道的 16 位 PCM"));
        }
        let frame_size = u32::from(channels) * 2;
        if !size.is_multiple_of(frame_size) || sample_rate == 0 {
            return Err(Error::Wav("采样帧不完整或采样率为零"));
        }
        let num_frames = size / frame_size;
        let duration_secs = f64::from(num_frames) / f64::from(sample_rate);
        if duration_secs <= 0.0 || duration_secs > 120.0 {
            return Err(Error::Wav("语音长度须在 0 到 120 秒之间"));
        }
        Ok(Self {
            channels,
            sample_rate,
            bits_per_sample,
            num_frames,
            duration_secs,
        })
    }
}

impl WemTemplateInfo {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let pos = bytes
            .windows(4)
            .position(|tag| tag == b"fmt ")
            .ok_or(Error::Wem)?;
        let size = u32_at(bytes, pos + 4).ok_or(Error::Wem)? as usize;
        let fmt = bytes[pos + 8..].get(..size).ok_or(Error::Wem)?;
        let (codec, channels, sample_rate) = format_header(fmt).ok_or(Error::Wem)?;
        if codec != 0xffff {
            return Err(Error::UnsupportedCodec);
        }
        if channels == 0 || sample_rate == 0 {
            return Err(Error::Wem);
        }
        Ok(Self {
            codec,
            channels,
            sample_rate,
        })
    }
}

pub fn build_encode_args(
    source: &Path,
    target: &Path,
    input: &WavInfo,
    template: &WemTemplateInfo,
) -> Vec<OsString> {
    let mut args = vec![
        source.into(),
        "-o".into(),
        target.into(),
        "-q".into(),
        "4".into(),
    ];
    if input.sample_rate != template.sample_rate {
        args.extend(["-resample".into(), template.sample_rate.to_string().into()]);
    }
    if template.channels == 1 && input.channels == 2 {
        args.push("-downmix".into());
    }
    args
}

pub struct ExternalTools {
    pub wav2wem: PathBuf,
    pub vgmstream: PathBuf,
}

// stderr 写到临时文件，避免等待进程时被填满的管道阻塞。
fn run_tool(tool: &Path, args: &[OsString], output: &Path, timeout: Duration) -> Result<()> {
    let mut log = tempfile::tempfile()?;
    let mut command = Command::new(tool);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log.try_clone()?)
        .spawn()?;
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if start.elapsed() >= timeout {
            let _ = child.kill();
            child.wait()?;
            return Err(Error::Timeout(tool.into()));
        }
        thread::sleep(Duration::from_millis(10));
    };
    if !status.success() || !output.is_file() {
        log.seek(SeekFrom::Start(log.metadata()?.len().saturating_sub(2000)))?;
        let mut bytes = Vec::new();
        log.read_to_end(&mut bytes)?;
        let message = String::from_utf8_lossy(&bytes);
        let detail = if !status.success() {
            status.to_string()
        } else {
            "未生成输出文件".into()
        };
        let tail = message
            .chars()
            .skip(message.chars().count().saturating_sub(500))
            .collect::<String>();
        return Err(Error::Tool {
            tool: tool.into(),
            detail: format!("{detail} {tail}"),
        });
    }
    Ok(())
}

impl ExternalTools {
    fn decode(&self, source: &Path, target: &Path) -> Result<()> {
        let args = ["-o".into(), target.into(), source.into()];
        run_tool(&self.vgmstream, &args, target, Duration::from_secs(30))
    }

    pub fn convert_wav_to_wem(&self, wav_bytes: &[u8], template_wem: &[u8]) -> Result<Vec<u8>> {
        let input = WavInfo::parse(wav_bytes)?;
        let template = WemTemplateInfo::parse(template_wem)?;
        let folder = tempfile::Builder::new().prefix("craft-wem-").tempdir()?;
        let source = folder.path().join("source.wav");
        let target = folder.path().join("output.wem");
        fs::write(&source, wav_bytes)?;
        let args = build_encode_args(&source, &target, &input, &template);
        run_tool(&self.wav2wem, &args, &target, Duration::from_secs(90))?;
        self.decode(&target, &folder.path().join("check.wav"))?;
        let wem = fs::read(target)?;
        validate_wem(&wem)?;
        Ok(wem)
    }

    pub fn decode_wem_to_wav(&self, wem_bytes: &[u8]) -> Result<Vec<u8>> {
        validate_wem(wem_bytes)?;
        let folder = tempfile::tempdir()?;
        let source = folder.path().join("source.wem");
        let target = folder.path().join("output.wav");
        fs::write(&source, wem_bytes)?;
        self.decode(&source, &target)?;
        Ok(fs::read(target)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(channels: u16, bits: u16, frames: u32) -> Vec<u8> {
        let width = channels * (bits / 8);
        let size = frames * u32::from(width);
        let mut bytes = b"RIFF".to_vec();
        bytes.extend((36 + size).to_le_bytes());
        bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0");
        bytes.extend(channels.to_le_bytes());
        bytes.extend(8000u32.to_le_bytes());
        bytes.extend((8000 * u32::from(width)).to_le_bytes());
        bytes.extend(width.to_le_bytes());
        bytes.extend(bits.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(size.to_le_bytes());
        bytes.resize(44 + size as usize, 0);
        bytes
    }

    const TEMPLATE: &[u8] = b"fmt \x08\0\0\0\xff\xff\x01\0\x80\xbb\0\0";

    #[test]
    fn pcm_limits_and_truncation() {
        let stereo = wav(2, 16, 4000);
        assert_eq!(
            WavInfo::parse(&stereo).unwrap(),
            WavInfo {
                channels: 2,
                sample_rate: 8000,
                bits_per_sample: 16,
                num_frames: 4000,
                duration_secs: 0.5,
            }
        );
        assert_eq!(
            WavInfo::parse(&wav(1, 16, 960000)).unwrap().duration_secs,
            120.0
        );
        for bad in [
            wav(1, 16, 960001),
            wav(1, 16, 0),
            wav(1, 8, 4),
            wav(3, 16, 4),
            wav(1, 24, 4),
        ] {
            assert!(WavInfo::parse(&bad).is_err());
        }
        for pos in 0..44 {
            assert!(WavInfo::parse(&stereo[..pos]).is_err());
        }
        let mut malformed = stereo;
        malformed[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(WavInfo::parse(&malformed).is_err());
    }

    #[test]
    fn wav_chunks_and_pcm_format() {
        let mut bytes = wav(1, 16, 8);
        bytes.splice(12..12, *b"JUNK\x01\0\0\0A\0");
        let size = (bytes.len() - 8) as u32;
        bytes[4..8].copy_from_slice(&size.to_le_bytes());
        assert_eq!(WavInfo::parse(&bytes).unwrap().num_frames, 8);
        bytes[30] = 3;
        assert!(WavInfo::parse(&bytes).is_err());
        bytes[30] = 1;
        bytes[34..38].fill(0);
        assert!(WavInfo::parse(&bytes).is_err());
    }

    #[test]
    fn template_and_args() {
        let mut input = WavInfo::parse(&wav(2, 16, 8)).unwrap();
        let template = WemTemplateInfo::parse(TEMPLATE).unwrap();
        assert_eq!(
            template,
            WemTemplateInfo {
                codec: 0xffff,
                channels: 1,
                sample_rate: 48000
            }
        );
        assert!(matches!(
            WemTemplateInfo::parse(&wav(1, 16, 8)),
            Err(Error::UnsupportedCodec)
        ));
        for end in 0..TEMPLATE.len() {
            assert!(WemTemplateInfo::parse(&TEMPLATE[..end]).is_err());
        }
        let args = |input: &WavInfo| {
            build_encode_args(Path::new("a.wav"), Path::new("b.wem"), input, &template)
        };
        assert_eq!(
            args(&input),
            [
                "a.wav",
                "-o",
                "b.wem",
                "-q",
                "4",
                "-resample",
                "48000",
                "-downmix"
            ]
        );
        input.sample_rate = 48000;
        assert_eq!(
            args(&input),
            ["a.wav", "-o", "b.wem", "-q", "4", "-downmix"]
        );
        input.channels = 1;
        assert_eq!(args(&input), ["a.wav", "-o", "b.wem", "-q", "4"]);
    }

    #[test]
    fn missing_tool() {
        let dir = tempfile::tempdir().unwrap();
        let tools = ExternalTools {
            wav2wem: dir.path().join("absent"),
            vgmstream: dir.path().join("absent"),
        };
        assert!(matches!(
            tools.convert_wav_to_wem(&wav(1, 16, 8), TEMPLATE),
            Err(Error::Io(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn mock_tools_and_errors() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = |name: &str, code: &str| {
            let path = dir.path().join(name);
            fs::write(&path, format!("#!/bin/sh\n{code}\n")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            path
        };
        let mut tools = ExternalTools {
            wav2wem: script("encode", "cp \"$1\" \"$3\""),
            vgmstream: script("decode", "cp \"$3\" \"$2\""),
        };
        let bytes = wav(1, 16, 8);
        assert_eq!(tools.convert_wav_to_wem(&bytes, TEMPLATE).unwrap(), bytes);
        assert_eq!(tools.decode_wem_to_wav(&bytes).unwrap(), bytes);
        tools.vgmstream = script("fail", "echo invalid >&2; exit 2");
        let error = tools.convert_wav_to_wem(&bytes, TEMPLATE).unwrap_err();
        assert!(matches!(error, Error::Tool { detail, .. } if detail.contains("invalid")));
        tools.wav2wem = script("empty", "exit 0");
        assert!(
            matches!(tools.convert_wav_to_wem(&bytes, TEMPLATE), Err(Error::Tool { tool, .. }) if tool == tools.wav2wem)
        );
        let slow = script("slow", "exec sleep 5");
        assert!(matches!(
            run_tool(
                &slow,
                &[],
                &dir.path().join("output"),
                Duration::from_millis(50)
            ),
            Err(Error::Timeout(_))
        ));
    }
}

#![allow(clippy::undocumented_unsafe_blocks)]
// SAFETY 约定：本模块的 Linux 后缀 unsafe 调用只涉及 Windows Media Foundation 与 MCI 的 COM/FFI 接口，
// 参数均由本文件构造并校验，句柄生命周期在函数内成对释放。

//! 工具箱内嵌媒体预览：音频用系统 MCI 播放，视频用 Windows Media Foundation 抽帧后逐帧播放。
//!
//! 非 Windows 平台（以及 Media Foundation 不可用时的回退）通过 ffmpeg 抽帧，需要系统安装
//! ffmpeg 或通过 `WINC_FFMPEG` 指定可执行文件路径；两者都不可用时调用方保留系统播放入口。

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// 内嵌媒体预览状态。
#[derive(Debug)]
pub(crate) struct MediaPreview {
    /// 是否视频（否则按音频处理）。
    pub is_video: bool,
    /// 视频帧（按时间顺序，已缩放到预览宽度上限）。
    pub frames: Vec<winc_preview::image::Pixels>,
    /// 帧间隔。
    pub frame_delay: Duration,
    /// 当前帧下标。
    pub frame_index: usize,
    /// 视频是否正在播放。
    pub playing: bool,
    /// 下一帧的显示时刻。
    pub next_frame: Option<std::time::Instant>,
    /// 音频是否正在通过 MCI 播放。
    pub audio_playing: bool,
    /// 已打开 MCI 设备。
    pub audio_opened: bool,
    /// 临时媒体文件路径。
    pub temp_path: PathBuf,
}

impl MediaPreview {
    /// 创建音频预览状态。
    pub(crate) fn audio(path: PathBuf) -> Self {
        Self {
            is_video: false,
            frames: Vec::new(),
            frame_delay: Duration::from_millis(100),
            frame_index: 0,
            playing: false,
            next_frame: None,
            audio_playing: false,
            audio_opened: false,
            temp_path: path,
        }
    }
}

/// 解码视频前 `max_frames` 帧（约 `fps` 帧率），返回帧序列与帧间隔。
///
/// # Errors
///
/// 平台不支持、文件不受支持或解码失败时返回错误。
#[cfg(windows)]
#[allow(unsafe_code)] // Media Foundation 只能经系统 COM 接口调用
pub(in crate::app) fn decode_video(
    path: &Path,
    fps: u32,
    max_frames: usize,
    max_width: u32,
) -> Result<(Vec<winc_preview::image::Pixels>, Duration), String> {
    decode_video_segment(path, fps, max_frames, max_width, None, None, None, None)
}

/// 解码视频 `start_sec..=end_sec` 片段前 `max_frames` 帧（约 `fps` 帧率），超出 `max_width`
/// 时等比缩小；用于视频转 GIF 与内嵌播放。`cancel` 置位时提前停止并保留已解码帧，
/// `progress` 在每帧解码后收到 `(已解码, 预计总帧数)`。
///
/// # Errors
///
/// 平台不支持、文件不受支持、定位失败、取消前没有任何帧或解码失败时返回错误。
#[cfg(windows)]
#[allow(unsafe_code, clippy::too_many_arguments)] // Media Foundation 只能经系统 COM 接口调用
pub(in crate::app) fn decode_video_segment(
    path: &Path,
    fps: u32,
    max_frames: usize,
    max_width: u32,
    start_sec: Option<f64>,
    end_sec: Option<f64>,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    progress: Option<&(dyn Fn(usize, usize) + Sync)>,
) -> Result<(Vec<winc_preview::image::Pixels>, Duration), String> {
    use windows::Win32::Media::MediaFoundation::{IMFMediaBuffer, IMFSample};
    #[allow(unsafe_code, clippy::too_many_arguments)] // Media Foundation 只能经系统 COM 接口调用
    unsafe fn inner(
        path: &Path,
        fps: u32,
        max_frames: usize,
        max_width: u32,
        start_sec: Option<f64>,
        end_sec: Option<f64>,
        cancel: Option<&std::sync::atomic::AtomicBool>,
        progress: Option<&(dyn Fn(usize, usize) + Sync)>,
    ) -> Result<(Vec<winc_preview::image::Pixels>, Duration), String> {
        use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
        use windows::Win32::Media::MediaFoundation::{
            MF_VERSION, MFSTARTUP_LITE, MFShutdown, MFStartup,
        };
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

        let fps = fps.max(1);
        let max_frames = max_frames.max(1);
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let com_initialized = com.is_ok();
        if com.is_err() && com != RPC_E_CHANGED_MODE {
            return Err(format!("CoInitializeEx failed: 0x{:08X}", com.0));
        }
        if let Err(error) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) } {
            if com_initialized {
                unsafe { CoUninitialize() };
            }
            return Err(format!("MFStartup: {error}"));
        }
        let result = unsafe {
            decode_reader(
                path, fps, max_frames, max_width, start_sec, end_sec, cancel, progress,
            )
        };
        let _ = unsafe { MFShutdown() };
        if com_initialized {
            unsafe { CoUninitialize() };
        }
        result
    }

    #[allow(unsafe_code, clippy::too_many_arguments)] // Media Foundation SourceReader 调用
    unsafe fn decode_reader(
        path: &Path,
        fps: u32,
        max_frames: usize,
        max_width: u32,
        start_sec: Option<f64>,
        end_sec: Option<f64>,
        cancel: Option<&std::sync::atomic::AtomicBool>,
        progress: Option<&(dyn Fn(usize, usize) + Sync)>,
    ) -> Result<(Vec<winc_preview::image::Pixels>, Duration), String> {
        use windows::Win32::Media::MediaFoundation::{
            IMFSample, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
            MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
            MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR, MFCreateAttributes,
            MFCreateMediaType, MFCreateSourceReaderFromURL, MFMediaType_Video, MFVideoFormat_RGB32,
        };
        use windows::core::{HSTRING, PCWSTR};

        let url = HSTRING::from(path.as_os_str());
        let mut attributes = None;
        unsafe { MFCreateAttributes(&raw mut attributes, 1) }
            .map_err(|error| format!("MFCreateAttributes: {error}"))?;
        let attributes = attributes.ok_or_else(|| "no source reader attributes".to_string())?;
        unsafe {
            attributes
                .SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)
                .map_err(|error| format!("enable video processing: {error}"))?;
        }
        let reader = unsafe { MFCreateSourceReaderFromURL(PCWSTR(url.as_ptr()), &attributes) }
            .map_err(|error| format!("MFCreateSourceReaderFromURL: {error}"))?;
        let media_type = unsafe { MFCreateMediaType() }
            .map_err(|error| format!("MFCreateMediaType: {error}"))?;
        unsafe {
            media_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|error| format!("SetGUID major: {error}"))?;
            media_type
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                .map_err(|error| format!("SetGUID subtype: {error}"))?;
        }
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0.cast_unsigned();
        unsafe { reader.SetCurrentMediaType(stream, None, &media_type) }
            .map_err(|error| format!("SetCurrentMediaType: {error}"))?;
        let current = unsafe { reader.GetCurrentMediaType(stream) }
            .map_err(|error| format!("GetCurrentMediaType: {error}"))?;
        let frame_size = unsafe { current.GetUINT64(&MF_MT_FRAME_SIZE) }
            .map_err(|error| format!("frame size: {error}"))?;
        let width = u32::try_from(frame_size >> 32).unwrap_or(0);
        let height = u32::try_from(frame_size & 0xffff_ffff).unwrap_or(0);
        if width == 0 || height == 0 {
            return Err("video has invalid frame size".to_string());
        }
        let stride = unsafe { current.GetUINT32(&MF_MT_DEFAULT_STRIDE) }.map_or_else(
            |_| -i32::try_from(width.saturating_mul(4)).unwrap_or(i32::MAX),
            u32::cast_signed,
        );
        let interval = 10_000_000i64 / i64::from(fps);
        let start_ticks = start_sec
            .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
            .map(|seconds| (seconds * 10_000_000.0).round().min(i64::MAX as f64) as i64);
        let end_ticks = end_sec
            .filter(|seconds| seconds.is_finite())
            .map(|seconds| {
                (seconds.max(0.0) * 10_000_000.0)
                    .round()
                    .min(i64::MAX as f64) as i64
            });
        if let Some(start) = start_ticks {
            use windows::Win32::System::Com::StructuredStorage::{
                PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
            };
            use windows::Win32::System::Variant::VT_I8;

            let position = PROPVARIANT {
                Anonymous: PROPVARIANT_0 {
                    Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                        vt: VT_I8,
                        wReserved1: 0,
                        wReserved2: 0,
                        wReserved3: 0,
                        Anonymous: PROPVARIANT_0_0_0 { hVal: start },
                    }),
                },
            };
            unsafe { reader.SetCurrentPosition(&windows::core::GUID::zeroed(), &position) }
                .map_err(|error| format!("SetCurrentPosition: {error}"))?;
        }
        let mut next_timestamp = start_ticks.unwrap_or(0);
        let expected_total = match end_ticks {
            Some(end) => {
                let span = end.saturating_sub(start_ticks.unwrap_or(0)).max(interval);
                ((span + interval - 1) / interval).clamp(1, max_frames as i64) as usize
            }
            None => max_frames,
        };
        let mut frames = Vec::new();
        let mut scanned = 0usize;
        let scan_limit = max_frames.saturating_mul(50);
        loop {
            if cancel.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
                break;
            }
            let mut flags = 0u32;
            let mut timestamp = 0i64;
            let mut actual_stream = 0u32;
            let mut sample: Option<IMFSample> = None;
            unsafe {
                reader.ReadSample(
                    stream,
                    0,
                    Some(&raw mut actual_stream),
                    Some(&raw mut flags),
                    Some(&raw mut timestamp),
                    Some(&raw mut sample),
                )
            }
            .map_err(|error| format!("ReadSample: {error}"))?;
            if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                break;
            }
            if flags & (MF_SOURCE_READERF_ERROR.0 as u32) != 0 {
                return Err("video decode error".to_string());
            }
            scanned += 1;
            if scanned > scan_limit {
                break;
            }
            if end_ticks.is_some_and(|end| timestamp >= end) {
                break;
            }
            let Some(sample) = sample else {
                continue;
            };
            if timestamp >= next_timestamp {
                let rgba =
                    unsafe { copy_sample_rgba(&sample, width as usize, height as usize, stride) }?;
                let pixel = winc_preview::image::Pixels {
                    width,
                    height,
                    rgba,
                };
                let pixel = if width > max_width {
                    let scaled_h = ((u64::from(height) * u64::from(max_width)
                        / u64::from(width.max(1)))
                    .max(1)) as u32;
                    winc_preview::image::resize(&pixel, max_width, scaled_h)
                } else {
                    pixel
                };
                frames.push(pixel);
                if let Some(progress) = progress {
                    progress(frames.len(), expected_total);
                }
                next_timestamp = next_timestamp.saturating_add(interval);
                if frames.len() >= max_frames {
                    break;
                }
            }
        }
        if frames.is_empty() {
            if cancel.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
                return Err("cancelled".to_string());
            }
            return Err("no decodable video frames".to_string());
        }
        Ok((
            frames,
            Duration::from_millis((1000 / fps.max(1)).max(10) as u64),
        ))
    }

    #[allow(unsafe_code)] // IMFMediaBuffer 锁定/解锁
    unsafe fn copy_sample_rgba(
        sample: &IMFSample,
        width: usize,
        height: usize,
        stride: i32,
    ) -> Result<Vec<u8>, String> {
        let buffer: IMFMediaBuffer = unsafe { sample.ConvertToContiguousBuffer() }
            .map_err(|error| format!("ConvertToContiguousBuffer: {error}"))?;
        let mut data: *mut u8 = std::ptr::null_mut();
        let mut length = 0u32;
        unsafe { buffer.Lock(&raw mut data, None, Some(&raw mut length)) }
            .map_err(|error| format!("Lock: {error}"))?;
        let mut rgba = vec![0_u8; width * height * 4];
        let src = unsafe { std::slice::from_raw_parts(data, length as usize) };
        let row_bytes = width * 4;
        let abs_stride = stride.unsigned_abs() as usize;
        for y in 0..height {
            let src_y = if stride >= 0 { y } else { height - 1 - y };
            let src_start = src_y * abs_stride;
            let dst_start = y * row_bytes;
            if src_start + row_bytes <= src.len() {
                for x in 0..width {
                    let p = src_start + x * 4;
                    let dst = dst_start + x * 4;
                    rgba[dst] = src[p + 2];
                    rgba[dst + 1] = src[p + 1];
                    rgba[dst + 2] = src[p];
                    rgba[dst + 3] = 255;
                }
            }
        }
        let _ = unsafe { buffer.Unlock() };
        Ok(rgba)
    }

    let result = unsafe {
        inner(
            path, fps, max_frames, max_width, start_sec, end_sec, cancel, progress,
        )
    };
    let force_ffmpeg =
        std::env::var_os("WINC_MEDIA_DECODER").is_some_and(|value| value == "ffmpeg");
    if force_ffmpeg {
        return decode_video_ffmpeg(
            &ffmpeg_program(),
            path,
            fps,
            max_frames,
            max_width,
            start_sec,
            end_sec,
            cancel,
            progress,
        );
    }
    match result {
        Ok(frames) => Ok(frames),
        Err(error) => match decode_video_ffmpeg(
            &ffmpeg_program(),
            path,
            fps,
            max_frames,
            max_width,
            start_sec,
            end_sec,
            cancel,
            progress,
        ) {
            Ok(frames) => Ok(frames),
            Err(_) => Err(error),
        },
    }
}

/// 返回 ffmpeg 可执行文件：优先使用 `WINC_FFMPEG`，否则取 PATH 中的 `ffmpeg`。
fn ffmpeg_program() -> PathBuf {
    std::env::var_os("WINC_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"))
}

/// 构造 ffmpeg 抽帧命令参数：按帧率抽帧、限制宽度、输出 PNG 序列到临时目录。
fn ffmpeg_args(
    input: &Path,
    pattern: &Path,
    fps: u32,
    max_frames: usize,
    max_width: u32,
    start_sec: Option<f64>,
    end_sec: Option<f64>,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["-hide_banner", "-loglevel", "error", "-y"]
        .into_iter()
        .map(OsString::from)
        .collect();
    if let Some(start) = start_sec {
        args.push("-ss".into());
        args.push(start.to_string().into());
    }
    args.push("-i".into());
    args.push(input.as_os_str().to_os_string());
    let duration = match (start_sec, end_sec) {
        (Some(start), Some(end)) => Some((end - start).max(0.0)),
        (None, Some(end)) => Some(end.max(0.0)),
        _ => None,
    };
    if let Some(duration) = duration {
        args.push("-t".into());
        args.push(duration.to_string().into());
    }
    args.push("-vf".into());
    args.push(format!("fps={fps},scale=w='min(iw,{max_width})':h=-2").into());
    args.push("-frames:v".into());
    args.push(max_frames.to_string().into());
    args.push(pattern.as_os_str().to_os_string());
    args
}

/// 列出 ffmpeg 写出的 PNG 帧文件，按文件名（帧序号）排序。
#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：ffmpeg 临时帧目录位于系统临时目录"
)]
fn ffmpeg_frame_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("frame-") && name.ends_with(".png"))
        })
        .collect();
    files.sort();
    files
}

/// 用 ffmpeg 抽取片段帧序列：按 `fps` 抽帧、限制最大宽度与帧数，支持取消与进度回调。
#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：ffmpeg 临时帧目录位于系统临时目录"
)]
#[allow(clippy::too_many_arguments)]
fn decode_video_ffmpeg(
    program: &Path,
    path: &Path,
    fps: u32,
    max_frames: usize,
    max_width: u32,
    start_sec: Option<f64>,
    end_sec: Option<f64>,
    cancel: Option<&AtomicBool>,
    progress: Option<&(dyn Fn(usize, usize) + Sync)>,
) -> Result<(Vec<winc_preview::image::Pixels>, Duration), String> {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let fps = fps.max(1);
    let max_frames = max_frames.max(1);
    let dir = std::env::temp_dir().join(format!(
        "winc-ffmpeg-{}-{}",
        std::process::id(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|error| format!("ffmpeg temp dir: {error}"))?;
    let pattern = dir.join("frame-%06d.png");
    let args = ffmpeg_args(
        path, &pattern, fps, max_frames, max_width, start_sec, end_sec,
    );
    let result = (|| -> Result<Vec<winc_preview::image::Pixels>, String> {
        let mut child = Command::new(program)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("ffmpeg not available: {error}"))?;
        let expected = match (start_sec, end_sec) {
            (Some(start), Some(end)) => {
                (((end - start).max(0.0) * f64::from(fps)).ceil().max(1.0) as usize).min(max_frames)
            }
            (None, Some(end)) => {
                ((end.max(0.0) * f64::from(fps)).ceil().max(1.0) as usize).min(max_frames)
            }
            _ => max_frames,
        };
        let mut cancelled = false;
        let status = loop {
            if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                cancelled = true;
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            match child
                .try_wait()
                .map_err(|error| format!("wait ffmpeg: {error}"))?
            {
                Some(status) => break Some(status),
                None => {
                    if let Some(progress) = progress {
                        let count = ffmpeg_frame_files(&dir).len().min(max_frames);
                        if count > 0 {
                            progress(count, expected);
                        }
                    }
                    std::thread::sleep(Duration::from_millis(15));
                }
            }
        };
        let mut stderr = String::new();
        if let Some(mut pipe) = child.stderr.take() {
            use std::io::Read as _;
            let _ = pipe.read_to_string(&mut stderr);
        }
        let files = ffmpeg_frame_files(&dir);
        let mut frames = Vec::new();
        for file in files.into_iter().take(max_frames) {
            if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                cancelled = true;
                break;
            }
            let bytes =
                std::fs::read(&file).map_err(|error| format!("read ffmpeg frame: {error}"))?;
            let pixels = winc_preview::image::decode_bytes(&bytes)
                .map_err(|error| format!("decode ffmpeg frame: {error}"))?;
            frames.push(pixels);
            if let Some(progress) = progress {
                progress(frames.len(), expected);
            }
        }
        if frames.is_empty() {
            if cancelled {
                return Err("cancelled".into());
            }
            if status.is_some_and(|status| !status.success()) {
                let detail = stderr.trim();
                return Err(if detail.is_empty() {
                    "ffmpeg failed".into()
                } else {
                    format!("ffmpeg failed: {detail}")
                });
            }
            return Err("no decodable video frames".into());
        }
        Ok(frames)
    })();
    let _ = std::fs::remove_dir_all(&dir);
    let frames = result?;
    Ok((
        frames,
        Duration::from_millis((1000 / fps.max(1)).max(10) as u64),
    ))
}

/// 非 Windows 平台通过 ffmpeg 提供内嵌视频解码。
#[cfg(not(windows))]
pub(in crate::app) fn decode_video(
    path: &Path,
    fps: u32,
    max_frames: usize,
    max_width: u32,
) -> Result<(Vec<winc_preview::image::Pixels>, Duration), String> {
    decode_video_segment(path, fps, max_frames, max_width, None, None, None, None)
}

/// 非 Windows 平台通过 ffmpeg 提供视频片段解码。
#[allow(clippy::too_many_arguments)]
#[cfg(not(windows))]
pub(in crate::app) fn decode_video_segment(
    path: &Path,
    fps: u32,
    max_frames: usize,
    max_width: u32,
    start_sec: Option<f64>,
    end_sec: Option<f64>,
    cancel: Option<&AtomicBool>,
    progress: Option<&(dyn Fn(usize, usize) + Sync)>,
) -> Result<(Vec<winc_preview::image::Pixels>, Duration), String> {
    decode_video_ffmpeg(
        &ffmpeg_program(),
        path,
        fps,
        max_frames,
        max_width,
        start_sec,
        end_sec,
        cancel,
        progress,
    )
}

/// 播放音频（首次调用打开并播放）。
#[cfg(windows)]
#[allow(unsafe_code)] // MCI 只能通过系统接口调用
pub(in crate::app) fn audio_play(path: &Path, opened: bool) -> Result<(), String> {
    use windows_sys::Win32::Media::Multimedia::mciSendStringW;
    fn send(command: &str) -> Result<(), String> {
        let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
        let rc =
            unsafe { mciSendStringW(wide.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut()) };
        if rc == 0 {
            Ok(())
        } else {
            Err(format!("MCI command failed ({rc}): {command}"))
        }
    }
    if opened {
        send("resume wincb64")
    } else {
        let _ = send("close wincb64");
        send(&format!("open \"{}\" alias wincb64", path.display()))?;
        send("play wincb64")
    }
}

/// 暂停音频播放。
#[cfg(windows)]
#[allow(unsafe_code)] // MCI 只能通过系统接口调用
pub(in crate::app) fn audio_pause() -> Result<(), String> {
    use windows_sys::Win32::Media::Multimedia::mciSendStringW;
    let command = "pause wincb64";
    let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
    let rc =
        unsafe { mciSendStringW(wide.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut()) };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!("MCI pause failed ({rc})"))
    }
}

/// 关闭音频设备。
#[cfg(windows)]
#[allow(unsafe_code)] // MCI 只能通过系统接口调用
pub(in crate::app) fn audio_close() {
    use windows_sys::Win32::Media::Multimedia::mciSendStringW;
    let command = "close wincb64";
    let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
    let _ = unsafe { mciSendStringW(wide.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut()) };
}

/// 非 Windows 平台不提供内嵌音频播放。
#[cfg(not(windows))]
pub(in crate::app) fn audio_play(_path: &Path, _opened: bool) -> Result<(), String> {
    Err("embedded audio playback is only available on Windows".into())
}

/// 非 Windows 平台不提供内嵌音频暂停。
#[cfg(not(windows))]
pub(in crate::app) fn audio_pause() -> Result<(), String> {
    Err("embedded audio playback is only available on Windows".into())
}

/// 非 Windows 平台无需关闭音频设备。
#[cfg(not(windows))]
pub(in crate::app) fn audio_close() {}

#[cfg(test)]
mod tests {
    use super::*;

    fn ffmpeg_ready() -> bool {
        Command::new(ffmpeg_program())
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    fn sample_video(dir: &Path) -> Option<PathBuf> {
        if !ffmpeg_ready() {
            return None;
        }
        let video = dir.join("sample.mp4");
        let status = Command::new(ffmpeg_program())
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=duration=1:size=64x48:rate=10",
                "-pix_fmt",
                "yuv420p",
                "-c:v",
                "mpeg4",
            ])
            .arg(&video)
            .status()
            .ok()?;
        status.success().then_some(video)
    }

    #[test]
    fn ffmpeg_decoder_extracts_resized_frames_and_ranges() {
        let dir = std::env::temp_dir().join(format!("winc-media-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let Some(video) = sample_video(&dir) else {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        };
        // 片段 0.2..0.6 秒、5 FPS 应得到 2 帧，宽度限制在 32 内。
        let (frames, delay) = decode_video_ffmpeg(
            &ffmpeg_program(),
            &video,
            5,
            20,
            32,
            Some(0.2),
            Some(0.6),
            None,
            None,
        )
        .expect("decode range");
        assert!((2..=3).contains(&frames.len()), "{}", frames.len());
        assert!(frames.iter().all(|frame| frame.width <= 32));
        assert_eq!(delay, Duration::from_millis(200));

        // 取消立即返回取消错误。
        let cancel = AtomicBool::new(true);
        let error = decode_video_ffmpeg(
            &ffmpeg_program(),
            &video,
            5,
            20,
            32,
            None,
            None,
            Some(&cancel),
            None,
        )
        .expect_err("cancelled");
        assert!(error.contains("cancelled"), "{error}");

        // 非视频输入给出可读错误。
        let bad = dir.join("bad.mp4");
        std::fs::write(&bad, b"not a video").expect("write");
        let error = decode_video_ffmpeg(&ffmpeg_program(), &bad, 5, 5, 32, None, None, None, None)
            .expect_err("bad input");
        assert!(error.contains("ffmpeg"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

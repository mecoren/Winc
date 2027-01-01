#![allow(clippy::undocumented_unsafe_blocks)]
// SAFETY 约定：本模块的 Linux 后缀 unsafe 调用只涉及 Windows Media Foundation 与 MCI 的 COM/FFI 接口，
// 参数均由本文件构造并校验，句柄生命周期在函数内成对释放。

//! 工具箱内嵌媒体预览：音频用系统 MCI 播放，视频用 Windows Media Foundation 抽帧后逐帧播放。
//!
//! 非 Windows 平台只用系统默认播放器打开（[`decode_video`] 返回错误，调用方保留系统播放入口）。

use std::path::{Path, PathBuf};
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

    unsafe {
        inner(
            path, fps, max_frames, max_width, start_sec, end_sec, cancel, progress,
        )
    }
}

/// 非 Windows 平台不提供内嵌视频解码。
#[cfg(not(windows))]
pub(in crate::app) fn decode_video(
    _path: &Path,
    _fps: u32,
    _max_frames: usize,
    _max_width: u32,
) -> Result<(Vec<winc_preview::image::Pixels>, Duration), String> {
    Err("embedded video playback is only available on Windows".into())
}

/// 非 Windows 平台不提供视频片段解码。
#[cfg(not(windows))]
pub(in crate::app) fn decode_video_segment(
    _path: &Path,
    _fps: u32,
    _max_frames: usize,
    _max_width: u32,
    _start_sec: Option<f64>,
    _end_sec: Option<f64>,
    _cancel: Option<&std::sync::atomic::AtomicBool>,
    _progress: Option<&(dyn Fn(usize, usize) + Sync)>,
) -> Result<(Vec<winc_preview::image::Pixels>, Duration), String> {
    Err("embedded video decoding is only available on Windows".into())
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

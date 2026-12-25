use crate::yuv::{nv12_to_rgb, Layout};
use image::RgbImage;
use std::path::Path;
use windows::core::{GUID, HSTRING};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

pub const SAMPLE_RATE: u32 = 48_000;
pub const TICKS_PER_SECOND: i64 = 10_000_000;

fn failed(what: &'static str) -> impl Fn(windows::core::Error) -> String {
    move |e| format!("{} ({})", what, e.message().trim())
}

pub struct ComThread(bool);

impl ComThread {
    pub fn new() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Default for ComThread {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ComThread {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

struct MediaFoundation {
    _com: ComThread,
}

impl MediaFoundation {
    fn start() -> Result<Self, String> {
        let com = ComThread::new();
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }
            .map_err(failed("Windows' video parts are missing"))?;
        Ok(Self { _com: com })
    }
}

impl Drop for MediaFoundation {
    fn drop(&mut self) {
        let _ = unsafe { MFShutdown() };
    }
}

fn pair(high: u32, low: u32) -> u64 {
    (high as u64) << 32 | low as u64
}

unsafe fn attributes(values: &[(GUID, u32)]) -> windows::core::Result<IMFAttributes> {
    let mut made = None;
    MFCreateAttributes(&mut made, values.len() as u32)?;
    let made = made.ok_or_else(windows::core::Error::empty)?;
    for (key, value) in values {
        made.SetUINT32(key, *value)?;
    }
    Ok(made)
}

unsafe fn picture_type(
    kind: &GUID,
    (width, height, fps): (u32, u32, u32),
) -> windows::core::Result<IMFMediaType> {
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    t.SetGUID(&MF_MT_SUBTYPE, kind)?;
    t.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
    t.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1))?;
    t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
    t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
    t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
    t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
    t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
    t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
    Ok(t)
}

unsafe fn sound_type(kind: &GUID) -> windows::core::Result<IMFMediaType> {
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
    t.SetGUID(&MF_MT_SUBTYPE, kind)?;
    t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, SAMPLE_RATE)?;
    t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
    t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
    Ok(t)
}

unsafe fn sample_of(data: &[u8], at: i64, lasts: i64) -> windows::core::Result<IMFSample> {
    let buffer = MFCreateMemoryBuffer(data.len() as u32)?;
    let mut to = std::ptr::null_mut();
    buffer.Lock(&mut to, None, None)?;
    std::ptr::copy_nonoverlapping(data.as_ptr(), to, data.len());
    buffer.Unlock()?;
    buffer.SetCurrentLength(data.len() as u32)?;
    let sample = MFCreateSample()?;
    sample.AddBuffer(&buffer)?;
    sample.SetSampleTime(at)?;
    sample.SetSampleDuration(lasts)?;
    Ok(sample)
}

pub struct VideoWriter {
    writer: IMFSinkWriter,
    video: u32,
    audio: u32,
    frame_ticks: i64,
    _mf: MediaFoundation,
}

impl VideoWriter {
    pub fn create(path: &Path, width: u32, height: u32, fps: u32) -> Result<Self, String> {
        let tries: &[bool] = if width < 256 || height < 256 { &[false] } else { &[true, false] };
        let mut last = String::new();
        for &on_card in tries {
            let mf = MediaFoundation::start()?;
            match unsafe { Self::open(path, (width, height, fps), on_card) } {
                Ok((writer, video, audio)) => {
                    return Ok(Self {
                        writer,
                        video,
                        audio,
                        frame_ticks: TICKS_PER_SECOND / fps as i64,
                        _mf: mf,
                    })
                }
                Err(e) => last = failed("Windows can't make this video")(e),
            }
        }
        Err(last)
    }

    unsafe fn open(
        path: &Path,
        size: (u32, u32, u32),
        on_card: bool,
    ) -> windows::core::Result<(IMFSinkWriter, u32, u32)> {
        let options = attributes(&[
            (MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, on_card as u32),
            (MF_SINK_WRITER_DISABLE_THROTTLING, 1),
        ])?;
        let url = HSTRING::from(path.as_os_str());
        let writer = MFCreateSinkWriterFromURL(&url, None, &options)?;

        let (width, height, fps) = size;
        let out = picture_type(&MFVideoFormat_H264, size)?;
        let bits = width as f64 * height as f64 * fps as f64 * 0.12;
        out.SetUINT32(&MF_MT_AVG_BITRATE, bits.clamp(1_500_000.0, 40_000_000.0) as u32)?;
        out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
        out.SetUINT32(&MF_MT_MAX_KEYFRAME_SPACING, fps * 2)?;
        let video = writer.AddStream(&out)?;
        let given = picture_type(&MFVideoFormat_NV12, size)?;
        given.SetUINT32(&MF_MT_DEFAULT_STRIDE, width)?;
        let quality = attributes(&[
            (CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_Quality.0 as u32),
            (CODECAPI_AVEncCommonQuality, 75),
            (CODECAPI_AVEncMPVGOPSize, fps * 2),
            (CODECAPI_AVEncMPVDefaultBPictureCount, 0),
        ])?;
        if writer.SetInputMediaType(video, &given, &quality).is_err() {
            writer.SetInputMediaType(video, &given, None)?;
        }

        let out = sound_type(&MFAudioFormat_AAC)?;
        out.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 20_000)?;
        let audio = writer.AddStream(&out)?;
        let given = sound_type(&MFAudioFormat_PCM)?;
        given.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
        given.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, SAMPLE_RATE * 4)?;
        writer.SetInputMediaType(audio, &given, None)?;
        writer.BeginWriting()?;
        Ok((writer, video, audio))
    }

    pub fn picture(&mut self, nv12: &[u8], at: i64) -> Result<(), String> {
        unsafe {
            self.writer.WriteSample(
                self.video,
                &sample_of(nv12, at, self.frame_ticks).map_err(failed("Out of memory"))?,
            )
        }
        .map_err(failed("Could not write the video"))
    }

    pub fn sound(&mut self, samples: &[i16], first: u64) -> Result<(), String> {
        let ticks = |n: u64| (n as i64) * TICKS_PER_SECOND / SAMPLE_RATE as i64;
        let count = samples.len() as u64 / 2;
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let at = ticks(first);
        unsafe {
            self.writer.WriteSample(
                self.audio,
                &sample_of(&bytes, at, ticks(first + count) - at).map_err(failed("Out of memory"))?,
            )
        }
        .map_err(failed("Could not write the sound"))
    }

    pub fn finish(self) -> Result<(), String> {
        unsafe { self.writer.Finalize() }.map_err(failed("Could not finish the video"))
    }
}

pub struct VideoReader {
    reader: IMFSourceReader,
    layout: Layout,
    pub duration_ms: u64,
    _mf: MediaFoundation,
}

const PICTURES: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

impl VideoReader {
    pub fn open(path: &Path) -> Result<Self, String> {
        let mf = MediaFoundation::start()?;
        let opened = unsafe {
            (|| -> windows::core::Result<_> {
                let url = HSTRING::from(path.as_os_str());
                let reader = MFCreateSourceReaderFromURL(&url, None)?;
                reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
                reader.SetStreamSelection(PICTURES, true)?;
                let want = MFCreateMediaType()?;
                want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                want.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
                reader.SetCurrentMediaType(PICTURES, None, &want)?;
                let length = reader
                    .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)?;
                let ticks = u64::try_from(&length)?;
                let layout = read_layout(&reader)?;
                Ok((reader, layout, ticks / 10_000))
            })()
        };
        let (reader, layout, duration_ms) = opened.map_err(failed("This video can't be opened"))?;
        Ok(Self { reader, layout, duration_ms, _mf: mf })
    }

    pub fn size(&self) -> (u32, u32) {
        (self.layout.width as u32, self.layout.height as u32)
    }

    pub fn jump_to(&mut self, ms: u64) -> Result<(), String> {
        let to = PROPVARIANT::from(ms as i64 * 10_000);
        unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &to) }
            .map_err(failed("Could not find that part of the video"))
    }

    pub fn next(&mut self, wanted: impl Fn(u64) -> bool) -> Result<Option<(u64, Option<RgbImage>)>, String> {
        let bad = failed("The video can't be read");
        loop {
            let (mut flags, mut at, mut sample) = (0u32, 0i64, None);
            unsafe {
                self.reader
                    .ReadSample(PICTURES, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample))
                    .map_err(&bad)?;
                if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                    self.layout = read_layout(&self.reader).map_err(&bad)?;
                }
                let Some(sample) = sample else {
                    if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                        return Ok(None);
                    }
                    continue;
                };
                let ms = (at.max(0) / 10_000) as u64;
                if !wanted(ms) {
                    return Ok(Some((ms, None)));
                }
                let buffer = sample.ConvertToContiguousBuffer().map_err(&bad)?;
                let (mut data, mut len) = (std::ptr::null_mut(), 0u32);
                buffer.Lock(&mut data, None, Some(&mut len)).map_err(&bad)?;
                let bytes = std::slice::from_raw_parts(data, len as usize);
                let rgb = nv12_to_rgb(bytes, self.layout);
                let _ = buffer.Unlock();
                let (w, h) = self.size();
                let picture = RgbImage::from_raw(w, h, rgb?).ok_or("The video has a wrong size")?;
                return Ok(Some((ms, Some(picture))));
            }
        }
    }
}

unsafe fn read_layout(reader: &IMFSourceReader) -> windows::core::Result<Layout> {
    let t = reader.GetCurrentMediaType(PICTURES)?;
    let size = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
    let (coded_w, coded_h) = ((size >> 32) as usize, size as u32 as usize);
    let stride = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).unwrap_or(coded_w as u32) as usize;
    let mut area = MFVideoArea::default();
    let bytes = std::slice::from_raw_parts_mut(
        &mut area as *mut MFVideoArea as *mut u8,
        std::mem::size_of::<MFVideoArea>(),
    );
    let known = t.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes, None).is_ok();
    let (width, height) = if known && area.Area.cx > 0 && area.Area.cy > 0 {
        (area.Area.cx as usize, area.Area.cy as usize)
    } else {
        (coded_w, coded_h)
    };
    Ok(Layout { stride: stride.max(coded_w), rows: coded_h, width, height })
}

pub struct VideoInfo {
    pub duration_ms: u64,
    pub first_picture: RgbImage,
}

pub fn look_at(path: &Path) -> Result<VideoInfo, String> {
    let mut reader = VideoReader::open(path)?;
    let (_, picture) = reader.next(|_| true)?.ok_or("The video is empty")?;
    Ok(VideoInfo { duration_ms: reader.duration_ms, first_picture: picture.ok_or("The video is empty")? })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yuv::bgra_to_nv12;

    fn write(path: &Path, (w, h): (u32, u32), fps: u32, frames: i64) {
        let mut v = VideoWriter::create(path, w, h, fps).unwrap();
        let mut nv12 = Vec::new();
        for n in 0..frames {
            let g = (40 + n * 3 % 180) as u8;
            let mut bgra = [g, g, g, 255].repeat((w * h) as usize);
            for y in 0..16 {
                for x in 0..16 {
                    let i = ((y * w + x) * 4) as usize;
                    bgra[i..i + 3].copy_from_slice(&[68, 68, 239]);
                }
            }
            bgra_to_nv12(&bgra, w as usize, h as usize, &mut nv12);
            v.picture(&nv12, n * TICKS_PER_SECOND / fps as i64).unwrap();
        }
        let sound: Vec<i16> = (0..SAMPLE_RATE as i64 * frames / fps as i64)
            .flat_map(|i| [((i as f64 * 0.0576).sin() * 9000.0) as i16; 2])
            .collect();
        for (i, part) in sound.chunks(960 * 2).enumerate() {
            v.sound(part, i as u64 * 960).unwrap();
        }
        v.finish().unwrap();
    }

    #[test]
    fn what_goes_in_comes_out() {
        let dir = tempfile::tempdir().unwrap();
        for (w, h) in [(1280, 720), (402, 334), (64, 64), (1918, 1078)] {
            let path = dir.path().join(format!("{w}.mp4"));
            write(&path, (w, h), 30, 45);
            let mut r = VideoReader::open(&path).unwrap();
            assert_eq!(r.size(), (w, h));
            assert!((1450..1600).contains(&r.duration_ms), "{}", r.duration_ms);
            let mut n = 0;
            while let Some((ms, picture)) = r.next(|_| true).unwrap() {
                let p = picture.unwrap();
                assert!((ms as i64 - n * 1000 / 30).abs() <= 2, "{n} at {ms}");
                let g = p.get_pixel(w / 2 + 9, h - 2).0;
                let want = 40 + n * 3 % 180;
                assert!(g.iter().all(|&c| (c as i64 - want).abs() <= 6), "{w} {n}: {g:?} not {want}");
                let red = p.get_pixel(6, 6).0;
                assert!(red[0] > 215 && red[1] < 95 && red[2] < 95, "{red:?}");
                n += 1;
            }
            assert_eq!(n, 45);
        }
    }

    #[test]
    fn jumping_starts_at_or_before_the_wanted_time() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a b ü.mp4");
        write(&path, (320, 256), 30, 200);
        let mut r = VideoReader::open(&path).unwrap();
        r.jump_to(5000).unwrap();
        let (ms, _) = r.next(|_| false).unwrap().unwrap();
        assert!((2500..=5000).contains(&ms), "{ms}");
        let info = look_at(&path).unwrap();
        assert_eq!(info.first_picture.dimensions(), (320, 256));
    }

    #[test]
    fn a_broken_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.mp4");
        std::fs::write(&path, b"not a video at all").unwrap();
        assert!(look_at(&path).is_err());
    }
}

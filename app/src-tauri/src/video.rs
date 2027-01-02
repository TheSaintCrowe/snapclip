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

unsafe fn pcm_type() -> windows::core::Result<IMFMediaType> {
    let t = sound_type(&MFAudioFormat_PCM)?;
    t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
    t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, SAMPLE_RATE * 4)?;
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
    audio: Option<u32>,
    frame_ticks: i64,
    _mf: MediaFoundation,
}

impl VideoWriter {
    pub fn create(path: &Path, width: u32, height: u32, fps: u32) -> Result<Self, String> {
        Self::create_with(path, (width, height, fps), true)
    }

    fn create_with(path: &Path, (width, height, fps): (u32, u32, u32), sound: bool) -> Result<Self, String> {
        let tries: &[bool] = if width < 256 || height < 256 { &[false] } else { &[true, false] };
        let mut last = String::new();
        for &on_card in tries {
            let mf = MediaFoundation::start()?;
            match unsafe { Self::open(path, (width, height, fps), sound, on_card) } {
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
        sound: bool,
        on_card: bool,
    ) -> windows::core::Result<(IMFSinkWriter, u32, Option<u32>)> {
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

        let audio = if sound {
            let out = sound_type(&MFAudioFormat_AAC)?;
            out.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 20_000)?;
            let audio = writer.AddStream(&out)?;
            writer.SetInputMediaType(audio, &pcm_type()?, None)?;
            Some(audio)
        } else {
            None
        };
        writer.BeginWriting()?;
        Ok((writer, video, audio))
    }

    pub fn picture(&mut self, nv12: &[u8], at: i64) -> Result<(), String> {
        self.picture_lasting(nv12, at, self.frame_ticks)
    }

    fn picture_lasting(&mut self, nv12: &[u8], at: i64, lasts: i64) -> Result<(), String> {
        unsafe {
            self.writer.WriteSample(self.video, &sample_of(nv12, at, lasts).map_err(failed("Out of memory"))?)
        }
        .map_err(failed("Could not write the video"))
    }

    pub fn sound(&mut self, samples: &[i16], first: u64) -> Result<(), String> {
        let ticks = |n: u64| (n as i64) * TICKS_PER_SECOND / SAMPLE_RATE as i64;
        let count = samples.len() as u64 / 2;
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let at = ticks(first);
        let audio = self.audio.ok_or("This video has no sound track")?;
        unsafe {
            self.writer.WriteSample(
                audio,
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
        let Some((at, sample)) = self.read()? else {
            return Ok(None);
        };
        let ms = (at.max(0) / 10_000) as u64;
        if !wanted(ms) {
            return Ok(Some((ms, None)));
        }
        let layout = self.layout;
        let rgb = with_bytes(&sample, |bytes| nv12_to_rgb(bytes, layout))??;
        let (w, h) = self.size();
        let picture = RgbImage::from_raw(w, h, rgb).ok_or("The video has a wrong size")?;
        Ok(Some((ms, Some(picture))))
    }

    /// The next picture as tightly packed NV12 in `out`, and when it is shown, in ticks.
    fn next_nv12(&mut self, out: &mut Vec<u8>) -> Result<Option<i64>, String> {
        let Some((at, sample)) = self.read()? else {
            return Ok(None);
        };
        let layout = self.layout;
        with_bytes(&sample, |bytes| pack_nv12(bytes, layout, out))??;
        Ok(Some(at))
    }

    fn read(&mut self) -> Result<Option<(i64, IMFSample)>, String> {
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
            }
            match sample {
                Some(sample) => return Ok(Some((at, sample))),
                None if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 => return Ok(None),
                None => {}
            }
        }
    }

    /// Pictures a second, as the file says. Recordings with uneven timing report an average.
    fn fps(&self) -> u32 {
        let rate =
            unsafe { self.reader.GetCurrentMediaType(PICTURES).and_then(|t| t.GetUINT64(&MF_MT_FRAME_RATE)) };
        match rate {
            Ok(r) if r >> 32 > 0 && r as u32 > 0 => {
                (((r >> 32) as f64 / (r as u32) as f64).round() as u32).clamp(1, 120)
            }
            _ => 30,
        }
    }
}

fn with_bytes<T>(sample: &IMFSample, look: impl FnOnce(&[u8]) -> T) -> Result<T, String> {
    let bad = failed("The video can't be read");
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer().map_err(&bad)?;
        let (mut data, mut len) = (std::ptr::null_mut(), 0u32);
        buffer.Lock(&mut data, None, Some(&mut len)).map_err(&bad)?;
        let out = look(std::slice::from_raw_parts(data, len as usize));
        let _ = buffer.Unlock();
        Ok(out)
    }
}

/// Drops the row padding and anything outside the visible area.
fn pack_nv12(data: &[u8], l: Layout, out: &mut Vec<u8>) -> Result<(), String> {
    if l.width > l.stride
        || l.height > l.rows
        || !l.width.is_multiple_of(2)
        || !l.height.is_multiple_of(2)
        || data.len() < l.stride * l.rows * 3 / 2
    {
        return Err("The video has an unexpected format".to_string());
    }
    let (luma, color) = data.split_at(l.stride * l.rows);
    out.clear();
    for row in luma.chunks(l.stride).take(l.height).chain(color.chunks(l.stride).take(l.height / 2)) {
        out.extend_from_slice(&row[..l.width]);
    }
    Ok(())
}

const SOUND: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;

/// Reads the sound track as 48 kHz stereo 16-bit.
struct SoundReader {
    reader: IMFSourceReader,
    _mf: MediaFoundation,
}

impl SoundReader {
    /// `None` when the video has no sound track.
    fn open(path: &Path) -> Result<Option<Self>, String> {
        let mf = MediaFoundation::start()?;
        let opened = unsafe {
            (|| -> windows::core::Result<_> {
                let url = HSTRING::from(path.as_os_str());
                let reader = MFCreateSourceReaderFromURL(&url, None)?;
                reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
                match reader.SetStreamSelection(SOUND, true) {
                    Err(e) if e.code() == MF_E_INVALIDSTREAMNUMBER => return Ok(None),
                    other => other?,
                }
                reader.SetCurrentMediaType(SOUND, None, &pcm_type()?)?;
                Ok(Some(reader))
            })()
        };
        let reader = opened.map_err(failed("The sound can't be opened"))?;
        Ok(reader.map(|reader| Self { reader, _mf: mf }))
    }

    fn jump_to(&mut self, ticks: i64) -> Result<(), String> {
        let to = PROPVARIANT::from(ticks);
        unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &to) }
            .map_err(failed("Could not find that part of the sound"))
    }

    /// When the next piece plays, in ticks, and its samples (left, right, left, right...).
    fn next(&mut self) -> Result<Option<(i64, Vec<i16>)>, String> {
        let bad = failed("The sound can't be read");
        loop {
            let (mut flags, mut at, mut sample) = (0u32, 0i64, None);
            unsafe {
                self.reader
                    .ReadSample(SOUND, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample))
                    .map_err(&bad)?;
            }
            match sample {
                Some(sample) => {
                    let samples = with_bytes(&sample, |bytes| {
                        bytes.as_chunks::<2>().0.iter().map(|&b| i16::from_le_bytes(b)).collect()
                    })?;
                    return Ok(Some((at, samples)));
                }
                None if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 => return Ok(None),
                None => {}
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

pub const MIN_TRIM_MS: u64 = 100;
/// Picture times in a file can be off from the round number by a hair.
const HAIR: i64 = TICKS_PER_SECOND / 1000;

fn sample_at(ticks: i64) -> i64 {
    (ticks as i128 * SAMPLE_RATE as i128 / TICKS_PER_SECOND as i128) as i64
}

/// The sound between two points of the source, handed to the writer as the pictures go.
struct SoundPart {
    reader: SoundReader,
    first: i64,
    end: i64,
    done: i64,
    expected: Option<i64>,
    over: bool,
}

impl SoundPart {
    fn open(source: &Path, from: i64, to: i64) -> Result<Option<Self>, String> {
        let Some(mut reader) = SoundReader::open(source)? else {
            return Ok(None);
        };
        // A little early, so the decoder has settled by the time the part starts.
        if from > TICKS_PER_SECOND / 2 {
            reader.jump_to(from - TICKS_PER_SECOND / 2)?;
        }
        let (first, end) = (sample_at(from), sample_at(to));
        Ok(Some(Self { reader, first, end, done: first, expected: None, over: false }))
    }

    fn write_until(&mut self, video: &mut VideoWriter, ticks: i64) -> Result<(), String> {
        while !self.over && self.done < self.first + sample_at(ticks) {
            let Some((at, samples)) = self.reader.next()? else {
                self.over = true;
                break;
            };
            let mut begin = sample_at(at);
            if let Some(expected) = self.expected.filter(|e| (e - begin).abs() < SAMPLE_RATE as i64 / 100) {
                begin = expected;
            }
            let after = begin + samples.len() as i64 / 2;
            self.expected = Some(after);
            let (low, high) = (begin.max(self.done), after.min(self.end));
            if low < high {
                let part = &samples[(low - begin) as usize * 2..(high - begin) as usize * 2];
                video.sound(part, (low - self.first) as u64)?;
                self.done = high;
            }
            self.over = after >= self.end;
        }
        Ok(())
    }
}

/// Removes a half-made file unless it was finished.
struct Unfinished<'a>(Option<&'a Path>);

impl Drop for Unfinished<'_> {
    fn drop(&mut self) {
        if let Some(path) = self.0 {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Writes the part of `source` between two times to `target`, starting at zero.
/// `progress` gets a percentage and returns false to stop. Returns the picture size,
/// or `None` when stopped. No file is left behind unless it returns a size.
pub fn trim(
    source: &Path,
    target: &Path,
    (from_ms, to_ms): (u64, u64),
    mut progress: impl FnMut(u32) -> bool,
) -> Result<Option<(u32, u32)>, String> {
    let mut pictures = VideoReader::open(source)?;
    let to_ms = to_ms.min(pictures.duration_ms);
    if from_ms.saturating_add(MIN_TRIM_MS) > to_ms {
        return Err("Choose a longer part of the video".to_string());
    }
    let (from, to) = (from_ms as i64 * 10_000, to_ms as i64 * 10_000);
    let (width, height) = pictures.size();
    let mut sound = SoundPart::open(source, from, to)?;
    // Declared before the writer, so the writer has let go of the file when this removes it.
    let mut unfinished = Unfinished(Some(target));
    let mut video = VideoWriter::create_with(target, (width, height, pictures.fps()), sound.is_some())?;

    let (mut held, mut next) = (Vec::new(), Vec::new());
    if from_ms > 0 {
        pictures.jump_to(from_ms)?;
    }
    let mut held_at = pictures.next_nv12(&mut held)?;
    if held_at.is_none_or(|at| at > from + HAIR) && from_ms > 0 {
        pictures.jump_to(0)?;
        held_at = pictures.next_nv12(&mut held)?;
    }
    let mut held_at = held_at.ok_or("The video is empty")?;
    loop {
        let coming = pictures.next_nv12(&mut next)?;
        // Still before the start: the later picture is the one on screen there.
        if let Some(at) = coming.filter(|&at| at <= from + HAIR) {
            std::mem::swap(&mut held, &mut next);
            held_at = at;
            continue;
        }
        let start = if held_at <= from + HAIR { 0 } else { held_at - from };
        let end = coming.map_or(to, |at| at.min(to)) - from;
        video.picture_lasting(&held, start, (end - start).max(1))?;
        if let Some(sound) = &mut sound {
            sound.write_until(&mut video, end)?;
        }
        if !progress((end * 100 / (to - from)).clamp(0, 100) as u32) {
            return Ok(None);
        }
        let Some(at) = coming.filter(|&at| at < to - HAIR) else {
            break;
        };
        std::mem::swap(&mut held, &mut next);
        held_at = at;
    }
    if let Some(sound) = &mut sound {
        sound.write_until(&mut video, to - from)?;
    }
    video.finish()?;
    unfinished.0 = None;
    Ok(Some((width, height)))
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

    /// Gray that names the picture number, and a short beep at each given second.
    fn write_timed(path: &Path, (w, h): (u32, u32), times_ms: &[i64], end_ms: i64, beeps: Option<&[f64]>) {
        let mut v = VideoWriter::create_with(path, (w, h, 30), beeps.is_some()).unwrap();
        let mut nv12 = Vec::new();
        for (n, &ms) in times_ms.iter().enumerate() {
            let g = shade(n);
            bgra_to_nv12(&[g, g, g, 255].repeat((w * h) as usize), w as usize, h as usize, &mut nv12);
            let next = times_ms.get(n + 1).copied().unwrap_or(end_ms);
            v.picture_lasting(&nv12, ms * 10_000, (next - ms) * 10_000).unwrap();
        }
        if let Some(beeps) = beeps {
            let sound: Vec<i16> = (0..SAMPLE_RATE as i64 * end_ms / 1000)
                .flat_map(|i| {
                    let t = i as f64 / SAMPLE_RATE as f64;
                    let on = beeps.iter().any(|&b| t >= b && t < b + 0.1);
                    [if on { ((i as f64 * 0.13).sin() * 12000.0) as i16 } else { 0 }; 2]
                })
                .collect();
            for (i, part) in sound.chunks(960 * 2).enumerate() {
                v.sound(part, i as u64 * 960).unwrap();
            }
        }
        v.finish().unwrap();
    }

    fn shade(n: usize) -> u8 {
        (30 + n % 20 * 10) as u8
    }

    fn every_30th(count: i64) -> Vec<i64> {
        (0..count).map(|n| (n * 1000 + 15) / 30).collect()
    }

    /// Each picture's time in ms and its gray.
    fn shown(path: &Path) -> Vec<(u64, u8)> {
        let mut r = VideoReader::open(path).unwrap();
        let mut out = Vec::new();
        while let Some((ms, picture)) = r.next(|_| true).unwrap() {
            let p = picture.unwrap();
            out.push((ms, p.get_pixel(p.width() / 2, p.height() - 2).0[1]));
        }
        out
    }

    fn is_picture(gray: u8, n: usize) -> bool {
        (gray as i32 - shade(n) as i32).abs() <= 4
    }

    /// When the sound first gets loud, in seconds, and where it ends.
    fn heard(path: &Path) -> (Vec<f64>, f64) {
        let mut r = SoundReader::open(path).unwrap().unwrap();
        let (mut beeps, mut end, mut quiet) = (Vec::new(), 0.0, SAMPLE_RATE as usize);
        while let Some((at, samples)) = r.next().unwrap() {
            let begin = at as f64 / TICKS_PER_SECOND as f64;
            for (i, pair) in samples.as_chunks::<2>().0.iter().enumerate() {
                if pair[0].unsigned_abs() > 4000 {
                    if quiet > SAMPLE_RATE as usize / 20 {
                        beeps.push(begin + i as f64 / SAMPLE_RATE as f64);
                    }
                    quiet = 0;
                } else {
                    quiet += 1;
                }
            }
            end = begin + samples.len() as f64 / 2.0 / SAMPLE_RATE as f64;
        }
        (beeps, end)
    }

    #[test]
    fn a_trim_has_the_right_pictures_and_sound() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("in.mp4"), dir.path().join("out ü.mp4"));
        write_timed(&from, (640, 360), &every_30th(240), 8000, Some(&[1.0, 4.0, 6.0]));
        let original = std::fs::read(&from).unwrap();
        // Starts and ends between keyframes (they are 2 s apart).
        let mut last = 0;
        let size = trim(&from, &to, (3500, 6500), |p| {
            assert!(p >= last && p <= 100);
            last = p;
            true
        });
        assert_eq!(size.unwrap(), Some((640, 360)));
        assert_eq!(std::fs::read(&from).unwrap(), original);

        let length = VideoReader::open(&to).unwrap().duration_ms;
        assert!((2970..=3060).contains(&length), "{length}");
        let pictures = shown(&to);
        assert_eq!(pictures.len(), 90);
        assert_eq!(pictures[0].0, 0);
        assert!(is_picture(pictures[0].1, 105), "first is {}", pictures[0].1);
        assert!(is_picture(pictures[89].1, 194), "last is {}", pictures[89].1);
        assert!((2960..=2970).contains(&pictures[89].0), "{}", pictures[89].0);

        let (before, _) = heard(&from);
        let (beeps, end) = heard(&to);
        assert_eq!((before.len(), beeps.len()), (3, 2), "{before:?} {beeps:?}");
        assert!((beeps[0] - (before[1] - 3.5)).abs() <= 0.005, "{before:?} {beeps:?}");
        assert!((beeps[1] - (before[2] - 3.5)).abs() <= 0.005, "{before:?} {beeps:?}");
        assert!((2.97..=3.06).contains(&end), "sound ends at {end}");
    }

    #[test]
    fn uneven_timing_is_kept_and_the_picture_on_screen_comes_first() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("in.mp4"), dir.path().join("out.mp4"));
        write_timed(&from, (320, 240), &[0, 100, 150, 900, 2500, 2540, 4000], 5000, None);
        trim(&from, &to, (1200, 4500), |_| true).unwrap().unwrap();
        let pictures = shown(&to);
        let times: Vec<u64> = pictures.iter().map(|p| p.0).collect();
        assert_eq!(times.len(), 4, "{times:?}");
        for (i, (want, n)) in [(0, 3), (1300, 4), (1340, 5), (2800, 6)].into_iter().enumerate() {
            assert!((times[i] as i64 - want).abs() <= 2, "{times:?}");
            assert!(is_picture(pictures[i].1, n), "{i}: {}", pictures[i].1);
        }
        let length = VideoReader::open(&to).unwrap().duration_ms;
        assert!((3280..=3320).contains(&length), "{length}");
        assert!(SoundReader::open(&to).unwrap().is_none());
    }

    #[test]
    fn any_size_can_be_trimmed() {
        let dir = tempfile::tempdir().unwrap();
        for (w, h) in [(402, 334), (1918, 1078), (66, 34)] {
            let (from, to) = (dir.path().join(format!("{w}.mp4")), dir.path().join(format!("{w}t.mp4")));
            write(&from, (w, h), 30, 60);
            assert_eq!(trim(&from, &to, (500, 1500), |_| true).unwrap(), Some((w, h)));
            let mut r = VideoReader::open(&to).unwrap();
            assert_eq!(r.size(), (w, h));
            let p = r.next(|_| true).unwrap().unwrap().1.unwrap();
            let want = 40 + 15 * 3;
            let g = p.get_pixel(w / 2 + 9, h - 2).0;
            assert!(g.iter().all(|&c| (c as i64 - want).abs() <= 6), "{w}: {g:?}");
            let red = p.get_pixel(6, 6).0;
            assert!(red[0] > 215 && red[1] < 95 && red[2] < 95, "{red:?}");
            assert_eq!(shown(&to).len(), 30);
        }
    }

    #[test]
    fn the_whole_video_and_past_the_end() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("in.mp4"), dir.path().join("out.mp4"));
        write_timed(&from, (320, 240), &every_30th(60), 2000, Some(&[0.5]));
        trim(&from, &to, (0, 99_000), |_| true).unwrap().unwrap();
        assert_eq!(shown(&to).len(), 60);
        let length = VideoReader::open(&to).unwrap().duration_ms;
        assert!((1990..=2080).contains(&length), "{length}");
    }

    #[test]
    fn stopping_or_failing_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("in.mp4"), dir.path().join("out.mp4"));
        write_timed(&from, (640, 360), &every_30th(90), 3000, Some(&[1.0]));
        assert_eq!(trim(&from, &to, (0, 3000), |p| p < 40).unwrap(), None);
        assert!(!to.exists());
        for part in [(2000, 1000), (1000, 1050), (3000, 4000), (u64::MAX, u64::MAX)] {
            assert!(trim(&from, &to, part, |_| true).is_err(), "{part:?}");
            assert!(!to.exists());
        }
        std::fs::write(dir.path().join("x.mp4"), b"not a video").unwrap();
        assert!(trim(&dir.path().join("x.mp4"), &to, (0, 1000), |_| true).is_err());
        assert!(!to.exists());
    }

    #[test]
    fn a_broken_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.mp4");
        std::fs::write(&path, b"not a video at all").unwrap();
        assert!(look_at(&path).is_err());
    }
}

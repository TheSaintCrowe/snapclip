use crate::video::{ComThread, SAMPLE_RATE, TICKS_PER_SECOND};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

const WOBBLE: u64 = SAMPLE_RATE as u64 * 40 / 1000;

#[derive(Default)]
struct Track {
    samples: VecDeque<[i16; 2]>,
    start: u64,
}

impl Track {
    fn end(&self) -> u64 {
        self.start + self.samples.len() as u64
    }

    fn place(&mut self, at: u64, sound: &[[i16; 2]]) {
        let mut sound = sound;
        if at > self.end() + WOBBLE {
            let silence = (at - self.end()).min(SAMPLE_RATE as u64 * 10) as usize;
            self.samples.extend(std::iter::repeat_n([0; 2], silence));
        } else if at + WOBBLE < self.end() {
            let late = (self.end() - at).min(sound.len() as u64) as usize;
            sound = &sound[late..];
        }
        self.samples.extend(sound);
    }

    fn take(&mut self, until: u64) -> Vec<[i16; 2]> {
        let count = until.saturating_sub(self.start) as usize;
        let have = count.min(self.samples.len());
        let mut out: Vec<_> = self.samples.drain(..have).collect();
        out.resize(count, [0; 2]);
        self.start += count as u64;
        out
    }
}

struct Source {
    flow: EDataFlow,
    client: Option<(IAudioClient, IAudioCaptureClient)>,
    device: String,
    next_check: Instant,
    track: Track,
    loudness: u32,
}

unsafe fn default_device(flow: EDataFlow) -> windows::core::Result<(IMMDevice, String)> {
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let device = all.GetDefaultAudioEndpoint(flow, eConsole)?;
    let id = device.GetId()?;
    let name = id.to_string().unwrap_or_default();
    windows::Win32::System::Com::CoTaskMemFree(Some(id.0 as *const _));
    Ok((device, name))
}

unsafe fn listen(
    device: &IMMDevice,
    flow: EDataFlow,
) -> windows::core::Result<(IAudioClient, IAudioCaptureClient)> {
    let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 2,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * 4,
        nBlockAlign: 4,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let mut flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    if flow == eRender {
        flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
    }
    client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, TICKS_PER_SECOND / 2, 0, &format, None)?;
    let capture = client.GetService()?;
    client.Start()?;
    Ok((client, capture))
}

impl Source {
    fn new(flow: EDataFlow) -> Self {
        Self {
            flow,
            client: None,
            device: String::new(),
            next_check: Instant::now(),
            track: Track::default(),
            loudness: 0,
        }
    }

    fn close(&mut self) {
        if let Some((client, _)) = self.client.take() {
            let _ = unsafe { client.Stop() };
        }
    }

    fn keep_open(&mut self) -> bool {
        if Instant::now() >= self.next_check {
            self.next_check = Instant::now() + Duration::from_secs(1);
            unsafe {
                match default_device(self.flow) {
                    Ok((device, name)) if self.client.is_none() || name != self.device => {
                        self.close();
                        self.client = listen(&device, self.flow).ok();
                        self.device = name;
                    }
                    Ok(_) => {}
                    Err(_) => self.close(),
                }
            }
        }
        self.client.is_some()
    }

    fn collect(&mut self, place: &impl Fn(i64) -> Option<u64>) {
        let Some((_, capture)) = &self.client else { return };
        let mut lost = false;
        unsafe {
            loop {
                match capture.GetNextPacketSize() {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(_) => {
                        lost = true;
                        break;
                    }
                }
                let (mut data, mut count, mut flags, mut clock) = (std::ptr::null_mut(), 0, 0, 0);
                if capture.GetBuffer(&mut data, &mut count, &mut flags, None, Some(&mut clock)).is_err() {
                    lost = true;
                    break;
                }
                let silence;
                let sound = if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    silence = vec![[0; 2]; count as usize];
                    &silence[..]
                } else {
                    std::slice::from_raw_parts(data as *const [i16; 2], count as usize)
                };
                self.loudness = self.loudness.max(loudness(sound.as_flattened()));
                if let Some(at) = place(clock as i64) {
                    self.track.place(at, sound);
                }
                let _ = capture.ReleaseBuffer(count);
            }
        }
        if lost {
            self.client = None;
            self.next_check = Instant::now() + Duration::from_millis(200);
        }
    }
}

fn mix(a: &[[i16; 2]], b: &[[i16; 2]]) -> Vec<i16> {
    a.iter().zip(b).flat_map(|(a, b)| [a[0].saturating_add(b[0]), a[1].saturating_add(b[1])]).collect()
}

fn loudness(sound: &[i16]) -> u32 {
    let peak = sound.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0) as f32 / 32768.0;
    if peak < 0.001 {
        return 0;
    }
    ((peak.log10() * 20.0 + 60.0) / 60.0 * 100.0).clamp(0.0, 100.0) as u32
}

pub struct Mixer {
    pc: Source,
    mic: Source,
    pub loudness: u32,
    pub mic_missing: bool,
    _com: ComThread,
}

impl Mixer {
    pub fn new() -> Self {
        let com = ComThread::new();
        Self {
            pc: Source::new(eRender),
            mic: Source::new(eCapture),
            loudness: 0,
            mic_missing: false,
            _com: com,
        }
    }

    pub fn collect(
        &mut self,
        (pc_on, mic_on): (bool, bool),
        until: u64,
        place: impl Fn(i64) -> Option<u64>,
    ) -> (u64, Vec<i16>) {
        self.mic_missing = false;
        let mut loudest = 0;
        for (source, on) in [(&mut self.pc, pc_on), (&mut self.mic, mic_on)] {
            source.loudness = 0;
            if !on {
                source.close();
                source.next_check = Instant::now();
            } else if source.keep_open() {
                source.collect(&place);
            } else if source.flow == eCapture {
                self.mic_missing = true;
            }
            loudest = loudest.max(source.loudness);
        }
        let first = self.pc.track.start;
        let sound = mix(&self.pc.track.take(until), &self.mic.track.take(until));
        self.loudness = loudest.max(self.loudness.saturating_sub(6));
        (first, sound)
    }
}

impl Default for Mixer {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Mixer {
    fn drop(&mut self) {
        self.pc.close();
        self.mic.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_after_silence_stays_at_its_time() {
        let mut t = Track::default();
        t.place(0, &[[5; 2]; 480]);
        t.place(48_000, &[[7; 2]; 480]);
        let all = t.take(50_000);
        assert_eq!(all.len(), 50_000);
        assert_eq!((all[479], all[480], all[47_999]), ([5; 2], [0; 2], [0; 2]));
        assert_eq!((all[48_000], all[48_479], all[48_480]), ([7; 2], [7; 2], [0; 2]));
    }

    #[test]
    fn small_wobble_makes_no_gaps_and_late_sound_is_not_doubled() {
        let mut t = Track::default();
        t.place(0, &[[1; 2]; 480]);
        t.place(520, &[[2; 2]; 480]);
        t.place(930, &[[3; 2]; 480]);
        assert_eq!(t.end(), 1440);
        t.take(10_000);
        t.place(5_000, &[[9; 2]; 6_000]);
        assert_eq!(t.take(11_500), [vec![[9; 2]; 1_000], vec![[0; 2]; 500]].concat());
    }

    #[test]
    fn mixing_never_wraps_around() {
        assert_eq!(mix(&[[30_000, -30_000]], &[[20_000, -20_000]]), vec![32_767, -32_768]);
        assert_eq!(loudness(&[0, 0]), 0);
        assert_eq!(loudness(&[i16::MIN]), 100);
        assert!((60..70).contains(&loudness(&[3_300])));
    }

    #[test]
    fn listens_to_the_pc_without_the_microphone() {
        let mut m = Mixer::new();
        for n in 1..=10u64 {
            let (first, sound) = m.collect((true, false), n * 480, |_| Some(0));
            assert_eq!((first, sound.len()), ((n - 1) * 480, 960));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(m.mic.client.is_none() && !m.mic_missing);
    }
}

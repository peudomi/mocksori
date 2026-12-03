//! Microphone capture into a shared ring buffer (mono, device sample rate).

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// Most recent mono samples. Old samples are dropped beyond `capacity`.
pub struct Ring {
    pub samples: VecDeque<f64>,
    pub capacity: usize,
    /// Total number of samples ever pushed; lets readers detect new data.
    pub total: u64,
}

impl Ring {
    fn push_frames<T>(&mut self, data: &[T], channels: usize)
    where
        T: Sample,
        f64: FromSample<T>,
    {
        for frame in data.chunks(channels) {
            let sum: f64 = frame.iter().map(|&s| f64::from_sample(s)).sum();
            self.samples.push_back(sum / channels as f64);
        }
        let excess = self.samples.len().saturating_sub(self.capacity);
        self.samples.drain(..excess);
        self.total += (data.len() / channels) as u64;
    }
}

#[cfg(test)]
impl Ring {
    pub fn push_test(&mut self, data: &[f64]) {
        self.push_frames(data, 1);
    }
}

pub struct Capture {
    pub ring: Arc<Mutex<Ring>>,
    pub sample_rate: f64,
    pub device_name: String,
    _source: Source,
}

enum Source {
    Device(#[allow(dead_code)] cpal::Stream),
    /// Dropping this stops the playback thread.
    File(#[allow(dead_code)] StopOnDrop),
}

struct StopOnDrop(Arc<std::sync::atomic::AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Plays a mono WAV file into the ring buffer in real time, looping, instead of a microphone.
pub fn simulate(path: &std::path::Path) -> Result<Capture, String> {
    let sound = formant::sound::read_wav(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let sample_rate = 1.0 / sound.dx;
    let ring = Arc::new(Mutex::new(Ring {
        samples: VecDeque::new(),
        capacity: (sample_rate * 2.0) as usize,
        total: 0,
    }));
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (r, st) = (ring.clone(), stop.clone());
    std::thread::spawn(move || {
        let block = (sample_rate * 0.01) as usize;
        let start = std::time::Instant::now();
        let mut pushed = 0usize;
        while !st.load(std::sync::atomic::Ordering::Relaxed) {
            let due = (start.elapsed().as_secs_f64() * sample_rate) as usize;
            while pushed + block <= due {
                let chunk: Vec<f64> = (pushed..pushed + block).map(|i| sound.z[i % sound.z.len()]).collect();
                r.lock().unwrap().push_frames(&chunk, 1);
                pushed += block;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    });
    Ok(Capture {
        ring,
        sample_rate,
        device_name: format!("simulated: {}", path.display()),
        _source: Source::File(StopOnDrop(stop)),
    })
}

/// An input device as shown in the device picker.
#[derive(Clone, Debug, PartialEq)]
pub struct InputDeviceInfo {
    /// Stable cpal device id (string form), used to reopen the device and to persist the choice.
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Lists the input devices of the default host. The default device comes first.
pub fn list_inputs() -> Vec<InputDeviceInfo> {
    let host = cpal::default_host();
    let default_id = host.default_input_device().and_then(|d| d.id().ok()).map(|id| id.to_string());
    let mut out: Vec<InputDeviceInfo> = host
        .input_devices()
        .map(|devs| {
            devs.filter_map(|d| {
                let id = d.id().ok()?.to_string();
                let name = d.description().map(|x| x.name().to_owned()).unwrap_or_else(|_| id.clone());
                Some(InputDeviceInfo { is_default: Some(&id) == default_id.as_ref(), id, name })
            })
            .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|d| !d.is_default);
    out
}

/// Starts capturing from the device with `device_id`, or from the default input if `None`.
pub fn start(device_id: Option<&str>) -> Result<Capture, String> {
    let host = cpal::default_host();
    let device = match device_id {
        Some(id) => {
            let parsed: cpal::DeviceId = id.parse().map_err(|e| format!("bad device id {id}: {e}"))?;
            host.device_by_id(&parsed).ok_or_else(|| format!("input device not found: {id}"))?
        }
        None => host.default_input_device().ok_or("no input device")?,
    };
    let device_name = device
        .description()
        .map(|d| d.name().to_owned())
        .unwrap_or_else(|_| "input".into());
    let config = device.default_input_config().map_err(|e| e.to_string())?;
    let sample_rate = config.sample_rate() as f64;
    let channels = config.channels() as usize;
    let device_name = format!("{device_name} ({channels} ch)");
    let ring = Arc::new(Mutex::new(Ring {
        samples: VecDeque::new(),
        capacity: (sample_rate * 2.0) as usize,
        total: 0,
    }));

    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, config.into(), channels, ring.clone()),
        SampleFormat::I16 => build::<i16>(&device, config.into(), channels, ring.clone()),
        SampleFormat::I32 => build::<i32>(&device, config.into(), channels, ring.clone()),
        SampleFormat::U16 => build::<u16>(&device, config.into(), channels, ring.clone()),
        f => return Err(format!("unsupported sample format {f}")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(Capture { ring, sample_rate, device_name, _source: Source::Device(stream) })
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    channels: usize,
    ring: Arc<Mutex<Ring>>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + Send + 'static,
    f64: FromSample<T>,
{
    device
        .build_input_stream(
            config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                if let Ok(mut r) = ring.lock() {
                    r.push_frames(data, channels);
                }
            },
            |err| eprintln!("audio stream error: {err}"),
            None,
        )
        .map_err(|e| e.to_string())
}

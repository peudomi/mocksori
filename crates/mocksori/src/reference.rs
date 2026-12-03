//! Reference recordings: whole-file Praat-equivalent analysis, kept as per-frame points.

use formant::pitch::{sound_to_pitch_filtered_ac, FilteredAcParams};
use formant::{sound_to_formant_burg, BurgParams, Sound};

#[derive(Clone, Debug)]
pub struct RefFrame {
    pub db: f64,
    pub f: [f64; 3],
    pub b: [f64; 3],
}

pub struct Reference {
    pub name: String,
    pub frames: Vec<RefFrame>,
    pub visible: bool,
    /// Voiced F0 values (Hz) of the whole file.
    pub f0: Vec<f64>,
    /// Kept so the analysis can be redone when the formant ceiling changes.
    sound: Sound,
}

impl Reference {
    pub fn load(path: &std::path::Path, params: &BurgParams) -> Result<Self, String> {
        let sound = read_any_wav(path)?;
        let mut r = Reference {
            name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            frames: Vec::new(),
            visible: true,
            f0: Vec::new(),
            sound,
        };
        r.reanalyze(params);
        let pitch = sound_to_pitch_filtered_ac(&r.sound, &FilteredAcParams::default());
        r.f0 = (0..pitch.frames.len()).filter_map(|i| pitch.value(i)).collect();
        Ok(r)
    }

    pub fn reanalyze(&mut self, params: &BurgParams) {
        let f = sound_to_formant_burg(&self.sound, params);
        self.frames = f
            .frames
            .iter()
            .map(|fr| {
                let mut out = RefFrame {
                    db: 10.0 * fr.intensity.max(1e-30).log10(),
                    f: [f64::NAN; 3],
                    b: [f64::NAN; 3],
                };
                for (k, p) in fr.formants.iter().take(3).enumerate() {
                    out.f[k] = p.frequency;
                    out.b[k] = p.bandwidth;
                }
                out
            })
            .collect();
    }

    pub fn max_db(&self) -> f64 {
        self.frames.iter().map(|f| f.db).fold(f64::NEG_INFINITY, f64::max)
    }
}

/// Like `formant::sound::read_wav`, but averages multi-channel files to mono.
fn read_any_wav(path: &std::path::Path) -> Result<Sound, String> {
    let mut reader = hound::WavReader::open(path).map_err(|e| e.to_string())?;
    let spec = reader.spec();
    let ch = spec.channels as usize;
    let interleaved: Vec<f64> = match spec.sample_format {
        hound::SampleFormat::Int => {
            let scale = (1i64 << (spec.bits_per_sample - 1)) as f64;
            reader
                .samples::<i32>()
                .map(|s| s.map(|v| v as f64 / scale))
                .collect::<Result<_, _>>()
                .map_err(|e| e.to_string())?
        }
        hound::SampleFormat::Float => reader
            .samples::<f32>()
            .map(|s| s.map(|v| v as f64))
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?,
    };
    let mono = interleaved.chunks(ch).map(|c| c.iter().sum::<f64>() / ch as f64).collect();
    Ok(Sound::from_samples(mono, spec.sample_rate as f64))
}

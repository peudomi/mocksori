//! Reads a WAV file, runs the Burg formant analysis, and prints one CSV row per frame.
//! Usage: formant_dump <file.wav> [time_step max_formants ceiling window preemph]

use formant::{sound_to_formant_burg, BurgParams};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("usage: formant_dump <file.wav> [dt nformants ceiling window preemph]");
    let mut p = BurgParams::default();
    let num = |i: usize, d: f64| args.get(i).map(|s| s.parse().unwrap()).unwrap_or(d);
    p.time_step = num(2, p.time_step);
    p.max_number_of_formants = num(3, p.max_number_of_formants);
    p.formant_ceiling = num(4, p.formant_ceiling);
    p.window_length = num(5, p.window_length);
    p.pre_emphasis_from = num(6, p.pre_emphasis_from);

    let sound = formant::sound::read_wav(path).expect("cannot read wav (mono PCM/float only)");
    let formant = sound_to_formant_burg(&sound, &p);

    let maxn = formant.max_n_formants;
    let mut header = String::from("frame,time,intensity,n");
    for k in 1..=maxn {
        header.push_str(&format!(",F{k},B{k}"));
    }
    println!("{header}");
    for (i, fr) in formant.frames.iter().enumerate() {
        let mut row = format!("{},{:.17e},{:.17e},{}", i + 1, formant.frame_time(i), fr.intensity, fr.formants.len());
        for k in 0..maxn {
            match fr.formants.get(k) {
                Some(f) => row.push_str(&format!(",{:.17e},{:.17e}", f.frequency, f.bandwidth)),
                None => row.push_str(",,"),
            }
        }
        println!("{row}");
    }
}

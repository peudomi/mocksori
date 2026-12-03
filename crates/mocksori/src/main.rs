//! mocksori: live F1/F2 vowel chart with reference-voice overlay.

mod analysis;
mod audio;
mod reference;

use analysis::{LivePoint, Shared};
use eframe::egui::{self, Color32};
use egui_plot::{Legend, Line, MarkerShape, Plot, PlotPoints, Points};
use formant::realtime::{PitchTailConfig, TailConfig};
use reference::Reference;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Command line: `mocksori [--simulate input.wav] [reference.wav ...]`
struct Args {
    simulate: Option<std::path::PathBuf>,
    references: Vec<std::path::PathBuf>,
}

fn parse_args() -> Args {
    let mut args = Args { simulate: None, references: Vec::new() };
    let mut it = std::env::args_os().skip(1);
    while let Some(a) = it.next() {
        if a == "--simulate" {
            args.simulate = it.next().map(Into::into);
        } else {
            args.references.push(a.into());
        }
    }
    args
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1200.0, 800.0]),
        ..Default::default()
    };
    eframe::run_native("mocksori", options, Box::new(|cc| Ok(Box::new(App::new(cc, parse_args())))))
}

/// Which frames count as "voiced enough" to plot and to summarise.
#[derive(Clone, Copy)]
struct Gate {
    /// Live input: absolute frame intensity threshold (dB re full scale, peak^2).
    live_db: f64,
    /// References: threshold relative to the file's loudest frame.
    ref_rel_db: f64,
    /// Reject frames whose F1 or F2 bandwidth exceeds this (Hz).
    max_bandwidth: f64,
}

impl Gate {
    fn pass_bw(&self, b: &[f64; 3]) -> bool {
        b[0] <= self.max_bandwidth && b[1] <= self.max_bandwidth
    }
}

const STORAGE_DEVICE_KEY: &str = "input_device_id";

struct App {
    simulate: Option<std::path::PathBuf>,
    /// Available microphones and the chosen one (`None` = system default).
    devices: Vec<audio::InputDeviceInfo>,
    device_id: Option<String>,
    shared: Arc<Shared>,
    capture: Option<audio::Capture>,
    status: String,
    gate: Gate,
    trail_seconds: f64,
    summary_seconds: f64,
    references: Vec<Reference>,
}

const REF_COLORS: [Color32; 4] = [
    Color32::from_rgb(120, 160, 220),
    Color32::from_rgb(220, 150, 90),
    Color32::from_rgb(130, 200, 130),
    Color32::from_rgb(200, 120, 200),
];
const LIVE_COLOR: Color32 = Color32::from_rgb(240, 70, 70);

impl App {
    fn new(cc: &eframe::CreationContext<'_>, args: Args) -> Self {
        let shared = Arc::new(Shared {
            config: Mutex::new(TailConfig::default()),
            pitch_config: Mutex::new(PitchTailConfig::default()),
            track: Mutex::new(Default::default()),
            running: Default::default(),
            last_cost: Mutex::new(Duration::ZERO),
        });
        let device_id = cc.storage.and_then(|s| s.get_string(STORAGE_DEVICE_KEY)).filter(|s| !s.is_empty());
        let mut app = App {
            simulate: args.simulate,
            devices: audio::list_inputs(),
            device_id,
            shared,
            capture: None,
            status: String::new(),
            gate: Gate { live_db: -50.0, ref_rel_db: -25.0, max_bandwidth: 500.0 },
            trail_seconds: 1.0,
            summary_seconds: 3.0,
            references: Vec::new(),
        };
        for p in &args.references {
            app.add_reference(p);
        }
        app.start_capture(&cc.egui_ctx);
        app
    }

    fn add_reference(&mut self, path: &std::path::Path) {
        let params = self.shared.config.lock().unwrap().params;
        match Reference::load(path, &params) {
            Ok(r) => self.references.push(r),
            Err(e) => self.status = format!("{}: {e}", path.display()),
        }
    }

    fn start_capture(&mut self, ctx: &egui::Context) {
        let started = match &self.simulate {
            Some(p) => audio::simulate(p),
            None => match audio::start(self.device_id.as_deref()) {
                // A remembered device may be unplugged: fall back to the default input.
                Err(e) if self.device_id.is_some() => {
                    eprintln!("{e}; falling back to default input");
                    self.device_id = None;
                    audio::start(None)
                }
                r => r,
            },
        };
        match started {
            Ok(cap) => {
                self.status = format!("{} @ {} Hz", cap.device_name, cap.sample_rate);
                self.shared.track.lock().unwrap().clear();
                self.shared.running.store(true, Ordering::Relaxed);
                analysis::spawn(cap.ring.clone(), cap.sample_rate, self.shared.clone(), ctx.clone());
                self.capture = Some(cap);
            }
            Err(e) => self.status = format!("audio error: {e}"),
        }
    }

    fn stop_capture(&mut self) {
        self.shared.running.store(false, Ordering::Relaxed);
        self.capture = None;
        // Let the old analysis thread see the flag before a new one starts.
        std::thread::sleep(analysis::HOP * 2);
    }

    fn device_picker(&mut self, ui: &mut egui::Ui) {
        if self.simulate.is_some() {
            return;
        }
        let label = |d: &audio::InputDeviceInfo| {
            if d.is_default { format!("{} (default)", d.name) } else { d.name.clone() }
        };
        let current = match &self.device_id {
            None => "System default".to_owned(),
            Some(id) => self.devices.iter().find(|d| &d.id == id).map(label).unwrap_or_else(|| id.clone()),
        };
        let mut chosen = self.device_id.clone();
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("input_device")
                .selected_text(current)
                .width(240.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen, None, "System default");
                    for d in &self.devices {
                        ui.selectable_value(&mut chosen, Some(d.id.clone()), label(d));
                    }
                });
            if ui.button("⟳").on_hover_text("Rescan devices").clicked() {
                self.devices = audio::list_inputs();
            }
        });
        if chosen != self.device_id {
            self.device_id = chosen;
            let ctx = ui.ctx().clone();
            self.stop_capture();
            self.start_capture(&ctx);
        }
    }

    fn live_points(&self) -> Vec<LivePoint> {
        self.shared.track.lock().unwrap().iter().copied().collect()
    }

    fn live_pass(&self, p: &LivePoint) -> bool {
        p.db >= self.gate.live_db && p.f[1].is_finite() && self.gate.pass_bw(&p.b)
    }

    fn ref_pass(&self, r: &Reference, f: &reference::RefFrame, max_db: f64) -> bool {
        r.visible && f.db >= max_db + self.gate.ref_rel_db && f.f[1].is_finite() && self.gate.pass_bw(&f.b)
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Input");
        self.device_picker(ui);
        ui.label(&self.status);
        ui.horizontal(|ui| {
            if self.capture.is_some() {
                if ui.button("Stop").clicked() {
                    self.stop_capture();
                }
            } else if ui.button("Start").clicked() {
                self.start_capture(ui.ctx());
            }
            let cost = *self.shared.last_cost.lock().unwrap();
            ui.label(format!("analysis {:.1} ms / hop", cost.as_secs_f64() * 1000.0));
        });

        let level = self.shared.track.lock().unwrap().back().map(|p| p.db).unwrap_or(-120.0);
        ui.add(
            egui::ProgressBar::new(((level + 90.0) / 90.0).clamp(0.0, 1.0) as f32)
                .text(format!("level {level:.0} dB")),
        );

        ui.separator();
        ui.heading("Analysis");
        let mut cfg = *self.shared.config.lock().unwrap();
        let old_ceiling = cfg.params.formant_ceiling;
        ui.add(egui::Slider::new(&mut cfg.params.formant_ceiling, 4000.0..=6500.0).step_by(100.0).text("ceiling Hz"));
        ui.horizontal(|ui| {
            if ui.small_button("5000 (male)").clicked() {
                cfg.params.formant_ceiling = 5000.0;
            }
            if ui.small_button("5500 (female)").clicked() {
                cfg.params.formant_ceiling = 5500.0;
            }
        });
        ui.label("Use the same ceiling for live and reference to compare fairly.");
        *self.shared.config.lock().unwrap() = cfg;
        if cfg.params.formant_ceiling != old_ceiling {
            for r in &mut self.references {
                r.reanalyze(&cfg.params);
            }
        }

        ui.separator();
        ui.heading("Gate");
        ui.add(egui::Slider::new(&mut self.gate.live_db, -90.0..=0.0).text("live min dB"));
        ui.add(egui::Slider::new(&mut self.gate.ref_rel_db, -60.0..=0.0).text("ref dB below max"));
        ui.add(egui::Slider::new(&mut self.gate.max_bandwidth, 100.0..=2000.0).text("max B1/B2 Hz"));
        ui.add(egui::Slider::new(&mut self.trail_seconds, 0.2..=5.0).text("trail s"));
        ui.add(egui::Slider::new(&mut self.summary_seconds, 0.5..=10.0).text("summary window s"));

        ui.separator();
        ui.heading("References");
        if ui.button("Load WAV...").clicked()
            && let Some(paths) = rfd::FileDialog::new().add_filter("wav", &["wav"]).pick_files()
        {
            for p in paths {
                self.add_reference(&p);
            }
        }
        let mut remove = None;
        for (i, r) in self.references.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.colored_label(REF_COLORS[i % REF_COLORS.len()], "●");
                ui.checkbox(&mut r.visible, &r.name);
                if ui.small_button("x").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.references.remove(i);
        }

        ui.separator();
        self.summary(ui);
    }

    /// Median F1-F3 of the live input over the summary window vs each visible reference.
    fn summary(&self, ui: &mut egui::Ui) {
        ui.heading("Comparison (median)");
        let live = self.live_points();
        let now = live.last().map(|p| p.t).unwrap_or(0.0);
        let recent: Vec<&LivePoint> =
            live.iter().filter(|p| now - p.t <= self.summary_seconds && self.live_pass(p)).collect();
        let live_med: [f64; 3] = std::array::from_fn(|k| median(recent.iter().map(|p| p.f[k])));
        let live_f0 = median(
            live.iter().filter(|p| now - p.f0_t <= self.summary_seconds && p.db >= self.gate.live_db).map(|p| p.f0),
        );

        egui::Grid::new("summary").striped(true).show(ui, |ui| {
            ui.label("");
            ui.label("F0");
            for k in 1..=3 {
                ui.label(format!("F{k}"));
            }
            ui.end_row();
            ui.colored_label(LIVE_COLOR, format!("live ({})", recent.len()));
            ui.label(fmt_hz(live_f0));
            for v in live_med {
                ui.label(fmt_hz(v));
            }
            ui.end_row();
            for (i, r) in self.references.iter().enumerate().filter(|(_, r)| r.visible) {
                let max_db = r.max_db();
                let frames: Vec<_> = r.frames.iter().filter(|f| self.ref_pass(r, f, max_db)).collect();
                let med: [f64; 3] = std::array::from_fn(|k| median(frames.iter().map(|f| f.f[k])));
                let ref_f0 = median(r.f0.iter().copied());
                ui.colored_label(REF_COLORS[i % REF_COLORS.len()], format!("{} ({})", r.name, frames.len()));
                ui.label(fmt_hz(ref_f0));
                for v in med {
                    ui.label(fmt_hz(v));
                }
                ui.end_row();
                ui.label("  live - ref");
                let d0 = 1200.0 * (live_f0 / ref_f0).log2();
                ui.label(if d0.is_finite() { format!("{d0:+.0} ct") } else { "-".into() });
                for k in 0..3 {
                    let d = live_med[k] - med[k];
                    ui.label(if d.is_finite() { format!("{d:+.0} ({:+.0}%)", 100.0 * d / med[k]) } else { "-".into() });
                }
                ui.end_row();
            }
        });
        ui.label("F0 difference is in cents (100 ct = 1 semitone). Formant medians pool all vowels; compare the same vowel or text for a meaningful diff.");
    }

    fn vowel_chart(&self, ui: &mut egui::Ui, height: f32) {
        let live = self.live_points();
        let now = live.last().map(|p| p.t).unwrap_or(0.0);
        Plot::new("vowel_chart")
            .height(height)
            .invert_x(true)
            .invert_y(true)
            .x_axis_label("F2 (Hz)")
            .y_axis_label("F1 (Hz)")
            .default_x_bounds(500.0, 3200.0)
            .default_y_bounds(150.0, 1200.0)
            .legend(Legend::default())
            .show(ui, |plot| {
                for (i, r) in self.references.iter().enumerate() {
                    if !r.visible {
                        continue;
                    }
                    let max_db = r.max_db();
                    let pts: PlotPoints = r
                        .frames
                        .iter()
                        .filter(|f| self.ref_pass(r, f, max_db))
                        .map(|f| [f.f[1], f.f[0]])
                        .collect();
                    plot.points(
                        Points::new(r.name.clone(), pts)
                            .radius(2.0)
                            .color(REF_COLORS[i % REF_COLORS.len()].gamma_multiply(0.6)),
                    );
                }
                // Trail in age buckets so older points fade out.
                const BUCKETS: usize = 5;
                for bucket in (0..BUCKETS).rev() {
                    let lo = self.trail_seconds * bucket as f64 / BUCKETS as f64;
                    let hi = self.trail_seconds * (bucket + 1) as f64 / BUCKETS as f64;
                    let pts: PlotPoints = live
                        .iter()
                        .filter(|p| (lo..hi).contains(&(now - p.t)) && self.live_pass(p))
                        .map(|p| [p.f[1], p.f[0]])
                        .collect();
                    let alpha = 1.0 - bucket as f32 / BUCKETS as f32;
                    plot.points(Points::new("live", pts).radius(3.0).color(LIVE_COLOR.gamma_multiply(alpha)));
                }
                if let Some(p) = live.last().filter(|p| self.live_pass(p)) {
                    plot.points(
                        Points::new("live", vec![[p.f[1], p.f[0]]])
                            .radius(8.0)
                            .shape(MarkerShape::Circle)
                            .filled(false)
                            .color(LIVE_COLOR),
                    );
                }
            });
    }

    fn f0_track(&self, ui: &mut egui::Ui, height: f32) {
        let live = self.live_points();
        let now = live.last().map(|p| p.t).unwrap_or(0.0);
        let window = 5.0;
        let latest = live.iter().rev().find(|p| p.f0.is_finite() && p.db >= self.gate.live_db).map(|p| p.f0);
        ui.label(format!("F0 now: {}", latest.map(|f| format!("{f:.0} Hz")).unwrap_or("-".into())));
        Plot::new("f0_track")
            .height(height)
            .y_axis_label("F0 (Hz)")
            .default_x_bounds(-window, 0.0)
            .default_y_bounds(50.0, 400.0)
            .legend(Legend::default())
            .allow_drag(false)
            .allow_zoom(false)
            .allow_scroll(false)
            .show(ui, |plot| {
                for (i, r) in self.references.iter().enumerate().filter(|(_, r)| r.visible) {
                    let m = median(r.f0.iter().copied());
                    if m.is_finite() {
                        plot.hline(
                            egui_plot::HLine::new(format!("{} median", r.name), m)
                                .color(REF_COLORS[i % REF_COLORS.len()]),
                        );
                    }
                }
                let pts: PlotPoints = live
                    .iter()
                    .filter(|p| now - p.f0_t <= window && p.f0.is_finite() && p.db >= self.gate.live_db)
                    .map(|p| [p.f0_t - now, p.f0])
                    .collect();
                plot.points(Points::new("F0", pts).radius(2.0).color(Color32::from_rgb(250, 200, 60)));
            });
    }

    fn time_track(&self, ui: &mut egui::Ui) {
        let live = self.live_points();
        let now = live.last().map(|p| p.t).unwrap_or(0.0);
        let window = 5.0;
        Plot::new("time_track")
            .x_axis_label("time (s, 0 = now)")
            .y_axis_label("Hz")
            .default_x_bounds(-window, 0.0)
            .default_y_bounds(0.0, 4000.0)
            .legend(Legend::default())
            .allow_drag(false)
            .allow_zoom(false)
            .allow_scroll(false)
            .show(ui, |plot| {
                let colors = [Color32::from_rgb(240, 70, 70), Color32::from_rgb(70, 160, 240), Color32::from_rgb(90, 190, 90)];
                for (k, color) in colors.into_iter().enumerate() {
                    let pts: PlotPoints = live
                        .iter()
                        .filter(|p| now - p.t <= window && self.live_pass(p) && p.f[k].is_finite())
                        .map(|p| [p.t - now, p.f[k]])
                        .collect();
                    plot.points(Points::new(format!("F{}", k + 1), pts).radius(1.5).color(color));
                }
                let db: PlotPoints = live
                    .iter()
                    .filter(|p| now - p.t <= window)
                    .map(|p| [p.t - now, (p.db + 90.0) * 20.0])
                    .collect();
                plot.line(Line::new("level (scaled)", db).color(Color32::GRAY).width(1.0));
            });
    }
}

impl eframe::App for App {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(STORAGE_DEVICE_KEY, self.device_id.clone().unwrap_or_default());
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::left("controls").default_size(330.0).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.side_panel(ui));
        });
        egui::CentralPanel::default().show(ui, |ui| {
            let h = ui.available_height();
            self.vowel_chart(ui, h * 0.55);
            self.f0_track(ui, h * 0.18);
            self.time_track(ui);
        });
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.shared.running.store(false, Ordering::Relaxed);
    }
}

fn median(it: impl Iterator<Item = f64>) -> f64 {
    let mut v: Vec<f64> = it.filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { 0.5 * (v[n / 2 - 1] + v[n / 2]) }
}

fn fmt_hz(v: f64) -> String {
    if v.is_finite() { format!("{v:.0}") } else { "-".into() }
}

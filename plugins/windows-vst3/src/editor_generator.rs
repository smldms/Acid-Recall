use crate::midi_generator as midi;
use nih_plug_egui::egui;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

struct Clip {
    notes: Vec<midi::Note>,
    steps: u8,
    path: PathBuf,
    _lease: std::fs::File,
}
pub(super) struct Generator {
    pub open: bool,
    options: [midi::Options; 4],
    clips: [Option<Clip>; 4],
    seed: u64,
    notice: String,
    preview: Arc<crate::preview::Shared>,
    pending: Option<crate::midi_drag::Pending>,
    export_path: String,
    export_open: bool,
}
impl Default for Generator {
    fn default() -> Self {
        Self {
            open: false,
            options: std::array::from_fn(|_| midi::Options::default()),
            clips: std::array::from_fn(|_| None),
            seed: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.as_nanos() as u64),
            notice: String::new(),
            preview: Arc::new(crate::preview::Shared::default()),
            pending: None,
            export_path: String::new(),
            export_open: false,
        }
    }
}
impl Generator {
    pub fn new(preview: Arc<crate::preview::Shared>) -> Self {
        Self {
            preview,
            ..Self::default()
        }
    }
    pub fn show(&mut self, ctx: &egui::Context, machine: usize) {
        if let Some(result) = self.pending.as_ref().and_then(|p| p.result()) {
            self.notice = match result {
                Ok(true) => "MIDI transferred.".into(),
                Ok(false) => "Drag cancelled. Pattern retained.".into(),
                Err(e) => e,
            };
            self.pending = None;
        }
        let mut open = self.open;
        egui::Window::new(format!("RANDOM MIDI / {}", super::MACHINES[machine]))
            .id(egui::Id::new("random-midi-window"))
            .open(&mut open)
            .resizable(false)
            .default_width(620.0)
            .show(ctx, |ui| {
                let o = &mut self.options[machine];
                ui.horizontal(|ui| {
                    ui.label("STEPS");
                    ui.add(egui::DragValue::new(&mut o.steps).range(1..=64));
                    for n in [8, 16, 32, 64] {
                        if ui.selectable_label(o.steps == n, n.to_string()).clicked() {
                            o.steps = n;
                        }
                    }
                    ui.label("1 step = 1/16 note");
                });
                if machine < 2 {
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("midi-root")
                            .selected_text(super::NOTES[o.root as usize])
                            .show_ui(ui, |ui| {
                                for i in 0..12 {
                                    ui.selectable_value(&mut o.root, i as u8, super::NOTES[i]);
                                }
                            });
                        egui::ComboBox::from_id_salt("midi-scale")
                            .selected_text(midi::SCALES[o.scale].0)
                            .show_ui(ui, |ui| {
                                for (i, (name, _)) in midi::SCALES.iter().enumerate() {
                                    ui.selectable_value(&mut o.scale, i, *name);
                                }
                            });
                    });
                    ui.add(egui::Slider::new(&mut o.density, 0..=100).text("Note density"));
                    ui.add(egui::Slider::new(&mut o.slides, 0..=100).text("Slides"));
                } else {
                    ui.horizontal(|ui| {
                        for (style, name) in [
                            (midi::DrumStyle::Techno, "Techno"),
                            (midi::DrumStyle::Idm, "IDM"),
                            (midi::DrumStyle::Break, "Break"),
                        ] {
                            ui.selectable_value(&mut o.drum_style, style, name);
                        }
                    });
                    ui.add(egui::Slider::new(&mut o.drum_density, 0..=100).text("Rhythm density"));
                }
                ui.add(egui::Slider::new(&mut o.accents, 0..=100).text("Accents"));
                ui.add(egui::Slider::new(&mut o.variation, 0..=100).text("Variation"));
                if ui.button("RANDOM / GENERATE").clicked() {
                    self.preview.stop();
                    self.export_open = false;
                    self.seed = self.seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
                    let notes = midi::generate(o, machine, self.seed);
                    let steps = o.steps;
                    match save(&midi::midi(&notes, steps), machine, steps)
                        .and_then(|path| crate::midi_files::lease(&path).map(|lease| (path, lease)))
                    {
                        Ok((path, lease)) => {
                            self.clips[machine] = Some(Clip {
                                notes,
                                steps,
                                path,
                                _lease: lease,
                            });
                            self.notice =
                                "Ready. Preview the phrase, then drag MIDI onto your track.".into();
                        }
                        Err(error) => {
                            self.notice = format!("Cannot prepare MIDI file: {error}");
                        }
                    }
                }
                if let Some(clip) = &self.clips[machine] {
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("PREVIEW").clicked() {
                            self.notice = match self.preview.play(&clip.notes, clip.steps, machine)
                            {
                                Ok(()) => "Previewing. Incoming host notes take priority.".into(),
                                Err(e) => e,
                            };
                        }
                        if ui.button("STOP").clicked() {
                            self.preview.stop();
                        }
                        let mut looping = self.preview.looping.load(Ordering::Relaxed);
                        if ui.checkbox(&mut looping, "Loop").changed() {
                            self.preview.looping.store(looping, Ordering::Relaxed);
                        }
                        let drag = ui.add_enabled(
                            self.pending.is_none(),
                            egui::Button::new("DRAG MIDI").sense(egui::Sense::click_and_drag()),
                        );
                        if drag.drag_started() {
                            self.preview.stop();
                            match crate::midi_drag::start(&clip.path) {
                                Ok(pending) => self.pending = Some(pending),
                                Err(e) => self.notice = e,
                            }
                        }
                        if ui.button("EXPORT MIDI").clicked() {
                            let folder = std::env::var_os("USERPROFILE")
                                .map(PathBuf::from)
                                .unwrap_or_else(std::env::temp_dir);
                            self.export_path = folder
                                .join(clip.path.file_name().unwrap())
                                .to_string_lossy()
                                .into_owned();
                            self.export_open = !self.export_open;
                        }
                    });
                    if self.export_open {
                        ui.label("Destination file (.mid), including folder:");
                        ui.text_edit_singleline(&mut self.export_path);
                        if ui.button("SAVE MIDI FILE").clicked() {
                            let path = PathBuf::from(&self.export_path);
                            let result = if path
                                .extension()
                                .is_some_and(|e| e.eq_ignore_ascii_case("mid"))
                            {
                                std::fs::OpenOptions::new()
                                    .write(true)
                                    .create_new(true)
                                    .open(&path)
                                    .and_then(|mut f| {
                                        f.write_all(&midi::midi(&clip.notes, clip.steps))
                                    })
                            } else {
                                Err(std::io::Error::other("Choose a .mid filename"))
                            };
                            match result {
                                Ok(()) => {
                                    self.notice = "MIDI file saved.".into();
                                    self.export_open = false;
                                }
                                Err(e) => {
                                    self.notice =
                                        format!("Cannot save (existing files are preserved): {e}")
                                }
                            }
                        }
                    }
                    ui.label(format!(
                        "Generated: {} steps / {} notes",
                        clip.steps,
                        clip.notes.len()
                    ));
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(590.0, 100.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(rect, 4.0, egui::Color32::from_gray(20));
                    let step = self.preview.step.load(Ordering::Relaxed);
                    if step < u32::from(clip.steps) {
                        let x = rect.left() + rect.width() * step as f32 / f32::from(clip.steps);
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(x, rect.top()),
                                egui::vec2(rect.width() / f32::from(clip.steps), rect.height()),
                            ),
                            0.0,
                            egui::Color32::from_rgb(50, 65, 36),
                        );
                    }
                    let low = clip.notes.iter().map(|n| n.pitch).min().unwrap_or(36);
                    let high = clip
                        .notes
                        .iter()
                        .map(|n| n.pitch)
                        .max()
                        .unwrap_or(48)
                        .max(low + 12);
                    for note in &clip.notes {
                        let x = |tick: u32| {
                            rect.left()
                                + rect.width() * tick as f32
                                    / (f32::from(clip.steps) * midi::STEP as f32)
                        };
                        let y = rect.bottom()
                            - 6.0
                            - f32::from(note.pitch - low) / f32::from(high - low + 1)
                                * (rect.height() - 12.0);
                        ui.painter().rect_filled(
                            egui::Rect::from_min_max(
                                egui::pos2(x(note.start), y),
                                egui::pos2(x(note.end).max(x(note.start) + 2.0), y + 4.0),
                            ),
                            1.0,
                            if note.velocity >= 102 {
                                super::ACID
                            } else {
                                super::DIM
                            },
                        );
                    }
                    ui.label("Fallback: drag the MIDI file from Explorer into your DAW.");
                    if ui.button("OPEN MIDI FILE IN EXPLORER").clicked() {
                        #[cfg(windows)]
                        if let Err(error) = std::process::Command::new("explorer.exe")
                            .arg(format!("/select,{}", clip.path.display()))
                            .spawn()
                        {
                            self.notice = format!("Cannot open Explorer: {error}");
                        }
                    }
                }
                ui.separator();
                ui.label(&self.notice);
                ui.label("The generated phrase stays unchanged until you press RANDOM again.");
            });
        self.open = open;
        if !open {
            self.preview.stop();
        }
        if self.preview.requested.load(Ordering::Relaxed) || self.pending.is_some() {
            ctx.request_repaint();
        }
    }
}
fn save(bytes: &[u8], machine: usize, steps: u8) -> std::io::Result<PathBuf> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let directory = std::env::temp_dir().join("ACID-RECALL-MIDI");
    std::fs::create_dir_all(&directory)?;
    crate::midi_files::cleanup(&directory, std::time::SystemTime::now());
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let names = ["TB-A", "TB-B", "TR-808", "TR-909"];
    let path = directory.join(format!(
        "ACID-{}-{}steps-{}-{}-{}.mid",
        names[machine],
        steps,
        std::process::id(),
        stamp,
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    file.write_all(bytes)?;
    // Keep exports after drop/editor close: some hosts import asynchronously.
    Ok(path)
}

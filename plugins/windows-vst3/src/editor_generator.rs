use crate::{midi_drag, midi_generator as midi};
use nih_plug_egui::egui;
use std::io::Write;
use std::path::PathBuf;

struct Clip {
    notes: Vec<midi::Note>,
    steps: u8,
    path: PathBuf,
}
pub(super) struct Generator {
    pub open: bool,
    options: [midi::Options; 4],
    clips: [Option<Clip>; 4],
    seed: u64,
    pending: Option<midi_drag::Pending>,
    notice: String,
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
            pending: None,
            notice: String::new(),
        }
    }
}
impl Generator {
    pub fn show(&mut self, ctx: &egui::Context, machine: usize) {
        if let Some(result) = self.pending.as_ref().and_then(midi_drag::Pending::result) {
            self.pending = None;
            self.notice = match result {
                Ok(true) => "MIDI copied to the host.".into(),
                Ok(false) => "Drag cancelled. Your generated phrase is still ready.".into(),
                Err(error) => error,
            };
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
                    self.seed = self.seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
                    let notes = midi::generate(o, machine, self.seed);
                    let steps = o.steps;
                    match save(&midi::midi(&notes, steps), machine, steps) {
                        Ok(path) => {
                            self.clips[machine] = Some(Clip { notes, steps, path });
                            self.notice =
                                "Ready. Hold and drag the MIDI button onto your track.".into();
                        }
                        Err(error) => {
                            self.notice = format!("Cannot prepare MIDI file: {error}");
                        }
                    }
                }
                if let Some(clip) = &self.clips[machine] {
                    ui.separator();
                    ui.label(format!(
                        "Generated: {} steps / {} notes",
                        clip.steps,
                        clip.notes.len()
                    ));
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(590.0, 100.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(rect, 4.0, egui::Color32::from_gray(20));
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
                    ui.add_enabled_ui(self.pending.is_none(), |ui| {
                        let drag = ui.add_sized(
                            [590.0, 42.0],
                            egui::Button::new("DRAG MIDI TO YOUR TRACK")
                                .sense(egui::Sense::click_and_drag()),
                        );
                        if drag.drag_started() {
                            match midi_drag::start(&clip.path) {
                                Ok(pending) => {
                                    self.pending = Some(pending);
                                }
                                Err(error) => {
                                    self.notice = error;
                                }
                            }
                        }
                    });
                    ui.label("Drop onto a MIDI track or empty clip slot. Escape cancels the drag.");
                    if ui.button("Show MIDI file in Explorer").clicked() {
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
    }
}
fn save(bytes: &[u8], machine: usize, steps: u8) -> std::io::Result<PathBuf> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let directory = std::env::temp_dir().join("ACID-RECALL-MIDI");
    std::fs::create_dir_all(&directory)?;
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

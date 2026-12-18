//! Studio UI, asynchronous preparation and portable projects.

mod editors;
mod history;
mod limiter;
mod live_patterns;
pub mod midi;
pub mod project;
mod rack;
mod rumble;
#[cfg(test)]
mod tests;
mod transients;
mod tr_import;
mod warp_editor;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};

use eframe::egui::Context;
use orb_engine::studio::{
    Settings, Studio,
    audio_file::{MAX_AUDIO_BYTES, MAX_FILE_BYTES, Wave},
    convolution::{self, Convolver},
};
use orb_player::Command;

use crate::app::App;
use project::{Metadata, Project};

enum Completed {
    Drum(usize, usize, orb_engine::studio::kit::Lane, orb_engine::studio::kit::Lane),
    History(
        Box<history::SamplerState>,
        [Option<Box<Wave>>; 8],
        [bool; 8],
    ),
    Transients(usize, transients::Proposal),
    Init(Box<Studio>, Arc<Wave>),
    Wave(usize, String, Arc<Wave>, Box<Wave>),
    Reverb(String, Arc<Wave>, Box<Convolver>),
    Open(PathBuf, Box<Project>, Box<Studio>),
    Save(
        PathBuf,
        Vec<u8>,
        u64,
        crate::sidechain::Settings,
        Option<u8>,
    ),
}

static ASSET_EPOCH: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
pub(super) struct WaveformCache {
    key: Option<(u64, usize)>,
    peaks: Vec<f32>,
}

impl WaveformCache {
    pub(super) fn get(&mut self, epoch: u64, frames: &[[f32; 2]]) -> &[f32] {
        let key = (epoch, frames.as_ptr() as usize);
        if self.key != Some(key) {
            self.peaks.clear();
            for chunk in frames.chunks(frames.len().div_ceil(2048).max(1)) {
                self.peaks
                    .push(chunk.iter().flatten().fold(0.0f32, |m, v| m.max(v.abs())));
            }
            let maximum = self.peaks.iter().copied().fold(0.0f32, f32::max).max(1e-12);
            for peak in &mut self.peaks {
                *peak /= maximum;
            }
            self.key = Some(key);
        }
        &self.peaks
    }
}

pub struct StudioUi {
    pub(crate) live_patterns: live_patterns::LivePatterns,
    history: history::History,
    history_backup: Option<history::History>,
    pub(crate) history_restoring: bool,
    proposals: [Option<transients::Proposal>; 8],
    wave_views: [WaveformCache; 9],
    warp_peaks: [warp_editor::WarpPeaks; 8],
    waveform_epoch: u64,
    pub(crate) context: Context,
    pub modern: bool,
    pub(crate) limiter_bypassed: bool,
    pub sampler_open: bool,
    pub warp_editor: Option<usize>,
    pub reverb_open: bool,
    pub settings: Settings,
    pub main_panel: midi::acid::MainPanel,
    rumble_bank: rumble::Bank,
    pub performance_macros: crate::live_macros::MacroBank,
    pub names: [String; 8],
    pub waves: [Option<Arc<Wave>>; 8],
    pub ir: Option<Arc<Wave>>,
    pub ir_name: String,
    pub selected: usize,
    pub bar: usize,
    pub follow: bool,
    pub preset: usize,
    pub decay: f64,
    pub fx: Option<String>,
    pub notice: Option<String>,
    pub content: bool,
    pub(crate) opening: bool,
    mix: Option<(crate::sidechain::Settings, Option<u8>)>,
    ready: bool,
    sent: Settings,
    revision: u64,
    midi_mirror_state: Option<(u64, crate::sidechain::Settings)>,
    worker: Option<mpsc::Receiver<Result<Completed, String>>>,
    clipboard: Option<[u8; 16]>,
}

impl Default for StudioUi {
    fn default() -> Self {
        let settings = Settings::default();
        let mut state = Self {
            live_patterns: Default::default(),
            history: Default::default(),
            history_backup: None,
            history_restoring: false,
            proposals: std::array::from_fn(|_| None),
            wave_views: std::array::from_fn(|_| WaveformCache::default()),
            warp_peaks: std::array::from_fn(|_| warp_editor::WarpPeaks::default()),
            waveform_epoch: ASSET_EPOCH.fetch_add(1, Ordering::Relaxed),
            context: Context::default(),
            modern: false,
            limiter_bypassed: false,
            sampler_open: false,
            warp_editor: None,
            reverb_open: false,
            sent: settings.clone(),
            main_panel: Default::default(),
            rumble_bank: Default::default(),
            performance_macros: Default::default(),
            settings,
            names: std::array::from_fn(|i| format!("Sample {:02}", i + 1)),
            waves: std::array::from_fn(|_| None),
            ir: None,
            ir_name: "Concrete chamber".into(),
            selected: 0,
            bar: 0,
            follow: true,
            preset: 1,
            decay: 1.8,
            fx: None,
            notice: None,
            content: false,
            opening: false,
            mix: None,
            ready: false,
            revision: 0,
            midi_mirror_state: None,
            worker: None,
            clipboard: None,
        };
        state.history.reset(history::SamplerState::capture(&state));
        state
    }
}

impl StudioUi {
    pub(crate) fn busy(&self) -> bool {
        self.worker.is_some()
    }
    fn work(
        &mut self,
        ctx: &Context,
        job: impl FnOnce() -> Result<Completed, String> + Send + 'static,
    ) {
        let (tx, rx) = mpsc::sync_channel(1);
        self.worker = Some(rx);
        self.notice = None;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
    }

    pub fn project(
        &self,
        song: Vec<u8>,
        sidechain: crate::sidechain::Settings,
        closed_hat: Option<u8>,
    ) -> Option<Project> {
        Some(Project {
            metadata: Metadata {
                preserve_comp_bypass: false,
                live_patterns: self.live_patterns.clone(),
                macros:self.performance_macros.clone(),scenes:Default::default(),midi:Default::default(),
                settings: self.settings.clone(),
                main_panel: self.main_panel.clone(),
                names: self.names.clone(),
                ir_name: self.ir_name.clone(),
                sidechain,
                closed_hat,
            },
            song,
            waves: self.waves.clone(),
            ir: self.ir.clone()?,
        })
    }

    pub(crate) fn changed(&mut self) {
        self.content = true;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Only the scalar controls shared by the SPACE editor and its rack card.
    fn reverb_controls(&self) -> (bool, [f64; 5], [f64; 4], f64) {
        let s = &self.settings;
        (s.enabled, [s.return_gain, s.predelay_ms, s.width, s.low_cut, s.high_cut], s.sends, s.sampler_bus.reverb_send)
    }
}

impl App {
    fn studio_command(&mut self, command: Command) {
        if let Some(link) = &mut self.link {
            link.effect_command(command);
        }
    }

    /// Studio defaults travel behind the song load, without generating a
    /// user edit or changing the vintage player's new-song constructor.
    pub(crate) fn enable_master_comp(&mut self) {
        self.panel.adopt("mixer.comp_id", 1);
        self.panel.adopt("comp.on", 1);
        self.studio_command(Command::MixerGlobal { id: 1, value: 1 });
        self.studio_command(Command::DeviceParam {
            device: orb_engine::song::Device::Compressor,
            ctrl: 0,
            value: 1,
        });
    }

    /// Only for a blank Studio set. Set the instrument controls themselves,
    /// leaving the two strip faders, AC, master, and imported files untouched.
    pub(crate) fn studio_kick_defaults(&mut self) {
        let map = crate::link::controls();
        for (id, value) in [
            ("tr808.bd_level", 117),
            ("tr808.bd_tone", 115),
            ("tr808.bd_decay", 80),
            ("tr909.bd_level", 109),
            ("tr909.bd_tune", 51),
            ("tr909.bd_attack", 113),
            ("tr909.bd_decay", 80),
        ] {
            let (device, ctrl) = map[id];
            self.panel.adopt(id, i32::from(value));
            self.studio_command(Command::DeviceParam { device, ctrl, value });
        }
        for kit in &mut self.studio.settings.kits {
            Arc::make_mut(kit).impact = 88;
        }
    }

    pub(crate) fn reset_studio(&mut self) {
        self.cancel_scene();
        self.scenes.reset(Default::default());
        self.stage.solo=None;
        self.stage.solo_mask=[false;5];
        self.clear_pads();
        if self.studio.ready {
            self.studio_command(Command::StudioClear);
        }
        let modern = self.studio.modern;
        self.studio = StudioUi {
            modern,
            limiter_bypassed: self.studio.limiter_bypassed,
            ..StudioUi::default()
        };
        self.set_project_midi(Default::default());
        self.studio_mirror();
    }

    pub(crate) fn studio_poll(&mut self, ctx: &Context) {
        self.studio_receive();
        self.studio_finish(ctx);
    }

    pub(crate) fn studio_receive(&mut self) {
        let result = self
            .studio
            .worker
            .as_ref()
            .and_then(|rx| match rx.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err("Studio worker stopped unexpectedly".into()))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            });
        if let Some(result) = result {
            self.studio.worker = None;
            self.studio.opening = false;
            match result {
                Err(e) => {
                    if let Some(history) = self.studio.history_backup.take() {
                        self.studio.history = history;
                    }
                    self.studio.history_restoring = false;
                    self.after_save = None;
                    self.studio.notice = Some(e);
                }
                Ok(Completed::Drum(row, column, prior, voice)) => {
                    self.tr_complete(row, column, prior, voice);
                }
                Ok(Completed::History(state, runtime, changed)) => {
                    self.studio.history_restoring = false;
                    self.studio.history_backup = None;
                    self.sampler_history_apply(*state, runtime, changed);
                }
                Ok(Completed::Transients(lane, proposal)) => {
                    if proposal.matches(&self.studio, lane) {
                        self.studio.proposals[lane] = Some(proposal);
                    } else {
                        self.studio.notice =
                            Some("Sample region changed; detect transients again.".into());
                    }
                }
                Ok(Completed::Init(studio, ir)) => {
                    self.studio.ir = Some(ir);
                    self.studio.ready = true;
                    self.studio_command(Command::Studio(studio));
                }
                Ok(Completed::Wave(lane, name, wave, runtime)) => {
                    self.studio.waveform_epoch = ASSET_EPOCH.fetch_add(1, Ordering::Relaxed);
                    self.studio.names[lane] = name;
                    self.studio.waves[lane] = Some(wave);
                    self.studio.settings.lanes[lane].start = 0.0;
                    self.studio.settings.lanes[lane].end = 1.0;
                    self.studio.settings.lanes[lane].warp = false;
                    self.studio.settings.lanes[lane].warp_bpm = 120.0;
                    self.studio.settings.lanes[lane].warp_beats = 4;
                    self.studio.settings.lanes[lane].warp_grid = false;
                    self.studio.settings.lanes[lane].warp_markers = Default::default();
                    self.studio.changed();
                    self.doc.modified = true;
                    self.studio_command(Command::StudioWave {
                        lane,
                        wave: Some(runtime),
                    });
                }
                Ok(Completed::Reverb(name, ir, processor)) => {
                    self.studio.waveform_epoch = ASSET_EPOCH.fetch_add(1, Ordering::Relaxed);
                    self.studio.ir_name = name;
                    self.studio.ir = Some(ir);
                    self.studio.changed();
                    self.doc.modified = true;
                    self.studio_command(Command::StudioReverb(processor));
                }
                Ok(Completed::Open(path, project, runtime)) => {
                    match crate::session::open_bytes(&project.song, &path.display().to_string()) {
                        Err(e) => self.studio.notice = Some(e),
                        Ok(mut opened) => {
                            // Upgrade legacy Studio defaults before the first audio
                            // block. Keep dedicated channel inserts and saved bypasses.
                            if self.studio.modern
                                && !project.metadata.preserve_comp_bypass
                                && opened.engine.mixer.comp_id <= 1
                            {
                                opened.engine.mixer.comp_id = 1;
                                opened.engine.comp.params[0] = 1;
                            }
                            let settlement = self.settlement;
                            self.adopt(&path, opened);
                            if self.settlement == settlement {
                                return;
                            }
                            self.studio.settings = project.metadata.settings.clone();
                            self.studio.main_panel = project.metadata.main_panel.clone();
                            self.studio.live_patterns = project.metadata.live_patterns.clone();
                            self.scenes.reset(project.metadata.scenes.clone());
                            self.studio.performance_macros=project.metadata.macros.clone();
                            self.set_project_midi(project.metadata.midi.clone());
                            self.restore_crush();
                            self.studio.sent = self.studio.settings.clone();
                            self.studio.names = project.metadata.names.clone();
                            self.studio.ir_name = project.metadata.ir_name.clone();
                            self.studio.ir = Some(project.ir.clone());
                            self.studio.waves = project.waves.clone();
                            self.settings.sidechain = project.metadata.sidechain.clone();
                            self.settings.closed_hat_level = project.metadata.closed_hat;
                            self.studio.content = true;
                            self.studio.ready = true;
                            self.sampler_history_reset();
                            self.studio_command(Command::Studio(runtime));
                            self.studio_mirror();
                            self.doc.modified = false;
                        }
                    }
                }
                Ok(Completed::Save(path, song, revision, sidechain, closed_hat)) => {
                    let unchanged = self.studio.revision == revision
                        && self.settings.sidechain == sidechain
                        && self.settings.closed_hat_level == closed_hat
                        && self.song_bytes().ok().as_ref() == Some(&song);
                    self.doc.path = Some(path.clone());
                    if unchanged {
                        self.doc.modified = false;
                    }
                    self.status = Some(format!("Saved Studio project {}", path.display()));
                    if unchanged && let Some(then) = self.after_save.take() {
                        self.proceed(then);
                    } else {
                        self.after_save = None;
                    }
                }
            }
        }
    }

    fn studio_finish(&mut self, ctx: &Context) {
        let mix = (
            self.settings.sidechain.clone(),
            self.settings.closed_hat_level,
        );
        if self.studio.content && self.studio.mix.as_ref().is_some_and(|was| was != &mix) {
            self.studio.changed();
            self.doc.modified = true;
        }
        self.studio.mix = Some(mix);
        if self.studio.worker.is_none() && !self.studio.ready && self.studio.modern {
            self.studio.work(ctx, || {
                let ir = Arc::new(Wave {
                    frames: convolution::synthetic(1, 1.8),
                });
                let studio = Box::new(Studio::new(Box::new(Convolver::new(&ir.frames)?)));
                Ok(Completed::Init(studio, ir))
            });
        }
        if self.flush_studio_settings() {
            self.studio_mirror();
        } else if !self.studio.midi_mirror_state.as_ref().is_some_and(|(revision, duck)| {
            *revision == self.studio.revision && duck == &self.settings.sidechain
        }) {
            self.studio_mirror();
        }
        if self.studio.worker.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(40));
        }
        self.sampler_history_poll(ctx);
    }

    fn flush_studio_settings(&mut self) -> bool {
        if !self.studio.ready || self.studio.settings == self.studio.sent {
            return false;
        }
        let sounds: [Option<orb_engine::studio::AcidSound>; 2] = std::array::from_fn(|i| {
            let slot = &mut self.studio.settings.synth_slots[i];
            let sent = &mut self.studio.sent.synth_slots[i];
            if slot.patch == sent.patch && slot.gater == sent.gater
                && slot.macros == sent.macros && slot.preset == sent.preset {
                return None;
            }
            let sound = orb_engine::studio::AcidSound::prepare(slot);
            sound.apply(sent);
            Some(sound)
        });
        // After advancing the sound controls, any remaining difference requires a
        // complete update (including simultaneous phrase, routing or sampler edits).
        if self.studio.settings != self.studio.sent {
            self.studio.settings.sanitize();
            self.studio.sent = self.studio.settings.clone();
            self.studio_command(Command::StudioSettings(Box::new(self.studio.sent.clone())));
        } else {
            for (slot, sound) in sounds.into_iter().enumerate() {
                if let Some(sound) = sound {
                    self.studio_command(Command::AcidSound { slot, sound: Box::new(sound) });
                }
            }
        }
        true
    }

    pub(crate) fn studio_open(&mut self, path: &Path, ctx: &Context) {
        if self.studio.worker.is_some() {
            self.fail("Studio is busy; wait for the current operation.");
            return;
        }
        let path = path.to_path_buf();
        self.studio.opening = true;
        self.studio.work(ctx, move || {
            if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > 256 * 1024 * 1024 {
                return Err("Studio project exceeds 256 MiB".into());
            }
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            let project = Box::new(Project::decode(&bytes)?);
            let runtime = project.prepare()?;
            Ok(Completed::Open(path, project, runtime))
        });
    }

    pub(crate) fn studio_save(&mut self, path: &Path, ctx: &Context) {
        if self.studio.worker.is_some() {
            self.after_save = None;
            self.fail("Studio is busy; wait before saving.");
            return;
        }
        let song = match self.song_bytes() {
            Ok(song) => song,
            Err(e) => {
                self.after_save = None;
                self.fail(e);
                return;
            }
        };
        let Some(mut project) = self.studio.project(
            song.clone(),
            self.settings.sidechain.clone(),
            self.settings.closed_hat_level,
        ) else {
            self.after_save = None;
            self.fail("Studio is still preparing; try again.");
            return;
        };
        project.metadata.scenes = self.scenes.bank.clone();
        project.metadata.preserve_comp_bypass =
            self.panel.comp_id == 0 || !self.panel.toggle_on("comp.on");
        project.metadata.midi = self.project_midi();
        let path = project::save_path(path);
        let revision = self.studio.revision;
        let sidechain = project.metadata.sidechain.clone();
        let closed_hat = project.metadata.closed_hat;
        self.studio.work(ctx, move || {
            let bytes = project.encode()?;
            if path.exists() {
                use std::io::Read;
                let mut header=[0u8;8];
                let mut existing=std::fs::File::open(&path).map_err(|e|e.to_string())?;
                if existing.read_exact(&mut header).is_ok() && header.starts_with(b"ORB338S") && header[7]<bytes[7] {
                    return Err("This upgrade needs a newer project format. Use Save As with a new filename to keep the original playable.".into());
                }
            }
            crate::session::write_file(&path, &bytes)?;
            Ok(Completed::Save(path, song, revision, sidechain, closed_hat))
        });
    }

    fn studio_load_wave(&mut self, ctx: &Context, lane: usize) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Audio", &["wav", "aif", "aiff", "mp3"])
            .pick_file()
        else {
            return;
        };
        let existing: usize = self
            .studio
            .waves
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != lane)
            .filter_map(|(_, w)| w.as_ref())
            .map(|w| w.frames.len() * 8)
            .sum();
        self.studio.work(ctx, move || {
            let wave = load_wave(&path)?;
            if existing + wave.frames.len() * 8 > MAX_AUDIO_BYTES {
                return Err(
                    "Sampler bank exceeds 240 MiB; shorten or remove another sample".into(),
                );
            }
            let runtime = Box::new(wave.clone());
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            Ok(Completed::Wave(lane, name, Arc::new(wave), runtime))
        });
    }

    fn studio_build_ir(&mut self, ctx: &Context, imported: bool) {
        let path = if imported {
            rfd::FileDialog::new()
                .add_filter("Impulse response", &["wav", "aif", "aiff"])
                .pick_file()
        } else {
            None
        };
        if imported && path.is_none() {
            return;
        }
        let preset = self.studio.preset;
        let decay = self.studio.decay;
        self.studio.work(ctx, move || {
            let (name, mut wave) = match path {
                Some(path) => {
                    let wave = load_wave(&path)?;
                    if wave.frames.len() > 6 * 44100 {
                        return Err("IR must be at most 6 seconds".into());
                    }
                    (
                        path.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                        wave,
                    )
                }
                None => (
                    format!("{} / {decay:.1} s", IR_NAMES[preset]),
                    Wave {
                        frames: convolution::synthetic(preset, decay),
                    },
                ),
            };
            // Energy normalization prevents arbitrary file gain from overloading the return.
            let energy = wave
                .frames
                .iter()
                .flatten()
                .map(|&x| f64::from(x).powi(2))
                .sum::<f64>()
                * 0.5;
            let gain = (1.0 / energy.sqrt().max(1.0)) as f32;
            for x in wave.frames.iter_mut().flatten() {
                *x *= gain;
            }
            let processor = Box::new(Convolver::new(&wave.frames)?);
            Ok(Completed::Reverb(name, Arc::new(wave), processor))
        });
    }
}

fn load_wave(path: &Path) -> Result<Wave, String> {
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > MAX_FILE_BYTES as u64 {
        return Err("Audio file exceeds 256 MiB".into());
    }
    Wave::decode(&std::fs::read(path).map_err(|e| e.to_string())?)
}

const IR_NAMES: [&str; 4] = [
    "Tight room",
    "Concrete chamber",
    "Warehouse",
    "Diffuse plate",
];

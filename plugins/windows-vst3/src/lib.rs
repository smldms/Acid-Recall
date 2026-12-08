// Upstream vst3_com's vtable macro emits this compatibility warning on Rust 1.99.
#![allow(semicolon_in_expressions_from_non_local_macros)]

mod drag_data;
mod editor;
mod midi_drag;
mod midi_files;
mod midi_generator;
#[cfg(test)]
mod no_alloc;
mod params;
mod preview;
mod runtime;

use nih_plug::prelude::*;
use params::Parameters;
use runtime::Runtime;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

pub struct AcidRecall {
    params: Arc<Parameters>,
    runtime: Option<Runtime>,
    sample_rate: f32,
    playing: bool,
    expected_sample: Option<i64>,
    last_sync: bool,
    step: Arc<AtomicU32>,
    panic: Arc<AtomicBool>,
    preview: Arc<preview::Shared>,
    preview_player: preview::Player,
}

impl Default for AcidRecall {
    fn default() -> Self {
        Self {
            params: Arc::new(Parameters::default()),
            runtime: None,
            sample_rate: 44100.0,
            playing: false,
            expected_sample: None,
            last_sync: true,
            step: Arc::new(AtomicU32::new(0)),
            panic: Arc::new(AtomicBool::new(false)),
            preview: Arc::new(preview::Shared::default()),
            preview_player: preview::Player::default(),
        }
    }
}

impl Plugin for AcidRecall {
    const NAME: &'static str = "ACID RECALL";
    const VENDOR: &'static str = "smldms";
    const URL: &'static str = "https://acidrecall.com";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(
            self.params.clone(),
            self.step.clone(),
            self.panic.clone(),
            self.preview.clone(),
        )
    }

    fn initialize(
        &mut self,
        _: &AudioIOLayout,
        config: &BufferConfig,
        context: &mut impl InitContext<Self>,
    ) -> bool {
        // The engine is fixed at 44.1 kHz. Higher DAW rates use the prepared sinc converter.
        if !config.sample_rate.is_finite() || !(44100.0..=384000.0).contains(&config.sample_rate) {
            return false;
        }
        self.sample_rate = config.sample_rate;
        self.runtime = Some(Runtime::new(self.sample_rate));
        context.set_latency_samples(Runtime::latency(self.sample_rate));
        true
    }

    fn reset(&mut self) {
        self.preview.stop();
        self.preview_player = preview::Player::default();
        if let Some(runtime) = self.runtime.as_mut() {
            runtime.seek(0.0);
        }
        self.playing = false;
        self.expected_sample = None;
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(runtime) = self.runtime.as_mut() else {
            for samples in buffer.iter_samples() {
                for sample in samples {
                    *sample = 0.0;
                }
            }
            return ProcessStatus::Normal;
        };
        let midi = self.params.midi_mode.value();
        let sync = self.params.sync.value() || midi;
        let host = context.transport();
        let tempo = if sync {
            host.tempo.unwrap_or(self.params.tempo.value() as f64)
        } else {
            self.params.tempo.value() as f64
        };
        let tempo = if tempo.is_finite() {
            tempo.clamp(1.0, 999.0)
        } else {
            130.0
        };
        let beat = host.pos_beats().filter(|b| b.is_finite()).unwrap_or(0.0);
        let sample_pos = host.pos_samples();
        let playing = if sync {
            host.playing
        } else {
            self.params.play.value()
        };
        let jumped = sync
            && match (sample_pos, self.expected_sample) {
                (Some(now), Some(expected)) => now.abs_diff(expected) > 1,
                _ => false,
            };
        runtime.engine.set_tempo((tempo * 1000.0).round() as u32);
        runtime.apply(&self.params, &[None; 4]);
        let input_changed =
            runtime.configure_input(midi, self.params.midi_target.value() as usize, &self.params);
        if self.panic.swap(false, Ordering::Relaxed) {
            self.preview.stop();
            runtime.panic();
        }
        if jumped || input_changed || (playing && !self.playing) || sync != self.last_sync {
            runtime.seek(if sync { beat } else { 0.0 });
        }
        if playing && !midi && !runtime.engine.playing() {
            runtime.engine.play();
        }
        if !playing && self.playing {
            runtime.engine.stop();
            runtime.panic();
        }
        if input_changed || jumped || (playing != self.playing) {
            self.preview.stop();
        }
        self.playing = playing;
        self.last_sync = sync;
        if self.preview_player.update(
            &self.preview,
            self.params.midi_target.value() as usize,
            midi && self.params.editor.is_open(),
        ) {
            runtime.panic();
        }
        runtime.host_clock(
            if self.preview_player.active {
                self.preview_player.beat()
            } else {
                beat
            },
            host.playing || self.preview_player.active,
        );
        self.expected_sample = if playing {
            sample_pos.map(|p| p.saturating_add(buffer.samples() as i64))
        } else {
            sample_pos
        };
        let preroll = if sync && beat < 0.0 {
            (-beat * 60.0 / tempo * self.sample_rate as f64).ceil() as usize
        } else {
            0
        };
        let mut event = context.next_event();
        for (frame, samples) in buffer.iter_samples().enumerate() {
            while event
                .as_ref()
                .is_some_and(|event| event.timing() <= frame as u32)
            {
                match event {
                    Some(NoteEvent::NoteOn { note, velocity, .. }) => {
                        if self.preview_player.active {
                            self.preview.stop();
                            self.preview_player.active = false;
                            runtime.panic();
                        }
                        runtime.note_on(note, velocity);
                    }
                    Some(NoteEvent::NoteOff { note, .. }) if !self.preview_player.active => {
                        runtime.note_off(note)
                    }
                    Some(NoteEvent::Choke { .. } | NoteEvent::MidiCC { cc: 120 | 123, .. }) => {
                        self.preview.stop();
                        self.preview_player.active = false;
                        runtime.panic();
                    }
                    _ => {}
                }
                event = context.next_event();
            }
            self.preview_player
                .sample(&self.preview, tempo, self.sample_rate, |e| {
                    if e.velocity == 0 {
                        runtime.note_off(e.pitch);
                    } else {
                        runtime.note_on(e.pitch, f32::from(e.velocity) / 127.0);
                    }
                });
            let audio = if frame < preroll && !self.preview_player.active {
                [0.0; 2]
            } else {
                runtime.next()
            };
            let gain = self.params.gain.smoothed.next();
            for (channel, sample) in samples.into_iter().enumerate() {
                *sample = audio[channel] * gain;
            }
        }
        self.step.store(
            ((runtime.engine.frame.seq.tick_pos().max(0) as u32) / 48) % 16,
            Ordering::Relaxed,
        );
        ProcessStatus::KeepAlive
    }
}

impl Vst3Plugin for AcidRecall {
    const VST3_CLASS_ID: [u8; 16] = *b"AcidRecallV10W64";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[
        Vst3SubCategory::Instrument,
        Vst3SubCategory::Synth,
        Vst3SubCategory::Drum,
    ];
}

nih_export_vst3!(AcidRecall);

#[cfg(test)]
mod tests {
    use super::*;
    use orb_engine::song::Device;

    fn sounding(rate: f32) -> Runtime {
        let mut runtime = Runtime::new(rate);
        runtime.apply(&Parameters::default(), &[None; 4]);
        for step in 0..16 {
            runtime
                .engine
                .step(Device::Tb303_1, 0, step, &[0, 0, 1, 0, 0, 0]);
            runtime
                .engine
                .step_field(Device::Tr808, 0, step, 1, (step % 4 == 0) as u8);
        }
        runtime.engine.play();
        runtime
    }

    #[test]
    fn parameter_ids_are_unique_and_all_patterns_are_saved() {
        let params = Parameters::default();
        let map = params.param_map();
        let ids: std::collections::HashSet<_> = map.iter().map(|(id, _, _)| id).collect();
        assert_eq!(map.len(), ids.len());
        for machine in params.machines() {
            assert_eq!(machine.steps.len(), 32 * 16);
            assert_eq!(machine.lengths.len(), 32);
        }
    }

    #[test]
    fn audio_is_finite_audible_at_supported_rates() {
        for rate in [44100.0, 48000.0, 88200.0, 96000.0, 192000.0] {
            let mut runtime = sounding(rate);
            let mut energy = 0.0;
            for _ in 0..rate as usize {
                for value in runtime.next() {
                    assert!(value.is_finite());
                    assert!(value.abs() < 2.0);
                    energy += value * value;
                }
            }
            assert!(energy > 1.0, "no audio at {rate}");
        }
    }

    #[test]
    fn instances_are_independent_and_host_block_sizes_do_not_change_audio() {
        let mut a = sounding(48000.0);
        let mut b = sounding(48000.0);
        let expected: Vec<_> = (0..8192).map(|_| a.next()).collect();
        let mut actual = Vec::new();
        for count in [1, 7, 32, 127, 256, 1024, 2048, 4697] {
            actual.extend((0..count).map(|_| b.next()));
        }
        assert_eq!(actual, expected);
        a.engine.stop();
        assert!(b.engine.playing());
    }

    #[test]
    fn seek_clears_cached_audio_and_resampler_history() {
        let mut runtime = sounding(96000.0);
        for _ in 0..10000 {
            runtime.next();
        }
        runtime.seek(8.0);
        assert!(!runtime.engine.playing());
        assert!(runtime.next().iter().all(|x| x.abs() < 0.001));
    }

    #[test]
    fn processing_parameter_updates_and_seeks_do_not_allocate() {
        let params = Parameters::default();
        let mut runtime = sounding(48000.0);
        let allocations = crate::no_alloc::count(|| {
            for block in 0..128 {
                runtime.apply(&params, &[Some((block % 32) as u8); 4]);
                if block % 32 == 0 {
                    runtime.seek(block as f64);
                    runtime.engine.play();
                }
                for _ in 0..257 {
                    std::hint::black_box(runtime.next());
                }
            }
        });
        assert_eq!(allocations, 0);
    }

    #[test]
    fn native_rate_matches_the_original_engine_sample_for_sample() {
        let mut plugin = sounding(44100.0);
        let mut reference = sounding(44100.0);
        let mut block = [0i16; 128];
        for _ in 0..128 {
            reference.engine.render(&mut block, 64);
            for pair in block.as_chunks::<2>().0 {
                assert_eq!(
                    plugin.next(),
                    [pair[0] as f32 / 32768.0, pair[1] as f32 / 32768.0]
                );
            }
        }
    }
}

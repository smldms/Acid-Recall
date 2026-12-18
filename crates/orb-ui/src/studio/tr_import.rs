//! Native drag and drop + picker. File I/O, decoding and conversion stay on the worker.
use super::{App, Completed, MAX_AUDIO_BYTES, PathBuf, load_wave};
use eframe::egui::{self, Pos2, Rect, Ui};
use orb_engine::{samples::Sample, studio::kit::Lane};
use std::sync::Arc;

// On Windows the OLE drop target reports filenames but consumes the cursor
// events during a drag. Convert the desktop position into egui client points.
#[cfg(windows)]
fn native_cursor(ui: &Ui) -> Option<Pos2> {
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetCursorPos(point: *mut Point) -> i32;
    }
    let inner = ui.input(|i| i.viewport().inner_rect)?;
    let mut p = Point { x: 0, y: 0 };
    // SAFETY: p has the Win32 POINT layout and lives through this synchronous call.
    if unsafe { GetCursorPos(&mut p) } == 0 {
        return None;
    }
    let scale = ui.ctx().pixels_per_point();
    Some(egui::pos2(p.x as f32 / scale, p.y as f32 / scale) - inner.min.to_vec2())
}

fn position(ui: &Ui) -> Option<Pos2> {
    #[cfg(windows)]
    if let Some(p) = native_cursor(ui) {
        return Some(p);
    }
    ui.input(|i| i.pointer.latest_pos())
}

fn decode(path: PathBuf) -> Result<Lane, String> {
    let name = path
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or("Sample")
        .to_owned();
    let wave = load_wave(&path)?;
    // The TR bus is mono. For phase-inverted stereo content prefer the loudest
    // input channel to a nearly silent L+R sum. Keep ordinary file levels intact.
    let mut peak = [0.0f32; 3];
    for &[l, r] in &wave.frames {
        for (x, y) in peak.iter_mut().zip([l, r, (l + r) * 0.5]) {
            *x = x.max(y.abs());
        }
    }
    let channel = usize::from(peak[1] > peak[0]);
    let mono = if peak[2] < 0.1 * peak[channel] {
        channel
    } else {
        2
    };
    if peak[mono] < 1. / 32767. {
        return Err("The drum sample is silent".into());
    }
    let gain = 32767. / peak[mono].max(1.);
    let pcm: Vec<_> = wave
        .frames
        .iter()
        .map(|&[l, r]| ([l, r, (l + r) * 0.5][mono] * gain).round() as i16)
        .collect();
    let mut voice = Lane::default();
    voice.import(name, Arc::new(Sample::from_audio(&pcm)));
    Ok(voice)
}

impl App {
    pub(crate) fn tr_pick_file(&mut self, row: usize, column: usize) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Drum sound", &["wav", "mp3", "aif", "aiff"])
            .pick_file()
        {
            self.tr_import(row, column, path);
        }
    }

    pub(crate) fn tr_drop_target(&mut self, ui: &mut Ui, row: usize, column: usize, rect: Rect) {
        if !(1..12).contains(&column)
            || !ui.input(|i| !i.raw.hovered_files.is_empty() || !i.raw.dropped_files.is_empty())
        {
            return;
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(16));
        let Some(pos) = position(ui) else {
            return;
        };
        let visible = rect.intersect(ui.clip_rect());
        if !visible.contains(pos)
            || ui
                .ctx()
                .layer_id_at(pos)
                .is_some_and(|id| id != ui.layer_id())
        {
            return;
        }
        ui.painter().rect_stroke(
            visible,
            2.,
            egui::Stroke::new(2., egui::Color32::LIGHT_GREEN),
            egui::StrokeKind::Inside,
        );
        let files = ui.input_mut(|i| std::mem::take(&mut i.raw.dropped_files));
        match files.as_slice() {
            [file] => self.tr_import(row, column, file.path().to_path_buf()),
            [] => {}
            _ => self.studio.notice = Some("Drop one file per TR instrument.".into()),
        }
    }

    fn tr_import(&mut self, row: usize, column: usize, path: PathBuf) {
        if !(2..=3).contains(&row) || !(1..12).contains(&column) {
            return;
        }
        if self.panel.vintage {
            self.studio.notice =
                Some("Leave Vintage sound mode before loading a TR sample.".into());
            return;
        }
        if self.studio.busy() {
            self.studio.notice =
                Some("Studio is busy. Drop the sound again when loading finishes.".into());
            return;
        }
        if !matches!(
            path.extension()
                .and_then(|v| v.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("wav" | "mp3" | "aif" | "aiff")
        ) {
            self.studio.notice = Some("Drop a WAV, MP3 or AIFF file on a TR instrument.".into());
            return;
        }
        let ctx = self.studio.context.clone();
        let prior = self.studio.settings.kits[row - 2].lanes[column].clone();
        self.studio.work(&ctx, move || {
            Ok(Completed::Drum(row, column, prior, decode(path)?))
        });
    }

    pub(super) fn tr_complete(&mut self, row: usize, column: usize, prior: Lane, mut voice: Lane) {
        let current = &self.studio.settings.kits[row - 2].lanes[column];
        if current.asset != prior.asset || current.source != prior.source || self.panel.vintage {
            self.studio.notice =
                Some("TR sound changed during import. Drop the file again to replace it.".into());
            return;
        }
        // Account for dormant samples too. Recall can still use them later.
        let mut pool = std::collections::BTreeMap::new();
        let mut used: usize = self
            .studio
            .waves
            .iter()
            .flatten()
            .map(|w| w.frames.len() * 8)
            .sum();
        for s in std::iter::once(&self.studio.settings)
            .chain(self.scenes.bank.snapshots().map(|s| &s.settings))
        {
            for (machine, kit) in s.kits.iter().enumerate() {
                for (i, lane) in kit.lanes.iter().enumerate() {
                    if std::ptr::eq(s, &self.studio.settings) && machine == row - 2 && i == column {
                        continue;
                    }
                    if let (Some(key), Some(pcm)) = (lane.asset, &lane.sample) {
                        pool.insert(key, pcm.frames() * 2);
                    }
                }
            }
        }
        if let (Some(key), Some(pcm)) = (voice.asset, &voice.sample) {
            pool.insert(key, pcm.frames() * 2);
        }
        used += pool.values().sum::<usize>();
        if used > MAX_AUDIO_BYTES {
            self.studio.notice =
                Some("Sampler and TR kits exceed 240 MiB. Choose a shorter sound.".into());
            return;
        }
        // Preserve the artist's performance trims, even if changed during load.
        voice.tune = current.tune;
        voice.decay = current.decay;
        voice.delay_ms = current.delay_ms;
        voice.delay_send = current.delay_send;
        Arc::make_mut(&mut self.studio.settings.kits[row - 2]).lanes[column] = voice;
        if row == 2 {
            self.panel.inst808 = column;
        } else {
            self.panel.inst909 = column;
        }
        self.studio.changed();
        self.doc.modified = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Panel;

    #[test]
    fn import_keeps_echo_edits_made_while_decoding() {
        let mut app = App::new(Panel::new(), None);
        let prior = app.studio.settings.kits[0].lanes[11].clone();
        let lane = &mut Arc::make_mut(&mut app.studio.settings.kits[0]).lanes[11];
        lane.delay_send = 105;
        lane.delay_ms = 9;
        let mut voice = Lane::default();
        voice.import(
            "New hat".into(),
            Arc::new(Sample::from_audio(&[0, 60, -100, 0])),
        );
        app.tr_complete(2, 11, prior, voice);
        let lane = &app.studio.settings.kits[0].lanes[11];
        assert_eq!(lane.name, "New hat");
        assert_eq!((lane.delay_send, lane.delay_ms), (105, 9));
        assert_eq!(app.studio.settings.kits[0].lanes[1].delay_send, 0);
    }
}

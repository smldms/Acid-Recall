//! Studio's default layout. Keep the sampler and its step keys above the bottom edge,
//! even when one of the instruments is unfolded. The scrolling rack is still available.
use super::*;

const RAIL: f32 = 34.0;
const FULL_WIDTH: f32 = 1010.0;

fn rows(area: Rect, focus: Option<usize>) -> [Rect; 5] {
    let gap = (area.height() / 120.0).clamp(3.0, 8.0);
    let usable = (area.height() - 4.0 * gap).max(0.0);
    let mut heights = [usable / 5.0; 5];
    if let Some(i) = focus {
        let wanted = if i == 4 {
            usable * 0.53
        } else if area.width() < FULL_WIDTH {
            // At high DPI use quick controls plus EDIT instead of illegible full-size cards.
            usable * 0.33
        } else {
            ROWS[i].1 * (area.width() - RAIL) / (1030.0 * WIDTH / 1280.0)
        };
        let h = wanted.clamp(usable * 0.2, usable * 0.53);
        heights = [(usable - h) / 4.0; 5];
        heights[i] = h;
        if i != 4 && heights[4] < 64.0 {
            // Even at 150% display scaling the sampler retains a full row of step keys.
            let pinned = 64.0_f32.min(usable * 0.2);
            heights[4] = pinned;
            for (row, height) in heights[..4].iter_mut().enumerate() {
                if row != i {
                    *height = (usable - h - pinned) / 3.0;
                }
            }
        }
    }
    let mut top = area.top();
    std::array::from_fn(|i| {
        let bottom = if i == 4 {
            area.bottom()
        } else {
            top + heights[i]
        };
        let rect = Rect::from_min_max(pos2(area.left(), top), pos2(area.right(), bottom));
        top = bottom + gap;
        rect
    })
}

fn cell(rect: Rect, i: usize, n: usize) -> Rect {
    let w = rect.width() / n as f32;
    Rect::from_min_size(rect.min + vec2(i as f32 * w, 0.0), vec2(w, rect.height()))
        .shrink2(vec2((w * 0.05).clamp(1.0, 2.0), 0.0))
}

impl App {
    pub(super) fn fitted_machines(&mut self, ui: &mut Ui, area: Rect) {
        // Snapshot focus before drawing. One click must never resize a later row mid-frame.
        let focus = self.stage.focus;
        for (row, rect) in rows(area, focus).into_iter().enumerate() {
            let mut child =
                ui.new_child(egui::UiBuilder::new().id_salt(("fit", row)).max_rect(rect));
            child.set_clip_rect(rect.intersect(ui.clip_rect()));
            let ui = &mut child;
            // As in the full editor, a pending sampler undo replaces all lanes. Background
            // sample decoding or impulse-response preparation leaves step edits intact.
            if row == 4 && self.studio.history_restoring {
                ui.disable();
            }
            if focus == Some(row) && (row == 4 || rect.width() >= FULL_WIDTH) {
                if row == 4 {
                    let mut card = rect;
                    card.max.y -= 39.0;
                    self.full_card(ui, row, card, RAIL);
                    let keys = Rect::from_min_max(pos2(rect.left(), card.bottom() + 5.0), rect.max);
                    self.fit_keys(ui, row, keys);
                } else {
                    self.full_card(ui, row, rect, RAIL);
                }
                continue;
            }
            frame(ui, rect);
            if focus == Some(row) {
                ui.painter().rect_stroke(
                    rect,
                    5.0,
                    Stroke::new(1.0, self.machine_colors(row).0),
                    egui::StrokeKind::Inside,
                );
            }
            let inner = rect.shrink2(vec2(4.0, 3.0));
            let quick = inner.height() >= 95.0;
            let keys = focus.is_none() || inner.height() >= 55.0 || row == 4;
            let mut head = inner;
            if keys {
                head.set_height((inner.height() * if quick { 0.33 } else { 0.49 }).floor());
            }
            let rack = self.band_header(ui, row, head, false);
            if !keys {
                continue;
            }
            let mut steps = Rect::from_min_max(pos2(inner.left(), head.bottom() + 5.0), inner.max);
            if quick {
                let mut knobs = steps;
                knobs.set_height((steps.height() * 0.49).floor());
                self.quick_controls(ui, rack, row, knobs);
                steps.min.y = knobs.bottom() + 5.0;
            }
            self.fit_keys(ui, row, steps);
        }
    }

    fn fit_keys(&mut self, ui: &mut Ui, row: usize, rect: Rect) {
        let rack = Rack {
            origin: rect.min,
            scale: (rect.width() / 1020.0).clamp(0.85, 1.25),
        };
        let split = rect.left() + rect.width() * if rect.width() < 900.0 { 0.36 } else { 0.31 };
        let start = split + rect.width() * 0.08;
        let voices = Rect::from_min_max(rect.min, pos2(split - 4.0, rect.bottom()));
        let page_rect =
            Rect::from_min_max(pos2(split, rect.top()), pos2(start - 5.0, rect.bottom()));
        let grid = Rect::from_min_max(pos2(start, rect.top()), rect.max);
        let key = |i| cell(grid, i, 16);
        let accent = if row < 2 {
            if self.studio.settings.synth_slots[row].editing_synth() {
                SYN[row]
            } else {
                TB[row]
            }
        } else {
            self.machine_colors(row).0
        };
        for group in 0..4 {
            let beat = cell(grid, group, 4);
            ui.painter().hline(
                beat.x_range(),
                beat.top() - 2.0,
                Stroke::new(1.0, if group == 0 { accent } else { DIM }),
            );
        }
        self.fit_voice(ui, row, rack, voices);
        let page = self.fit_page(ui, rack, row, page_rect);
        if row < 2 && !self.studio.settings.synth_slots[row].editing_synth() {
            self.tb_steps(ui, rack, row, true, key);
        } else if row < 2 {
            self.fit_synth_steps(ui, rack, row, page, key);
        } else if row < 4 {
            self.drum_steps(ui, rack, row, page, key);
        } else {
            self.fit_sample_steps(ui, rack, page, key);
        }
    }

    fn fit_voice(&mut self, ui: &mut Ui, row: usize, rack: Rack, voices: Rect) {
        if row < 2 {
            let slot = &self.studio.settings.synth_slots[row];
            let synth = slot.editing_synth();
            if button(
                ui,
                rack,
                cell(voices, 0, 3),
                ("fit-layer", row),
                if synth { "VIEW SYN" } else { "VIEW TB" },
                false,
            )
            .on_hover_text("Switch which layer the keys edit. Both layers keep playing.")
            .clicked()
            {
                self.studio.settings.synth_slots[row].edit_synth = Some(!synth);
                self.panel.focus = row;
                self.studio.changed();
                self.doc.modified = true;
            }
            let linked = self.generator.options.link_tb;
            if button(
                ui,
                rack,
                cell(voices, 1, 3),
                ("fit-link", row),
                "LINK A/B",
                linked,
            )
            .on_hover_text("Generate related patterns for both acid lines.")
            .clicked()
            {
                self.generator.options.link_tb = !linked;
            }
            self.rack_random_button(ui, rack, row, cell(voices, 2, 3));
        } else if row < 4 {
            let inst = if row == 2 {
                self.panel.inst808
            } else {
                self.panel.inst909
            };
            let rack = Rack {
                scale: rack.scale.min(voices.width() / 360.0),
                ..rack
            };
            for i in 0..12 {
                let (label, native) = self.drum_labels(row, i);
                if accent_button(
                    ui,
                    rack,
                    cell(voices, i, 12),
                    (row, "instrument", i),
                    native,
                    inst == i,
                    self.machine_colors(row).0,
                )
                .on_hover_text(if label == native { label.into() } else { format!("{native} / {label}") })
                .clicked()
                {
                    self.panel.select_instrument(row == 2, i);
                    self.panel.focus = row;
                }
            }
        } else {
            for i in 0..8 {
                let lane = &self.studio.settings.lanes[i];
                let suffix = if lane.muted {
                    "M"
                } else if lane.solo {
                    "S"
                } else {
                    ""
                };
                let label = format!("{}{suffix}", i + 1);
                if accent_button(
                    ui,
                    rack,
                    cell(voices, i, 8),
                    ("fit-lane", i),
                    &label,
                    self.studio.selected == i,
                    SAMPLER,
                )
                .on_hover_text(format!("Lane {} · {}", i + 1, self.studio.names[i]))
                .clicked()
                {
                    self.studio.selected = i;
                }
            }
        }
    }

    fn fit_synth_steps(
        &mut self,
        ui: &mut Ui,
        rack: Rack,
        row: usize,
        page: usize,
        key: impl Fn(usize) -> Rect,
    ) {
        let slot = &self.studio.settings.synth_slots[row];
        let playing = self.panel.transport.playing && slot.sequence_enabled;
        let cursor = self.panel.transport.position.max(0) as usize
            / usize::from(slot.ticks_per_step())
            % slot.step_count();
        for i in 0..16 {
            let index = page * 16 + i;
            if index >= slot.step_count() {
                ui.painter()
                    .rect_filled(key(i), 3.0, Color32::from_black_alpha(85));
                continue;
            }
            let root = slot
                .step(index)
                .notes
                .iter()
                .copied()
                .find(|&note| note != 0);
            let label = root
                .map(acid_synth::pitch_name)
                .unwrap_or_else(|| "–".into());
            if button(
                ui,
                rack,
                key(i),
                (row, "acid-step", index),
                &label,
                root.is_some(),
            )
            .on_hover_text("Edit notes and duration in Chord Lab")
            .clicked()
            {
                self.panel.focus = row;
                ui.data_mut(|d| {
                    d.insert_temp(egui::Id::unique(("acid-selected-step", row)), index);
                    d.insert_temp(egui::Id::unique("acid-chord-editor"), Some(row));
                });
            }
            if playing && cursor == index {
                ui.painter().rect_stroke(
                    key(i),
                    3.0,
                    Stroke::new(2.0, INK),
                    egui::StrokeKind::Inside,
                );
            }
        }
    }

    fn fit_sample_steps(
        &mut self,
        ui: &mut Ui,
        rack: Rack,
        page: usize,
        key: impl Fn(usize) -> Rect,
    ) {
        let lane = &mut self.studio.settings.lanes[self.studio.selected.min(7)];
        let cursor = self.panel.transport.position.max(0) as usize / 48
            % (usize::from(lane.bars.max(1)) * 16);
        let mut changed = false;
        for i in 0..16 {
            let index = page * 16 + i;
            let value = &mut lane.steps[index];
            let response = button(
                ui,
                rack,
                key(i),
                ("fit-sample-step", index),
                &(i + 1).to_string(),
                *value != 0,
            );
            if response.clicked() {
                *value = if *value == 0 { 100 } else { 0 };
                changed = true;
            }
            response.context_menu(|ui| {
                changed |= ui
                    .add(crate::midi::slider(ui, value, 0..=127).text("Velocity"))
                    .changed();
            });
            if self.panel.transport.playing && cursor == index {
                ui.painter().rect_stroke(
                    key(i),
                    3.0,
                    Stroke::new(2.0, INK),
                    egui::StrokeKind::Inside,
                );
            }
        }
        if changed {
            self.studio.changed();
            self.doc.modified = true;
        }
    }

    /// Share the page cursor with the full editors. Choosing a page stops auto-follow.
    fn fit_page(&mut self, ui: &mut Ui, rack: Rack, row: usize, rect: Rect) -> usize {
        let pattern = self.panel.rows[row.min(3)].pattern;
        let synth = row < 2 && self.studio.settings.synth_slots[row].editing_synth();
        let sampler = self.studio.selected.min(7);
        let (count, id) = if row == 4 {
            let bars = usize::from(self.studio.settings.lanes[sampler].bars.clamp(1, 64));
            (bars * 16, egui::Id::NULL)
        } else if row >= 2 {
            (
                self.drum_length(row),
                egui::Id::unique(("drum-page", row, pattern)),
            )
        } else if synth {
            (
                self.studio.settings.synth_slots[row].step_count(),
                egui::Id::unique(("acid-page", row)),
            )
        } else {
            (
                usize::from(self.panel.rows[row].len[pattern as usize]),
                egui::Id::NULL,
            )
        };
        let pages = count.max(1).div_ceil(16);
        let follow = egui::Id::unique(("drum-follow", row));
        let mut page = if row == 4 {
            if self.studio.follow && self.panel.transport.playing {
                self.panel.transport.position.max(0) as usize / 768 % pages
            } else {
                self.studio.bar
            }
        } else if row >= 2 && ui.data(|d| d.get_temp::<bool>(follow)).unwrap_or(false) {
            let head = if row == 2 {
                self.panel.playing_step808
            } else {
                self.panel.playing_step909
            };
            head.map_or(0, |step| step / 16)
        } else {
            ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0)
        }
        .min(pages - 1);
        let label = if pages == 1 {
            format!("LEN {count}")
        } else {
            format!("{}/{pages}", page + 1)
        };
        let response = button(ui, rack, rect, ("fit-page", row), &label, false)
            .on_hover_text(format!("{count} steps · select page or change length"));
        egui::Popup::menu(&response).show(|ui| {
            if pages > 1 {
                ui.horizontal(|ui| {
                    ui.label("PAGE");
                    if row == 4 {
                        ui.checkbox(&mut self.studio.follow, "FOLLOW");
                    } else if row >= 2 {
                        let mut on = ui.data(|d| d.get_temp::<bool>(follow)).unwrap_or(false);
                        if ui.checkbox(&mut on, "FOLLOW").changed() {
                            ui.data_mut(|d| d.insert_temp(follow, on));
                        }
                    }
                });
                egui::ScrollArea::vertical()
                    .max_height(200.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        egui::Grid::new(("fit-pages", row))
                            .min_col_width(24.0)
                            .num_columns(8)
                            .show(ui, |ui| {
                                for i in 0..pages {
                                    if ui
                                        .selectable_label(page == i, (i + 1).to_string())
                                        .clicked()
                                    {
                                        page = i;
                                        if row == 4 {
                                            self.studio.follow = false;
                                        } else if row >= 2 {
                                            ui.data_mut(|d| d.insert_temp(follow, false));
                                        }
                                    }
                                    if i % 8 == 7 {
                                        ui.end_row();
                                    }
                                }
                            });
                    });
                ui.separator();
            }
            if row < 4 {
                ui.label("LENGTH IN STEPS");
                egui::Grid::new(("fit-lengths", row))
                    .num_columns(4)
                    .show(ui, |ui| {
                        let extra = if synth {
                            3
                        } else if row >= 2 {
                            2
                        } else {
                            0
                        };
                        for n in (1..=16).chain([32, 64, 128].into_iter().take(extra)) {
                            if ui.selectable_label(count == n, n.to_string()).clicked() {
                                if synth {
                                    use orb_engine::studio::acid_synth::PhraseLength;
                                    self.studio.settings.synth_slots[row]
                                        .set_length(PhraseLength::Steps(n as u16));
                                    self.studio.changed();
                                    self.doc.modified = true;
                                } else if row < 2 {
                                    self.panel.set_pattern_length(row, n as u8);
                                } else {
                                    self.drum_set_length(row, n);
                                }
                                page = page.min(n.div_ceil(16) - 1);
                            }
                            if n <= 16 && n % 4 == 0 {
                                ui.end_row();
                            }
                        }
                    });
            } else {
                ui.label("LENGTH IN BARS");
                ui.horizontal(|ui| {
                    for n in [1, 2, 4, 8, 16, 32, 64] {
                        if ui.selectable_label(pages == n, n.to_string()).clicked() {
                            self.studio.settings.lanes[sampler].bars = n as u8;
                            page = page.min(n - 1);
                            self.studio.changed();
                            self.doc.modified = true;
                        }
                    }
                });
            }
        });
        if row == 4 {
            self.studio.bar = page;
        } else if id != egui::Id::NULL {
            ui.data_mut(|d| d.insert_temp(id, page));
        }
        page
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{menu::MENU_H, model::Panel};
    use egui::{Context, Id};

    fn setup() -> (Context, App) {
        let ctx = Context::default();
        egui_extras::install_image_loaders(&ctx);
        let mut app = App::new(Panel::new(), None);
        app.menu = true;
        app.studio.modern = true;
        let synth = &mut app.studio.settings.synth_slots[1];
        synth.enabled = true;
        synth.edit_synth = Some(true);
        (ctx, app)
    }

    fn key(id: impl std::hash::Hash + std::fmt::Debug) -> Id {
        Id::unique(("graphite-button", id))
    }

    #[test]
    fn default_studio_keeps_all_five_sequencers_and_pinned_sampler_inside_the_window() {
        let (ctx, mut app) = setup();
        assert!(app.stage.fitted());
        for size in [
            vec2(860.0, 470.0 + MENU_H),
            vec2(1920.0, 470.0 + MENU_H),
            vec2(1366.0, 768.0) / 1.5,
            vec2(1366.0, 768.0) / 1.25,
            vec2(1366.0, 768.0),
            vec2(1920.0, 1080.0),
        ] {
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            for focus in [None, Some(0), Some(1), Some(2), Some(3), Some(4)] {
                app.stage.focus = focus;
                let raw = egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                let mut out = ctx.run_ui(raw, |ui| {
                    app.show(ui);
                    // Inspect during this pass. After end_pass, egui also keeps the previous
                    // frame's response for ids that survive resizing.
                    let visible = |id| {
                        let r = ctx.read_response(id).unwrap();
                        assert!(screen.contains_rect(r.rect) && r.rect.top() >= MENU_H);
                        assert_eq!(r.rect, r.interact_rect, "{size:?} {focus:?}: clipped key");
                        assert!(r.rect.width() > 15.0 && r.rect.height() >= 20.0);
                        r.rect
                    };
                    for step in 0..16_usize {
                        let last = visible(key(("fit-sample-step", step)));
                        if focus.is_none() {
                            let column = [
                                visible(key((0_usize, "tb-step", step))),
                                visible(key((1_usize, "acid-step", step))),
                                visible(key((2_usize, "drum-step", step))),
                                visible(key((3_usize, "drum-step", step))),
                                last,
                            ];
                            assert!(
                                column.windows(2).all(|p| p[0].bottom() < p[1].top()),
                                "{size:?} step {step}: {column:?}",
                            );
                        }
                    }
                    for i in 0..8_usize {
                        visible(key(("fit-lane", i)));
                    }
                });
                out.textures_delta.clear();
            }
        }
    }

    #[test]
    fn fit_clicks_edit_the_selected_voice_and_lane_and_preserve_playback() {
        let (ctx, mut app) = setup();
        app.panel.transport.playing = true;
        app.panel.transport.position = 321;
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1366.0, 768.0));
        let frame = |app: &mut App, events| {
            let raw = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                let mut view = screen;
                view.min.y += MENU_H;
                app.live_surface(ui, view);
            });
            out.textures_delta.clear();
        };
        let click = |app: &mut App, id| {
            frame(app, vec![]);
            let pos = ctx.read_response(id).unwrap().interact_rect.center();
            for pressed in [true, false] {
                frame(
                    app,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ],
                );
            }
        };
        click(&mut app, key((2_usize, "instrument", 11_usize)));
        assert_eq!(app.panel.inst808, 11);
        let before = app.drum_step(2, 11, 6);
        click(&mut app, key((2_usize, "drum-step", 6_usize)));
        assert_ne!(app.drum_step(2, 11, 6), before);
        click(&mut app, key(("band-fold", 1_usize)));
        assert_eq!(app.stage.focus, Some(1));
        click(&mut app, key(("fit-lane", 7_usize)));
        click(&mut app, key(("fit-sample-step", 15_usize)));
        assert_eq!(app.studio.selected, 7);
        assert_eq!(app.studio.settings.lanes[7].steps[15], 100);
        assert_eq!(app.studio.settings.lanes[0].steps[15], 0);
        click(&mut app, Id::unique(("fold", 1_usize)));
        assert_eq!(app.stage.focus, None);
        click(&mut app, key(("studio-layout", 1_usize)));
        assert!(app.stage.scroll);
        click(&mut app, key(("studio-layout", 0_usize)));
        assert!(app.stage.fitted());
        assert_eq!(app.studio.settings.lanes[7].steps[15], 100);
        assert_eq!(app.panel.transport.position, 321);
        assert!(app.panel.transport.playing);
    }
}

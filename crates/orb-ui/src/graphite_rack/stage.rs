//! Two views of one running studio. Layout state never changes pattern selection or transport.
use super::*;
use egui::{pos2, vec2};

mod fitted;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Size {
    #[default]
    Full,
    Compact,
    Mini,
}

#[derive(Default)]
pub(crate) struct Stage {
    performance: bool,
    /// Studio opens with all five sequencers visible. The scrolling rack keeps its own folds.
    scroll: bool,
    focus: Option<usize>,
    rows: [Size; 5],
    isolated: Option<usize>,
    detail: Option<usize>,
    /// Pre-solo channel enables. The mixer itself always holds the audible state.
    pub(crate) solo: Option<[bool; 5]>,
    pub(crate) solo_mask: [bool; 5],
}

impl Stage {
    fn fitted(&self) -> bool {
        !self.performance && !self.scroll
    }

    fn toggle_focus(&mut self, row: usize) {
        self.focus = (self.focus != Some(row)).then_some(row);
    }

    fn visible(&self, row: usize) -> Size {
        if let Some(selected) = self.isolated {
            if selected == row {
                Size::Full
            } else {
                Size::Mini
            }
        } else {
            self.rows[row]
        }
    }

    fn isolate(&mut self, row: usize) {
        self.isolated = (self.isolated != Some(row)).then_some(row);
    }

    fn cycle(&mut self, row: usize) {
        let size = self.visible(row);
        self.isolated = None;
        self.rows[row] = match size {
            Size::Mini => Size::Full,
            Size::Full => Size::Compact,
            Size::Compact => Size::Mini,
        };
    }
}

struct Geometry {
    channels: [Rect; 5],
    macros: Rect,
    rumble: Rect,
    gestures: Rect,
    master: Rect,
}

impl Geometry {
    fn fit(rect: Rect, detail: Option<usize>) -> Self {
        let small = rect.height() < 420.0;
        let gap = if small {
            3.0
        } else if rect.height() < 500.0 {
            4.0
        } else {
            6.0
        };
        let split = rect.left() + (rect.width() * 0.654).floor();
        let left = Rect::from_min_max(rect.min, pos2(split - gap, rect.bottom()));
        let right = Rect::from_min_max(pos2(split, rect.top()), rect.max);
        let mut rumble = right;
        // On a 1366x768 screen at 150%, hide secondary Rumble readouts
        // and meter graduations before shrinking the four rolls below 44 points.
        let master_h = if small {
            rumble.set_height((rect.height() - 264.0).clamp(104.0, 125.0));
            (rect.height() - rumble.height() - 2.0 * gap - 227.0).clamp(30.0, 48.0)
        } else {
            rumble.set_height((rect.height() * 0.244).clamp(125.0, 210.0));
            (rect.height() * 0.13).clamp(40.0, 104.0)
        };
        let master = Rect::from_min_max(pos2(split, rect.bottom() - master_h), rect.max);
        let gestures = Rect::from_min_max(
            pos2(split, rumble.bottom() + gap),
            pos2(rect.right(), master.top() - gap),
        );
        let row_h = (left.height() * 0.086).clamp(36.0, 76.0).floor();
        let mut y = rect.top();
        let channels = std::array::from_fn(|i| {
            let extended = if detail == Some(i) {
                (row_h - 3.0).min(44.0)
            } else {
                0.0
            };
            let band =
                Rect::from_min_size(pos2(left.left(), y), vec2(left.width(), row_h + extended));
            y = band.bottom() + gap;
            band
        });
        Self {
            channels,
            macros: Rect::from_min_max(pos2(left.left(), y), left.max),
            rumble,
            gestures,
            master,
        }
    }
}

fn section(ui: &mut Ui, id: &'static str, rect: Rect, draw: impl FnOnce(&mut Ui)) {
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    draw(&mut child);
}

fn frame(ui: &Ui, rect: Rect) {
    ui.painter().rect_filled(rect, 5.0, FACE);
    ui.painter().rect_stroke(
        rect,
        5.0,
        Stroke::new(1.0, BORDER),
        egui::StrokeKind::Inside,
    );
}

fn identity_mark(ui: &Ui, r: Rect, row: usize, synth: bool) {
    let p = ui.painter();
    let at = |x: f32, y: f32| r.min + vec2(x * r.width(), y * r.height());
    let stroke = Stroke::new(1.55, CHASSIS);
    if row < 2 {
        let path = (0..=24)
            .map(|i| {
                let x = i as f32 / 24.;
                at(
                    x,
                    if synth {
                        0.5 - (x * std::f32::consts::TAU * 1.5).sin() * 0.44
                    } else {
                        0.95 - (x * 2.0).fract() * 0.93
                    },
                )
            })
            .collect();
        p.add(egui::Shape::line(path, stroke));
    } else if row < 4 {
        for i in 0..6 {
            let high = if row == 2 { i % 3 == 0 } else { i % 2 == 0 };
            p.line_segment(
                [
                    at(i as f32 / 5., 0.91),
                    at(i as f32 / 5., if high { 0.08 } else { 0.62 }),
                ],
                Stroke::new(2.4, CHASSIS),
            );
        }
    } else {
        for (i, h) in [0.20, 0.42, 0.92, 0.61, 0.45, 0.82, 0.38, 0.26, 0.14]
            .into_iter()
            .enumerate()
        {
            let x = i as f32 / 8.;
            p.line_segment([at(x, 0.5 - h * 0.5), at(x, 0.5 + h * 0.5)], stroke);
        }
    }
}

fn led_strip(ui: &Ui, rect: Rect, reading: orb_engine::studio::meter::Reading) {
    if reading.hold > 0.0001 || reading.clip {
        ui.ctx().request_repaint_after(crate::app::METER_FRAME);
    }
    let peak = meter_db(reading.peak);
    let hold = meter_db(reading.hold);
    let count = (rect.width() / 8.0).floor().clamp(6.0, 48.0) as usize;
    let dx = rect.width() / count as f32;
    for i in 0..count {
        let target = -60.0 + 60.0 * (i + 1) as f32 / count as f32;
        let fill = if peak >= target || (i + 1 == count && reading.clip) {
            meter_color(target)
        } else {
            BORDER
        };
        ui.painter().rect_filled(
            Rect::from_min_size(
                rect.min + vec2(i as f32 * dx, 0.0),
                vec2((dx - 1.5).max(1.0), rect.height()),
            ),
            1.0,
            fill,
        );
    }
    if hold > -60.0 {
        let x = rect.left() + ((hold + 60.0) / 60.0).min(1.0) * rect.width();
        ui.painter().vline(x, rect.y_range(), Stroke::new(1.0, INK));
    }
}

impl App {
    pub fn set_performance(&mut self, value: bool) {
        if value != self.stage.performance {
            self.clear_pads();
            self.stage.performance = value;
        }
    }

    fn toggle_fullscreen(&mut self, ui: &Ui) {
        let full = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
        // Borderless fullscreen preserves the native restore bounds and current monitor.
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
        self.clear_pads();
    }

    pub(crate) fn stage_keys(&mut self, ui: &Ui) {
        let pressed = |k| {
            ui.input(|i|i.focused && i.events.iter().any(|e| matches!(e,
            egui::Event::Key{key,pressed:true,repeat:false,modifiers,..} if *key==k && modifiers.is_none())))
        };
        if pressed(egui::Key::F11) {
            self.toggle_fullscreen(ui);
        }
        if self.studio.modern && pressed(egui::Key::F12) {
            self.set_performance(!self.stage.performance);
        }
    }

    pub(super) fn stage_buttons(&mut self, ui: &mut Ui, rack: Rack) {
        if self.stage.performance {
            rack.text(ui, 25.0, 53.0, 8.0, "GRAPHITE STUDIO", DIM);
        } else {
            for (i, label) in ["FIT", "RACK"].into_iter().enumerate() {
                if button(
                    ui,
                    rack,
                    rack.rect(24.0 + 49.0 * i as f32, 43.0, 46.0, 20.0),
                    ("studio-layout", i),
                    label,
                    self.stage.scroll == (i == 1),
                )
                .on_hover_text(if i == 0 {
                    "Fit all five sequencers on screen. Click + to expand one machine."
                } else {
                    "Full scrolling rack with independent folds"
                })
                .clicked()
                {
                    self.stage.scroll = i == 1;
                    self.stage.focus = None;
                }
            }
        }
        for (i, name) in ["STUDIO", "PERFORMANCE"].into_iter().enumerate() {
            if button(
                ui,
                rack,
                rack.rect(130.0, 14.0 + i as f32 * 27.0, 87.0, 24.0),
                ("stage-mode", i),
                name,
                self.stage.performance == (i == 1),
            )
            .on_hover_text("Switch view (F12)")
            .clicked()
            {
                self.set_performance(i == 1);
            }
        }
        let rect = rack.rect(1229.0, 25.0, 28.0, 29.0);
        let full = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
        if button(ui, rack, rect, "stage-fullscreen", "", full)
            .on_hover_text("Fullscreen (F11)")
            .clicked()
        {
            self.toggle_fullscreen(ui);
        }
        let color = if full { Color32::BLACK } else { INK };
        for x in [-1.0, 1.0] {
            for y in [-1.0, 1.0] {
                let corner = rect.center() + vec2(x, y) * rect.height() * 0.27;
                ui.painter().add(egui::Shape::line(
                    vec![
                        corner - vec2(x, 0.0) * rect.height() * 0.18,
                        corner,
                        corner - vec2(0.0, y) * rect.height() * 0.18,
                    ],
                    Stroke::new(1.3, color),
                ));
            }
        }
    }

    pub(crate) fn live_surface(&mut self, ui: &mut Ui, rect: Rect) {
        let scale = (rect.width() / WIDTH).min(1.25);
        let rack = Rack {
            origin: pos2(rect.center().x - WIDTH * scale * 0.5, rect.top()),
            scale,
        };
        ui.painter().rect_filled(rect, 0., CHASSIS);
        self.rack_transport(ui, rack);
        let margin = (rect.width() * 0.006).clamp(5.0, 12.0);
        let recall = Rect::from_min_size(
            pos2(rect.left() + margin, rect.top() + 76.0 * scale),
            vec2(
                rect.width() - 2.0 * margin,
                (rect.height() * 0.109).clamp(72.0, 112.0),
            ),
        );
        section(ui, "recall-strip", recall, |ui| {
            self.recall_view(ui, recall)
        });
        let body = Rect::from_min_max(
            pos2(recall.left(), recall.bottom() + margin),
            pos2(recall.right(), rect.bottom() - margin),
        );
        if self.stage.performance {
            self.performance_body(ui, body);
        } else {
            self.studio_body(ui, body);
        }
        self.rack_editors(ui);
        if !self.stage.performance { self.sends_window(ui.ctx()); }
    }

    fn performance_body(&mut self, ui: &mut Ui, body: Rect) {
        let g = Geometry::fit(body, self.stage.detail);
        for (row, band) in g.channels.into_iter().enumerate() {
            let expanded = self.stage.detail == Some(row);
            self.band(ui, row, band, expanded);
        }
        section(ui, "live-macros", g.macros, |ui| {
            self.macros_view(ui, g.macros)
        });
        section(ui, "live-rumble", g.rumble, |ui| {
            self.rumble_view(ui, g.rumble)
        });
        let mut rolls = g.gestures;
        rolls.min.y = rolls.bottom() - (rolls.height() * 0.34).clamp(83., 160.);
        let sends = Rect::from_min_max(g.gestures.min, pos2(g.gestures.right(), rolls.top()-5.));
        section(ui, "live-sends", sends, |ui| self.send_matrix(ui, sends));
        let mut safety = g.master;
        safety.min.x = g.master.right() - (g.master.width()*0.17).clamp(55.,88.);
        let master = Rect::from_min_max(g.master.min, pos2(safety.left()-5.,g.master.bottom()));
        self.live_master(ui, master);
        section(ui, "live-rolls", rolls.union(safety), |ui| self.rolls_view(ui, rolls, safety));
    }

    fn studio_body(&mut self, ui: &mut Ui, body: Rect) {
        let width = (body.width() * 0.197).clamp(240.0, 374.0);
        let split = body.right() - width;
        let machines = Rect::from_min_max(body.min, pos2(split - 7.0, body.bottom()));
        let rumble = Rect::from_min_size(
            pos2(split, body.top()),
            vec2(width, (width * 0.60).clamp(152.0, 168.0)),
        );
        let fx = Rect::from_min_max(pos2(split, rumble.bottom() + 6.0), body.max);
        section(ui, "studio-machines", machines, |ui| {
            if self.stage.fitted() {
                self.fitted_machines(ui, machines);
                return;
            }
            egui::ScrollArea::both()
                .id_salt("rack-viewport")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let rail = 34.0;
                    let width = ui.available_width().max(1010.0);
                    let scale = (width - rail) / (1030.0 * WIDTH / 1280.0);
                    for i in 0..5 {
                        let mode = self.stage.visible(i);
                        let height = match mode {
                            Size::Full if i == 4 => 320.0 * scale,
                            Size::Full => ROWS[i].1 * scale,
                            Size::Compact => 101.0 * scale.max(0.88),
                            Size::Mini => 53.0 * scale.max(0.88),
                        };
                        let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                        // Each mixer creates its own nested scopes. Confine their cursor to
                        // this machine, so the next row always starts below the full card.
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .id_salt(("machine", i))
                                .max_rect(area),
                        );
                        child.set_clip_rect(area.intersect(ui.clip_rect()));
                        let ui = &mut child;
                        if mode != Size::Full {
                            self.band(ui, i, area, mode == Size::Compact);
                            continue;
                        }
                        self.full_card(ui, i, area, rail);
                    }
                });
        });
        section(ui, "studio-rumble", rumble, |ui| {
            self.rumble_view(ui, rumble)
        });
        let mut master = fx;
        master.min.y = master.bottom() - (fx.height() * 0.156).clamp(38., 98.);
        let effects = Rect::from_min_max(fx.min, pos2(fx.right(), master.top() - 6.));
        section(ui, "studio-effects", effects, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("rack-fx-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let (area, _) = ui.allocate_exact_size(
                        vec2(ui.available_width(), effects.height().max(305.)),
                        Sense::hover(),
                    );
                    self.graphite_fx(ui, area);
                });
        });
        self.live_master(ui, master);
    }

    fn full_card(&mut self, ui: &mut Ui, row: usize, area: Rect, width: f32) {
        let rect = Rect::from_min_size(area.min, vec2(width - 3.0, area.height()));
        frame(ui, rect);
        let colors = self.machine_colors(row);
        let rail = rect.shrink(1.0);
        color_rail(ui, rail, colors);
        let hit = Rect::from_min_size(rect.min, vec2(rect.width(), 34.0));
        if ui
            .interact(hit, egui::Id::unique(("fold", row)), Sense::click())
            .on_hover_text(if self.stage.fitted() {
                "Return to all five sequencers"
            } else {
                "Compact this machine"
            })
            .clicked()
        {
            if self.stage.fitted() {
                self.stage.focus = None;
            } else {
                self.stage.cycle(row);
            }
        }
        ui.painter().text(
            hit.center(),
            Align2::CENTER_CENTER,
            "−",
            FontId::proportional(19.0),
            CHASSIS,
        );
        let name = Rect::from_min_max(rect.min + vec2(0.0, 35.0), rect.max);
        self.name_control(ui, row, name);
        ui.painter().text(
            name.center(),
            Align2::CENTER_CENTER,
            ["A", "B", "808", "909", "SMP"][row],
            FontId::proportional(11.0),
            CHASSIS,
        );
        let card = Rect::from_min_max(area.min + vec2(width, 0.0), area.max);
        if row == 4 {
            self.graphite_sampler(ui, card);
        } else {
            let scale = (card.width() / (1030.0 * WIDTH / 1280.0)).min(card.height() / ROWS[row].1);
            let rack = Rack {
                origin: card.min - vec2(14.0 * WIDTH / 1280.0 * scale, 0.0),
                scale,
            };
            // egui combo boxes otherwise wrap long synth names into the rate controls.
            if row < 2 {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                ui.style_mut().override_font_id =
                    Some(FontId::proportional((14.0 * scale).clamp(10.0, 14.0)));
            }
            self.full_instrument(ui, rack, row, 0.0, ROWS[row].1);
            if row < 2 {
                self.graphite_sidechain(ui, rack.rect(858.0, 119.0, 176.0, 39.0), row);
            }
        }
    }

    fn name_control(&mut self, ui: &Ui, row: usize, rect: Rect) {
        let name = ui
            .interact(rect, egui::Id::unique(("stage-name", row)), Sense::click())
            .on_hover_text(
                "Double-click to focus this machine, again to restore the previous layout.",
            );
        if name.clicked() {
            if row < 4 {
                self.panel.focus = row;
            } else if self.stage.performance {
                self.studio.sampler_open = true;
            }
        }
        if name.double_clicked() {
            if self.stage.performance {
                self.stage.detail = (self.stage.detail != Some(row)).then_some(row);
            } else if self.stage.fitted() {
                self.stage.toggle_focus(row);
            } else {
                self.stage.isolate(row);
            }
        }
    }

    fn channel_on(&self, row: usize) -> bool {
        if row == 4 {
            self.studio.settings.sampler_bus.enabled
        } else {
            self.panel.toggle_on(&format!("mixer{}.mute", row + 1))
        }
    }

    fn set_power(&mut self, row: usize, value: bool) {
        if self.channel_on(row) == value {
            return;
        }
        if row == 4 {
            self.studio.settings.sampler_bus.enabled = value;
            self.studio.changed();
            self.doc.modified = true;
        } else {
            // The native mixer calls its positive channel-enable bit "mute".
            self.panel.press(&format!("mixer{}.mute", row + 1), 0.0);
        }
    }

    pub(crate) fn performance_solo(&mut self, row: usize) {
        if row >= 5 {
            return;
        }
        if self.stage.solo.is_none() {
            self.stage.solo = Some(std::array::from_fn(|i| self.channel_on(i)));
        }
        self.stage.solo_mask[row] = !self.stage.solo_mask[row];
        let powered = if self.stage.solo_mask.contains(&true) {
            self.stage.solo_mask
        } else {
            self.stage.solo.take().unwrap_or([true; 5])
        };
        for (i, on) in powered.into_iter().enumerate() {
            self.set_power(i, on);
        }
    }

    fn mute_channel(&mut self, row: usize) {
        if let Some(mut original) = self.stage.solo {
            // An explicit mute during solo is remembered even after the last solo ends.
            if self.stage.solo_mask[row] {
                original[row] = false;
                self.stage.solo = Some(original);
                self.performance_solo(row);
            } else {
                original[row] = !original[row];
                self.stage.solo = Some(original);
            }
        } else {
            self.set_power(row, !self.channel_on(row));
        }
    }

    fn strip_labels(&self, row: usize) -> (String, String) {
        if row < 2 {
            let slot = &self.studio.settings.synth_slots[row];
            let title = match (slot.tb_active(), slot.enabled) {
                (true, true) => "TB + SYN",
                (false, true) => "ACID SYNTH",
                (true, false) => "TB-303",
                (false, false) => "OFF",
            };
            let sub = if !slot.enabled {
                if slot.tb_active() {
                    "Acid line"
                } else {
                    "Layers muted"
                }
            } else if !slot.user_preset.is_empty() {
                &slot.user_preset
            } else {
                orb_engine::studio::acid_presets::PRESETS
                    .get(slot.preset as usize)
                    .map_or("USER", |p| p.0.rsplit(" / ").next().unwrap_or(p.0))
            };
            (format!("{title} {}", ["A", "B"][row]), sub.to_owned())
        } else if row == 4 {
            (
                "SAMPLER".into(),
                self.studio.names[self.studio.selected.min(7)].clone(),
            )
        } else {
            let (sound, native) = self.drum_labels(row, self.drum_column(row));
            let steps = self.drum_length(row);
            let name = if sound == native || self.stage.performance {
                format!("{native}  /  {steps} steps")
            } else {
                format!("{native}  /  {sound}")
            };
            (MACHINES[row].into(), name)
        }
    }

    fn activity(&self, ui: &Ui, row: usize, rect: Rect) {
        let t = self.panel.transport.position.max(0) as usize;
        let running = self.panel.transport.playing;
        let (primary, secondary) = self.machine_colors(row);
        let mut synth_hits = [false; 16];
        let mut synth_play = None;
        let mut hits = [false; 16];
        let mut play = None;
        if row < 2 {
            let slot = &self.studio.settings.synth_slots[row];
            let pat = &self.panel.rows[row];
            let p = usize::from(pat.pattern);
            if slot.tb_active() && pat.enabled {
                play = self.panel.playing_step303[row];
                for (idx, hit) in hits.iter_mut().enumerate() {
                    *hit =
                        idx < pat.len[p] as usize && !self.panel.synth[row].patterns[p][idx].rest;
                }
            }
            if slot.enabled && slot.sequence_enabled {
                let step = t / usize::from(slot.ticks_per_step()) % slot.step_count();
                let (keys, cursor) = if secondary.is_some() {
                    (&mut synth_hits, &mut synth_play)
                } else {
                    (&mut hits, &mut play)
                };
                *cursor = Some(step % 16);
                for (idx, hit) in keys.iter_mut().enumerate() {
                    let offset = step / 16 * 16 + idx;
                    *hit = offset < slot.step_count()
                        && slot.step(offset).notes.iter().any(|&v| v > 0);
                }
            }
        } else if row < 4 {
            let len = self.drum_length(row).max(1);
            let step = if row == 2 {
                self.panel.playing_step808
            } else {
                self.panel.playing_step909
            };
            let index = if len > 16 {
                t / 48 % len
            } else {
                step.unwrap_or(0)
            };
            play = Some(index % 16);
            for (idx, hit) in hits.iter_mut().enumerate() {
                let offset = index / 16 * 16 + idx;
                *hit = offset < len && (1..12).any(|voice| self.drum_step(row, voice, offset) > 0);
            }
        } else {
            play = Some((t / 48) % 16);
            for lane in &self.studio.settings.lanes {
                if lane.muted {
                    continue;
                }
                let first = (t / 768 % usize::from(lane.bars.max(1))) * 16;
                for (idx, hit) in hits.iter_mut().enumerate() {
                    *hit |= lane.steps.get(first + idx).is_some_and(|&v| v != 0);
                }
            }
        }
        let dx = rect.width() / 16.0;
        let draw = |rect: Rect, hits: [bool; 16], play: Option<usize>, accent: Color32| {
            for (i, hit) in hits.iter().enumerate() {
                let color = if running && play == Some(i) {
                    INK
                } else if *hit {
                    accent
                } else {
                    BORDER
                };
                let cell = Rect::from_min_size(
                    rect.min + vec2(i as f32 * dx, 0.0),
                    vec2(dx * 0.77, rect.height()),
                );
                ui.painter().rect_filled(cell, 1.0, color);
            }
        };
        // The TB and synth can have different lengths and subdivisions.
        if let Some(color) = secondary {
            let mut top = rect;
            top.max.y = rect.center().y - 0.75;
            let mut bottom = rect;
            bottom.min.y = rect.center().y + 0.75;
            draw(top, hits, play, primary);
            draw(bottom, synth_hits, synth_play, color);
        } else {
            draw(rect, hits, play, primary);
        }
    }

    fn band(&mut self, ui: &mut Ui, row: usize, area: Rect, expanded: bool) {
        instrument_panel(ui, area, self.machine_colors(row).0);
        let mut band = area.shrink2(vec2(6.0, 3.0));
        if expanded {
            band.set_height((area.height() * 0.5 - 2.0).max(32.0));
        }
        let rack = self.band_header(ui, row, band, expanded);
        if expanded {
            let quick = Rect::from_min_max(
                pos2(band.left(), band.bottom() + 2.0),
                area.max - vec2(3.0, 3.0),
            );
            self.quick_controls(ui, rack, row, quick);
        }
    }

    fn band_header(&mut self, ui: &mut Ui, row: usize, band: Rect, expanded: bool) -> Rack {
        let w = band.width();
        let scale = (w / 816.0).clamp(0.86, 1.35);
        let rack = Rack {
            origin: band.min,
            scale,
        };
        let colors = self.machine_colors(row);
        let accent = colors.0;
        ui.painter()
            .rect_filled(band, 2., accent.gamma_multiply(0.11));
        let cy = band.center().y;
        let x = band.left();
        let ctl = (32.0 * scale).max(32.0).min(band.height());
        let square = |offset: f32| {
            Rect::from_center_size(pos2(x + offset + ctl * 0.5, cy), Vec2::splat(ctl))
        };
        let folded = if self.stage.fitted() {
            self.stage.focus != Some(row)
        } else if self.stage.performance {
            !expanded
        } else {
            self.stage.visible(row) == Size::Mini
        };
        if button(
            ui,
            rack,
            square(0.0),
            ("band-fold", row),
            if !folded {
                "−"
            } else if self.stage.fitted() {
                "+"
            } else {
                ">"
            },
            false,
        )
        .on_hover_text(if self.stage.performance {
            "Toggle quick controls"
        } else if self.stage.fitted() {
            "Expand this machine. Click − to return to all five sequencers."
        } else {
            "Cycle MINI / FULL / COMPACT"
        })
        .clicked()
        {
            if self.stage.performance {
                self.stage.detail = folded.then_some(row);
            } else if self.stage.fitted() {
                self.stage.toggle_focus(row);
                if row < 4 {
                    self.panel.focus = row;
                }
            } else {
                self.stage.cycle(row);
            }
        }
        let plaque = Rect::from_min_max(
            pos2(x + ctl + 3.0, band.top()),
            pos2(x + w * 0.209 - 4.0, band.bottom()),
        );
        let mut name = plaque.shrink2(vec2((5.5 * scale).min(8.), 0.));
        self.name_control(ui, row, plaque);
        let (title, mut sub) = self.strip_labels(row);
        if row < 2 && self.studio.settings.synth_slots[row].enabled {
            let chord = acid_synth::chord_label(
                &self.studio.settings.synth_slots[row],
                &self.panel.synth_notes[row],
            );
            if !chord.is_empty() {
                sub = chord;
            }
        }
        let text = ui.painter().with_clip_rect(plaque);
        text.rect_filled(plaque, 2., accent);
        if let Some(other) = colors.1 {
            let mut right = plaque;
            right.min.x = plaque.right() - 7.;
            text.rect_filled(right, 1., other);
            name.max.x -= 6.;
        }
        let show_sub = name.height() >= 25.;
        if name.width() > 117. {
            // Each silhouette remains recognisable on a monochrome or dim monitor.
            let glyph = Rect::from_center_size(name.right_center() - vec2(12., 0.), vec2(22., 14.));
            identity_mark(
                ui,
                glyph,
                row,
                row < 2 && self.studio.settings.synth_slots[row].enabled,
            );
            name.max.x = glyph.left() - 3.;
        }
        let font = fitted_button_font(
            ui,
            name,
            &title,
            (14.5 * scale).clamp(12.0, 18.0).min(name.height() * 0.49),
            0.45,
        );
        let offset = if show_sub {
            (8.5 * scale).min(name.height() * 0.22)
        } else {
            0.0
        };
        text.text(
            name.left_center() - vec2(0., offset),
            Align2::LEFT_CENTER,
            &title,
            font,
            CHASSIS,
        );
        if show_sub {
            let sub = super::iron::short_name(&sub, (name.width() / 5.4).max(9.) as usize);
            let font = fitted_button_font(
                ui,
                name,
                &sub,
                (11.0 * scale).clamp(10., 14.).min(name.height() * 0.385),
                0.25,
            );
            text.text(
                name.left_center() + vec2(0., offset * 1.03),
                Align2::LEFT_CENTER,
                sub,
                font,
                Color32::from_rgb(33, 37, 42),
            );
        }
        let dx = (w * 0.295) / 9.0;
        let key = |i: usize| {
            Rect::from_center_size(
                pos2(x + w * 0.209 + dx * (i as f32 + 0.5), cy),
                vec2(dx - 2.0, (dx + 2.0).min(band.height())),
            )
        };
        let (bank, lit) = self.stage_bank(row);
        for k in 0..=8 {
            let id = format!("performance.pattern{row}.{k}");
            let label = if k == 0 {
                ["A", "B", "C", "D"][usize::from(bank)].to_owned()
            } else {
                k.to_string()
            };
            let tip = if k == 0 {
                "Next bank (A / B / C / D)"
            } else if row == 4 {
                "All eight lanes. A new pattern copies the current sequence."
            } else if row < 2 && self.studio.settings.synth_slots[row].enabled {
                "Switch active layers. A new synth pattern copies the current phrase."
            } else {
                "Select pattern"
            };
            if accent_button(
                ui,
                rack,
                key(k),
                &id,
                &label,
                lit.is_some_and(|n| usize::from(n) + 1 == k),
                accent,
            )
            .midi_menu(ui, &id)
            .on_hover_text(tip)
            .clicked()
            {
                self.stage_pattern(row, k);
            }
        }
        let mute_x = w * 0.685;
        let filter_x = mute_x - ctl - 5.0;
        let activity = Rect::from_min_size(
            pos2(x + 0.517 * w, cy - 6.0 * scale),
            vec2(filter_x - 0.526 * w, 12.0 * scale),
        );
        // On shorter screens FIT drops the quick row. Keep SOUND directly accessible.
        if self.stage.fitted() && !expanded && matches!(row, 2 | 3) {
            let h = band.height().min(28.0 * scale);
            self.sound_button(
                ui,
                rack,
                row,
                Rect::from_center_size(activity.center(), vec2(activity.width(), h)),
            );
        } else {
            self.activity(ui, row, activity);
        }
        self.performance_filter(ui, row, square(filter_x));
        let power_id = if row < 4 {
            format!("mixer{}.mute", row + 1)
        } else {
            "sampler.on".into()
        };
        let enabled = self.stage.solo.map_or_else(
            || self.channel_on(row),
            |saved| saved[row] || self.stage.solo_mask[row],
        );
        if accent_button(
            ui,
            rack,
            square(mute_x),
            ("band-mute", row),
            if enabled { "M" } else { "MUTE" },
            !enabled,
            TR_909,
        )
        .midi_menu(ui, &power_id)
        .on_hover_text("Mute")
        .clicked()
        {
            self.mute_channel(row);
        }
        if button(
            ui,
            rack,
            square(mute_x + ctl + 4.0),
            ("band-solo", row),
            if self.stage.solo_mask[row] {
                "SOLO"
            } else {
                "S"
            },
            self.stage.solo_mask[row],
        )
        .midi_menu(ui, &format!("performance.solo{row}"))
        .on_hover_text("Solo")
        .clicked()
        {
            self.performance_solo(row);
        }
        let start = x + mute_x + 2.0 * ctl + 17.0;
        let end = band.right() - w * 0.078;
        let fader = Rect::from_min_size(
            pos2(start, cy - 5.0 * scale),
            vec2((end - start).max(18.0), 10.0 * scale),
        );
        if row < 4 {
            self.rack_fader(ui, rack, &format!("mixer{}.level", row + 1), fader, false);
        } else {
            let bus = &mut self.studio.settings.sampler_bus;
            let mut value = (bus.gain * 999.0 / 2.0).round() as i32;
            if mix_fader(ui, scale, "sampler.level", fader, false, &mut value).changed() {
                bus.gain = f64::from(value) * 2.0 / 999.0;
                self.studio.changed();
                self.doc.modified = true;
            }
        }
        let mut reading = self.panel.studio_meters[row];
        if row == 4 {
            let right = self.panel.studio_meters[5];
            reading.peak = reading.peak.max(right.peak);
            reading.hold = reading.hold.max(right.hold);
            reading.clip |= right.clip;
        }
        led_strip(
            ui,
            Rect::from_min_size(
                pos2(end + 8.0, cy - 5.0 * scale),
                vec2(w * 0.078 - 10.0, 10.0 * scale),
            ),
            reading,
        );
        rack
    }

    fn quick_controls(&mut self, ui: &mut Ui, rack: Rack, row: usize, rect: Rect) {
        let editing_synth = row < 2 && self.studio.settings.synth_slots[row].editing_synth();
        let count = if editing_synth { 10 } else if row == 4 || (row >= 2 && (self.panel.vintage || self.stage.performance)) { 8 } else { 9 };
        let col = rect.width() / count as f32;
        let cell = |i: usize| {
            Rect::from_min_size(
                rect.min + vec2(col * i as f32, 0.0),
                vec2(col - 4.0, rect.height()),
            )
        };
        let mut dirty = false;
        if row < 2 {
            let slot = &mut self.studio.settings.synth_slots[row];
            if accent_button(
                ui,
                rack,
                cell(0),
                (row, "quick-tb"),
                "TB",
                slot.tb_active(),
                TB[row],
            )
            .clicked()
            {
                slot.tb_enabled = Some(!slot.tb_active());
                dirty = true;
            }
            if accent_button(
                ui,
                rack,
                cell(1),
                (row, "quick-syn"),
                "SYN",
                slot.enabled,
                SYN[row],
            )
            .clicked()
            {
                slot.set_synth_active(!slot.enabled);
                dirty = true;
            }
            let view = slot.editing_synth();
            if self.stage.fitted() && view {
                if button(
                    ui,
                    rack,
                    cell(2),
                    (row, "fit-keys"),
                    if slot.sequence_enabled {
                        "SEQ + KEYS"
                    } else {
                        "KEYS ONLY"
                    },
                    !slot.sequence_enabled,
                )
                .on_hover_text("Switch between sequence + keyboard and keyboard only.")
                .clicked()
                {
                    slot.sequence_enabled = !slot.sequence_enabled;
                    dirty = true;
                }
            } else if self.stage.fitted() {
                let id = format!("tb303_{}.wave", row + 1);
                let wave = self.panel.switch(&id);
                if button(
                    ui,
                    rack,
                    cell(2),
                    &id,
                    if wave == 0 { "SAW" } else { "SQUARE" },
                    false,
                )
                .midi_menu(ui, &id)
                .clicked()
                {
                    self.panel.set_switch(&id, u8::from(wave == 0));
                }
            } else if button(
                ui,
                rack,
                cell(2),
                (row, "quick-view"),
                if view { "VIEW SYN" } else { "VIEW TB" },
                false,
            )
            .clicked()
            {
                slot.edit_synth = Some(!view);
                dirty = true;
            }
        } else if row < 4 {
            for (i, key) in ["dist", "pcf", "comp"].into_iter().enumerate() {
                let id = format!("mixer{}.{key}", row + 1);
                if mixer_button(
                    ui,
                    cell(i),
                    rack.scale,
                    &id,
                    &key.to_uppercase(),
                    self.panel.insert_active(&id),
                )
                .on_hover_text(super::insert_hint(key))
                .clicked()
                {
                    self.panel.press(&id, 0.0);
                }
            }
        } else {
            let lane = self.studio.selected.min(7);
            let selected = &mut self.studio.settings.lanes[lane];
            if button(
                ui,
                rack,
                cell(0),
                "quick-lane-mute",
                "MUTE LANE",
                selected.muted,
            )
            .clicked()
            {
                selected.muted = !selected.muted;
                dirty = true;
            }
            if button(
                ui,
                rack,
                cell(1),
                "quick-lane-solo",
                "SOLO LANE",
                selected.solo,
            )
            .clicked()
            {
                selected.solo = !selected.solo;
                dirty = true;
            }
            if button(ui, rack, cell(2), "quick-audition", "AUDITION", false).clicked()
                && let Some(link) = &mut self.link
            {
                link.effect_command(orb_player::Command::StudioAudition(lane));
            }
        }
        let synth = row < 2 && self.studio.settings.synth_slots[row].editing_synth();
        let dial_count = if matches!(row, 2 | 3) {
            self.quick_drum_controls(ui, rack, row, cell(3).union(cell(6)));
            0
        } else {
            4
        };
        for i in 0..dial_count {
            let region = cell(i + 3);
            let side = region.height().min(region.width() * 0.49);
            let dial = Rect::from_center_size(
                region.left_center() + vec2(side * 0.5 + (region.width() - 2.0 * side) * 0.25, 0.0),
                Vec2::splat(side),
            );
            let (id, label) = if synth {
                let (key, name) = [
                    ("timbre", "TIMBRE"),
                    ("movement", "MOVE"),
                    ("width", "WIDTH"),
                    ("space", "SPACE"),
                ][i];
                (format!("acidsynth{}.{key}", row + 1), name)
            } else if row < 2 {
                let (key, name) = [
                    ("cutoff", "CUT"),
                    ("reso", "RES"),
                    ("decay", "DEC"),
                    ("accent", "ACC"),
                ][i];
                (format!("tb303_{}.{key}", row + 1), name)
            } else {
                let key = ["pan", "delay", "send", "dist"][i];
                (format!("sampler.{key}"), ["PAN", "DLY", "REV", "DIST"][i])
            };
            let label_area = Rect::from_min_max(pos2(dial.right(), region.top()), region.max);
            if synth {
                let value = &mut self.studio.settings.synth_slots[row].macros[i];
                let mut v = (*value * 1000.0).round() as i32;
                if mix_knob(ui, rack.scale, &id, "", dial, &mut v).changed() {
                    *value = v as f32 / 1000.0;
                    dirty = true;
                }
            } else if row == 4 {
                let bus = &mut self.studio.settings.sampler_bus;
                if i == 3 {
                    let on = bus.dist && self.panel.toggle_on("dist.on");
                    if mixer_button(ui, region, rack.scale, &id, label, on).clicked() {
                        self.panel.toggle_sampler_dist(&mut bus.dist);
                        dirty = true;
                    }
                    continue;
                }
                let mut v = ([0.5 * (bus.pan + 1.0), bus.delay, bus.reverb_send][i] * 1000.0)
                    .round() as i32;
                if mix_knob(ui, rack.scale, &id, "", dial, &mut v).changed() {
                    let x = f64::from(v) / 1000.0;
                    match i {
                        0 => bus.pan = x * 2.0 - 1.0,
                        1 => bus.delay = x,
                        _ => bus.reverb_send = x,
                    }
                    dirty = true;
                }
            } else {
                self.rack_knob(ui, rack, &id, "", dial);
            }
            ui.painter().text(
                label_area.center(),
                Align2::CENTER_CENTER,
                label,
                fitted_button_font(ui, label_area, label, 10.5 * rack.scale, rack.scale),
                INK,
            );
        }
        if row < 2 {
            self.sidechain_strip(ui, cell(7), row);
            if editing_synth {
                let gate = self.studio.settings.synth_slots[row].gater.enabled;
                if accent_button(ui, rack, cell(8), ("voice",row), if gate {"VOICE •"} else {"VOICE"}, gate, SYN[row])
                    .on_hover_text("Voice, output trim and TR-triggered gater")
                    .clicked() {
                    App::open_acid_voice(ui.ctx(), row);
                }
            }
        } else if row < 4 && !self.panel.vintage && !self.stage.performance {
            let key = egui::Id::unique("show-tr-sends");
            let open = ui.ctx().data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
            if accent_button(ui, rack, cell(7), ("sends",row), "DLY ALL", open, FX)
                .on_hover_text("Edit all 22 TR sends and both kit levels")
                .clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(key,!open));
            }
        }
        if button(ui, rack, cell(count-1), ("quick-edit", row), "EDIT", false).clicked() {
            if row == 4 {
                self.studio.sampler_open = true;
            } else {
                ui.ctx()
                    .data_mut(|d| d.insert_temp(egui::Id::unique("graphite-edit"), Some(row)));
            }
        }
        if dirty {
            self.studio.changed();
            self.doc.modified = true;
        }
    }

    fn live_master(&self, ui: &Ui, rect: Rect) {
        frame(ui, rect);
        let inside = rect.shrink(5.0);
        let scale = (inside.width() / 465.0).clamp(0.85, 1.3);
        let badge = inside.right() - 46.0 * scale;
        let label = |p: Pos2, s: &str, size: f32, color: Color32| {
            ui.painter().text(
                p,
                Align2::CENTER_CENTER,
                s,
                FontId::proportional(size * scale),
                color,
            );
        };
        let meter = Rect::from_min_max(
            inside.min + vec2(17.0, 0.0),
            pos2(badge - 51.0 * scale, inside.bottom()),
        );
        let tick_top = meter.height() >= 48.0;
        let cy = meter.center().y;
        let h = (meter.height() * 0.18).clamp(5.0, 12.0);
        for ch in 0..2 {
            let y = cy + (ch as f32 - 0.5) * (h + 4.0);
            let reading = self.panel.studio_meters[6 + ch];
            label(pos2(inside.left() + 7.0, y), ["L", "R"][ch], 10.0, INK);
            led_strip(
                ui,
                Rect::from_center_size(pos2(meter.center().x, y), vec2(meter.width(), h)),
                reading,
            );
        }
        if tick_top {
            ui.painter().text(
                meter.left_top(),
                Align2::LEFT_TOP,
                "MASTER",
                FontId::proportional(11.0 * scale),
                ACID,
            );
            if meter.width() >= 156.0 * scale {
                let reduction = self.limiter_reduction_db();
                let (text, color) = if self.master_limiter_enabled() {
                    let color = if reduction > 0.05 {
                        meter_color(-4.0)
                    } else {
                        DIM
                    };
                    (format!("LIMIT · GR {reduction:.1} dB"), color)
                } else {
                    ("LIMIT OFF".to_owned(), meter_color(-4.0))
                };
                ui.painter().text(
                    meter.right_top(),
                    Align2::RIGHT_TOP,
                    text,
                    FontId::proportional(10.0 * scale),
                    color,
                );
            }
            for db in [-48, -36, -24, -12, -6, 0] {
                let x = meter.right() + db as f32 / 60.0 * meter.width();
                label(pos2(x, meter.bottom() - 5.0), &db.to_string(), 9.0, DIM);
            }
        }
        let load = self.audio_load_percent();
        let usage = load.map_or_else(|| "—".to_owned(), |p| format!("{p:.0}%"));
        label(pos2(badge, cy - 7.5), "AUDIO CPU", 10.0, DIM);
        label(
            pos2(badge, cy + 6.0),
            &usage,
            12.0,
            if load.is_some_and(|p| p > 70.0) {
                meter_color(-4.0)
            } else {
                INK
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Panel;

    #[test]
    fn laptop_geometry_keeps_sends_and_rolls_fixed_and_all_channels_reachable() {
        for size in [vec2(1366.0, 768.0), vec2(1920.0, 1080.0)] {
            for dpi in [1.0, 1.25, 1.5] {
                let viewport = size / dpi;
                let margin = (viewport.x * 0.006).clamp(5.0, 12.0);
                let top = crate::menu::MENU_H
                    + margin
                    + 76.0 * viewport.x / WIDTH
                    + ((viewport.y - crate::menu::MENU_H) * 0.109).clamp(72.0, 112.0);
                let body =
                    Rect::from_min_max(pos2(margin, top), viewport.to_pos2() - Vec2::splat(margin));
                let idle = Geometry::fit(body, None);
                for detail in 0..5 {
                    let g = Geometry::fit(body, Some(detail));
                    assert_eq!(g.gestures, idle.gestures);
                    assert!(g.gestures.width() >= 261.0 && g.gestures.height() >= 226.0);
                    if dpi == 1.0 {
                        assert!(g.gestures.height() >= 256.0);
                    }
                    assert!(g.macros.height() >= 120.0);
                    for pair in g.channels.windows(2) {
                        assert!(pair[0].bottom() < pair[1].top());
                    }
                    for channel in g.channels {
                        assert!(body.contains_rect(channel));
                        assert!(!g.macros.intersects(channel));
                        assert!(channel.height() >= 36.0);
                    }
                    assert!(!g.master.intersects(g.gestures));
                    assert!(!g.gestures.intersects(g.rumble));
                    assert!(!g.gestures.intersects(g.macros));
                }
            }
        }
    }

    #[test]
    fn isolating_and_restoring_a_machine_never_changes_the_original_mix() {
        let mut a = App::new(Panel::new(), None);
        a.stage.cycle(0);
        a.stage.cycle(1);
        a.stage.cycle(1);
        assert_eq!(a.stage.visible(0), Size::Compact);
        assert_eq!(a.stage.visible(1), Size::Mini);
        let layout = a.stage.rows;
        a.mute_channel(3);
        a.performance_solo(0);
        a.performance_solo(4);
        let flags = |a: &App| std::array::from_fn::<bool, 5, _>(|i| a.channel_on(i));
        assert_eq!(flags(&a), [true, false, false, false, true]);
        a.stage.isolate(1);
        assert_eq!(a.stage.visible(1), Size::Full);
        assert_eq!(a.stage.visible(0), Size::Mini);
        a.stage.isolate(1);
        assert_eq!(a.stage.rows, layout);
        a.performance_solo(0);
        assert_eq!(flags(&a), [false, false, false, false, true]);
        a.performance_solo(4);
        assert_eq!(flags(&a), [true, true, true, false, true]);
    }

    #[test]
    fn fullscreen_and_performance_keys_are_independent_during_playback() {
        let ctx = egui::Context::default();
        let mut a = App::new(Panel::new(), None);
        a.studio.modern = true;
        a.panel.transport.playing = true;
        a.panel.transport.position = 321;
        a.panel.focus = 2;
        for i in 0..20 {
            let key = if i % 2 == 0 {
                egui::Key::F11
            } else {
                egui::Key::F12
            };
            let mut raw = egui::RawInput::default();
            raw.viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .fullscreen = Some(i % 4 >= 2);
            raw.events = [true, false]
                .into_iter()
                .map(|pressed| egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                })
                .collect();
            let mut out = ctx.run_ui(raw, |ui| a.stage_keys(ui));
            out.textures_delta.clear();
            let full = out.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .iter()
                .find_map(|cmd| {
                    if let egui::ViewportCommand::Fullscreen(v) = cmd {
                        Some(*v)
                    } else {
                        None
                    }
                });
            assert_eq!(full, (key == egui::Key::F11).then_some(i % 4 == 0));
            assert_eq!(a.stage.performance, matches!(i % 4, 1 | 2));
            assert_eq!(a.panel.transport.position, 321);
            assert!(a.panel.transport.playing);
            assert_eq!(a.panel.focus, 2);
        }
    }

    #[test]
    fn full_studio_cards_reserve_every_sequencer_even_with_nested_mixers() {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let mut a = App::new(Panel::new(), None);
        a.studio.modern = true;
        a.stage.scroll = true;
        a.studio.settings.synth_slots[1].enabled = true;
        a.studio.settings.synth_slots[1].edit_synth = Some(true);
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1760.0, 1440.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| a.show(ui));
        output.textures_delta.clear();
        let response = |tag: &str, row: usize| {
            ctx.read_response(egui::Id::unique((tag, row)))
                .unwrap()
                .interact_rect
        };
        for row in 0..4 {
            let name = response("stage-name", row);
            let next = response("fold", row + 1);
            assert!(next.is_positive() && name.is_positive());
            assert!(
                next.top() > name.bottom(),
                "row {row}: {name:?} overlaps {next:?}"
            );
        }
    }

    #[test]
    fn layer_colors_follow_the_audible_machines_and_not_the_editor() {
        let mut app = App::new(Panel::new(), None);
        let all = [TB[0], TB[1], SYN[0], SYN[1], TR_808, TR_909, SAMPLER];
        for (i, c) in all.iter().enumerate() {
            assert!(!all[..i].contains(c));
        }
        for row in 0..2 {
            for edit_synth in [false, true] {
                let slot = &mut app.studio.settings.synth_slots[row];
                slot.edit_synth = Some(edit_synth);
                slot.enabled = false;
                slot.tb_enabled = Some(true);
                assert_eq!(app.machine_colors(row), (TB[row], None));
                app.studio.settings.synth_slots[row].enabled = true;
                assert_eq!(app.machine_colors(row), (TB[row], Some(SYN[row])));
                app.studio.settings.synth_slots[row].tb_enabled = Some(false);
                assert_eq!(app.machine_colors(row), (SYN[row], None));
            }
        }
    }

    #[test]
    fn all_five_compact_strips_render_with_a_live_synth_and_sampler() {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let mut a = App::new(Panel::new(), None);
        a.studio.modern = true;
        a.stage.scroll = true;
        a.studio.settings.synth_slots[1].enabled = true;
        a.studio.settings.synth_slots[1].edit_synth = Some(true);
        a.stage.rows = [Size::Compact; 5];
        a.studio.settings.rumble.values = [0.; 6];
        for live in [false, true] {
            a.set_performance(live);
            for size in [
                vec2(1366.0, 768.0),
                vec2(912.0, 512.0),
                vec2(1920.0, 1080.0),
            ] {
                let raw = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(raw, |ui| a.show(ui));
                output.textures_delta.clear();
                let labels: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) => Some(t.galley.text()),
                        _ => None,
                    })
                    .collect();
                for (label, accent) in [
                    ("TB-303 A", TB[0]),
                    ("ACID SYNTH B", SYN[1]),
                    ("TR-808", TR_808),
                    ("TR-909", TR_909),
                    ("SAMPLER", SAMPLER),
                ] {
                    assert!(
                        labels.contains(&label),
                        "{label} missing at {size:?}, live={live}"
                    );
                    assert!(
                        output.shapes.iter().any(|s| matches!(&s.shape,
                            egui::Shape::Rect(r) if r.fill == accent && r.rect.height() > 2.0 * r.rect.width()
                        )),
                        "{label} has no color rail at {size:?}, live={live}"
                    );
                }
                if live {
                    assert!(labels.contains(&"PERFORMANCE MACROS"));
                    assert!(labels.contains(&"ROLL"));
                    assert!(labels.contains(&"SILENCE"));
                    assert!(!labels.contains(&"FX PADS"));
                }
                // Validate the actual GPU input, including idle macro and rumble arcs.
                for primitive in ctx.tessellate(output.shapes, output.pixels_per_point) {
                    if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
                        assert!(
                            mesh.vertices
                                .iter()
                                .all(|v| v.pos.is_finite() && v.uv.is_finite()),
                            "invalid vertex at {size:?}, live={live}"
                        );
                    }
                }
            }
        }
    }
}

use crate::config::Config;
use cursorflow::{
    metrics::{NAMES, Stats},
    motion::*,
};
use egui::*;
use glam::DVec2;
use std::collections::VecDeque;
const CYAN: Color32 = Color32::from_rgb(74, 222, 248);
const MUTED: Color32 = Color32::from_rgb(146, 162, 185);
const LINE: Color32 = Color32::from_rgb(41, 52, 69);
const COLORS: [Color32; 3] = [Color32::WHITE, CYAN, Color32::from_rgb(255, 182, 76)];
const BG: Color32 = Color32::from_rgb(12, 16, 24);
const PANEL: Color32 = Color32::from_rgb(19, 26, 38);
#[derive(Default)]
pub struct Lab {
    pub cfg: Config,
    pub paused: bool,
    pub synthetic: bool,
    pub run: bool,
    pub busy: bool,
    pub status: String,
    pub canvas: RectBox,
    pub hz: f64,
    pub device: String,
    pub timing: String,
    pub resources: String,
    pub drops: u64,
    pub point: [Estimate; 3],
    pub stats: [Stats; 3],
    pub trails: [VecDeque<DVec2>; 3],
    pub scale: f32,
    pub poll: f64,
    pub active: bool,
    pub stop: bool,
    pub cadence: bool,
    pub errors: [f64; 3],
    pub beyond: [f64; 3],
    pub age: [f64; 3],
}
pub struct RectBox(pub Rect);
impl Default for RectBox {
    fn default() -> Self {
        Self(Rect::NOTHING)
    }
}
fn label(s: impl Into<String>) -> RichText {
    RichText::new(s).monospace().size(12.).color(MUTED)
}
fn arrow(p: &Painter, a: Pos2, col: Color32) {
    let points = [
        (0., 0.),
        (5., 21.),
        (9., 15.),
        (14., 24.),
        (18., 22.),
        (13., 13.),
        (21., 12.),
    ]
    .map(|(x, y)| a + vec2(x, y));
    for idx in [[0, 1, 2], [0, 2, 5], [0, 5, 6], [2, 3, 4], [2, 4, 5]] {
        p.add(Shape::convex_polygon(
            idx.map(|i: usize| points[i]).to_vec(),
            col,
            Stroke::NONE,
        ));
    }
    p.add(Shape::closed_line(
        points.to_vec(),
        Stroke::new(1.2_f32, BG),
    ));
}
impl Lab {
    pub fn bounds(&self) -> DVec2 {
        let r = self.canvas.0;
        DVec2::new(
            (r.width() - 224.).max(100.) as _,
            (r.height() / if self.cfg.view == 0 { 3. } else { 1. } - 48.).max(40.) as _,
        ) * self.scale as f64
            * 0.5
    }
    pub fn show(&mut self, ctx: &Context, e: &Engine) {
        CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(22))
            .show(ctx, |ui| self.body(ui, e));
    }
    fn body(&mut self, ui: &mut Ui, e: &Engine) {
        ui.spacing_mut().item_spacing = vec2(12., 10.);
        ui.spacing_mut().button_padding = vec2(12., 7.);
        ui.visuals_mut().selection.bg_fill = Color32::from_rgb(17, 86, 109);
        ui.visuals_mut().widgets.inactive.bg_fill = LINE;
        ui.visuals_mut().override_text_color = Some(Color32::from_rgb(218, 229, 244));
        ui.horizontal(|ui| {
            ui.label(RichText::new("CursorFlow").strong().size(24.));
            ui.separator();
            ui.colored_label(
                if self.paused {
                    MUTED
                } else {
                    Color32::from_rgb(92, 230, 170)
                },
                if self.paused {
                    "●  PAUSED"
                } else if self.synthetic {
                    "●  SYNTHETIC"
                } else {
                    "●  LIVE"
                },
            );
            if self.synthetic {
                ui.selectable_value(&mut self.stop, false, "Ellipse");
                ui.selectable_value(&mut self.stop, true, "Stop");
            } else {
                ui.label(label(&self.device));
            }
            ui.label(label(format!(
                "{:.0} Hz    /    Display {:.0} Hz",
                self.poll, self.hz
            )));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button(if self.paused { "Resume" } else { "Pause" })
                    .clicked()
                {
                    self.paused = !self.paused;
                }
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(label("MOTION COMPARISON"));
            for (i, text) in ["Stacked", "Overlay", "Single"].iter().enumerate() {
                ui.selectable_value(&mut self.cfg.view, i, *text);
            }
            if self.cfg.view == 2 {
                for (i, name) in NAMES.iter().enumerate() {
                    ui.selectable_value(
                        &mut self.cfg.selected,
                        i,
                        RichText::new(*name).color(COLORS[i]),
                    );
                }
            }
        });
        let (r, _) = ui.allocate_exact_size(
            vec2(
                ui.available_width(),
                (ui.available_height() - 202.).max(160.),
            ),
            Sense::click(),
        );
        self.canvas.0 = r;
        let painter = ui.painter_at(r);
        painter.rect_filled(r, 10., PANEL);
        let stacked = self.cfg.view == 0;
        let lane = r.height() / if stacked { 3. } else { 1. };
        let center = r.center().x + 76.;
        for i in 0..3 {
            if self.cfg.view == 2 && i != self.cfg.selected {
                continue;
            }
            let y = r.top() + lane * (if stacked { i as f32 + 0.5 } else { 0.5 });
            let color = COLORS[i];
            let ly = if self.cfg.view == 1 {
                r.top() + r.height() * (i as f32 + 0.5) / 3.
            } else {
                y
            };
            let (still, cv) = self.stats[i].values();
            let left = r.left() + 18.;
            painter.text(
                pos2(left, ly - 14.),
                Align2::LEFT_CENTER,
                NAMES[i].to_uppercase(),
                FontId::monospace(14.),
                color,
            );
            painter.text(
                pos2(left, ly + 7.),
                Align2::LEFT_CENTER,
                format!("Still {:4.1}%   CV {:.2}", still, cv),
                FontId::monospace(11.),
                MUTED,
            );

            let delay = self.age[i];
            painter.text(
                pos2(left, ly + 23.),
                Align2::LEFT_CENTER,
                if self.synthetic {
                    format!("{delay:.1} ms   Δ {:.2} px", self.errors[i])
                } else {
                    format!("{delay:+.2} ms delay")
                },
                FontId::monospace(11.),
                MUTED,
            );
            if self.synthetic && self.stop {
                painter.text(
                    pos2(left, ly - 30.),
                    Align2::LEFT_CENTER,
                    format!("Peak over {:.2} px", self.beyond[i]),
                    FontId::monospace(10.),
                    MUTED,
                );
            }
            if stacked && i > 0 {
                painter.hline(r.x_range(), y - lane / 2., Stroke::new(1_f32, LINE));
            }
            if stacked || i == 0 || self.cfg.view == 2 {
                painter.line_segment(
                    [pos2(r.left() + 172., y), pos2(r.right() - 16., y)],
                    Stroke::new(1_f32, LINE),
                );
                for j in -50..=50 {
                    let x = center + j as f32 * 44.;
                    if x > r.left() + 172. && x < r.right() - 16. {
                        painter.vline(
                            x,
                            y - 4.0..=y + 4.,
                            Stroke::new(1_f32, MUTED.gamma_multiply(0.55)),
                        );
                    }
                }
            }
            let map = |p: DVec2| {
                pos2(
                    center + p.x as f32 / self.scale,
                    y + p.y as f32 / self.scale,
                )
            };
            if self.cfg.trails {
                for (n, &pt) in self.trails[i].iter().enumerate() {
                    painter.circle_filled(map(pt), 2., color.gamma_multiply((n + 1) as f32 / 38.));
                }
            }
            let pt = map(self.point[i].pos);
            if self.cfg.view == 1 {
                painter.circle_stroke(pt, 5. + 4. * i as f32, Stroke::new(1.5_f32, color));
            }
            arrow(&painter, pt, color);
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(label(&self.timing));
            ui.label(label(&self.resources));
        });
        let [lo, mid, hi] = e.jitter();
        ui.label(label(format!("Report P05 / 50 / 95    {lo:.2} / {mid:.2} / {hi:.2} ms      Dropped {}      Prediction residual {}",self.drops,e.prediction_error.map_or("—".into(),|v|format!("{v:.2} px")))));
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Buffer");
            let mut delay = if self.cfg.auto {
                e.delay()
            } else {
                self.cfg.delay
            };
            if ui
                .add_enabled(
                    !self.cfg.auto,
                    Slider::new(&mut delay, 0.0..=24.)
                        .suffix(" ms")
                        .fixed_decimals(1),
                )
                .changed()
                && !self.cfg.auto
            {
                self.cfg.delay = delay;
            }
            ui.checkbox(&mut self.cfg.auto, "Auto");
            ui.label("Prediction");
            ui.add(
                Slider::new(&mut self.cfg.prediction, 0.0..=4.)
                    .suffix(" ms")
                    .fixed_decimals(1),
            );
            ui.label("Sensitivity");
            ui.add(Slider::new(&mut self.cfg.sensitivity, 0.1..=4.).suffix("×"));
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.synthetic, false, "Live input");
            ui.selectable_value(&mut self.synthetic, true, "Synthetic test");
            ui.separator();
            ui.add_enabled(!self.cadence, Checkbox::new(&mut self.cfg.sync, "VSync"));
            ui.checkbox(&mut self.cfg.trails, "Motion trails");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !self.busy,
                        Button::new(
                            RichText::new(if self.busy {
                                "Exporting…"
                            } else {
                                "Run & export CSV"
                            })
                            .color(BG)
                            .strong(),
                        )
                        .fill(CYAN),
                    )
                    .clicked()
                {
                    self.run = true;
                }
            });
        });
        ui.label(label(if self.status.is_empty(){"1–3  Isolate     Space  Pause     T  Trails     V  VSync     B  Benchmark     F11  Fullscreen     Esc  Release"}else{&self.status}));
    }
}
#[test]
fn controls_fit_at_minimum_size() {
    let ctx = Context::default();
    let mut lab = Lab {
        scale: 1.,
        synthetic: true,
        stop: true,
        ..Default::default()
    };
    for view in 0..3 {
        lab.cfg.view = view;
        let bounds = Rect::from_min_size(Pos2::ZERO, vec2(910., 610.));
        let raw = RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        };
        let out = ctx.run(raw, |ctx| lab.show(ctx, &Engine::default()));
        assert!(lab.canvas.0.height() >= 180.);
        for item in out.shapes {
            if let Shape::Text(t) = item.shape {
                assert!(
                    bounds
                        .expand(2.)
                        .contains_rect(t.galley.rect.translate(t.pos.to_vec2())),
                    "{}",
                    t.galley.text()
                );
            }
        }
    }
}

use crate::motion::*;
use glam::DVec2;
use std::{
    path::Path,
    time::{Duration as D, Instant},
};
pub const NAMES: [&str; 3] = ["Baseline", "Precision", "Predictive"];
pub const PATHS: [&str; 9] = [
    "100", "500", "2000", "circle", "ramp", "stop", "reverse", "fine", "loss",
];
pub fn truth(k: usize, t: f64) -> DVec2 {
    let x = match k {
        0 => 100. * t,
        2 => 2000. * t,
        3 => return DVec2::from_angle(4. * t) * 125.,
        4 => 500. * (t - (t * std::f64::consts::TAU / 10.).sin() * 10. / std::f64::consts::TAU),
        5 => 500. * t.min(5.),
        6 => 500. * (0.25 - (t % 0.5 - 0.25).abs()),
        7 => {
            let n = (t * 10.) as usize;
            if n.is_multiple_of(2) {
                0.
            } else {
                (n / 2 % 5 + 1) as f64
            }
        }
        _ => 500. * t,
    };
    DVec2::new(x, 0.)
}
#[derive(Default, Clone, Copy)]
pub struct Stats {
    n: usize,
    still: usize,
    sum: f64,
    sq: f64,
}
impl Stats {
    pub fn add(&mut self, d: f64) {
        self.n += 1;
        self.still += usize::from(d < 1e-9);
        self.sum += d;
        self.sq += d * d;
    }
    pub fn values(self) -> (f64, f64) {
        (
            100. * self.still as f64 / self.n.max(1) as f64,
            (self.sq * self.n as f64 / self.sum.powi(2) - 1.)
                .max(0.)
                .sqrt(),
        )
    }
}
#[derive(Default, Clone, Copy, Debug)]
pub struct ResultRow {
    pub still: f64,
    pub cv: f64,
    pub delay: f64,
    pub overshoot: f64,
    pub error: f64,
    pub final_error: f64,
    pub us: f64,
}
pub fn run(
    k: usize,
    hz: u32,
    fps: u32,
    mut out: Option<&mut csv::Writer<std::fs::File>>,
) -> anyhow::Result<[ResultRow; 3]> {
    let mut engine = Engine::default();
    let mut rows = [ResultRow::default(); 3];
    let mut stats = [Stats::default(); 3];
    let mut prev = [DVec2::ZERO; 3];
    let mut next = 0.;
    let mut report = 0;
    let mut count = 0.;
    let mut elapsed = D::ZERO;
    for i in 0..=10 * fps {
        let t = i as f64 / fps as f64;
        let now = D::from_secs_f64(t);
        let target = truth(k, t);
        let start = Instant::now();
        while D::from_secs_f64(next) <= now {
            engine.push_sample(MouseSample {
                timestamp: D::from_secs_f64(next),
                position: truth(k, next),
            });
            report += 1;
            next = if k == 8 {
                next + [1., 0.7, 1.3, 1., 2., 0.9, 1.1][report % 7] / hz as f64
            } else {
                report as f64 / hz as f64
            };
        }
        let estimates = engine.frame(now);
        elapsed += start.elapsed();
        let active = i > fps / 4 && (k != 5 || t <= 5.);
        if active {
            count += 1.;
        }
        for (j, e) in estimates.iter().enumerate() {
            let d = e.pos.distance(prev[j]);
            prev[j] = e.pos;
            let delay = (t - e.time.as_secs_f64()) * 1000.;
            let error = e.pos.distance(target);
            let r = &mut rows[j];
            if active {
                stats[j].add(d);
                r.delay += delay;
                r.error += error;
            }
            if k == 5 && t >= 5. {
                r.overshoot = r.overshoot.max(e.pos.x - 2500.);
            }
            r.final_error = error;
            if let Some(w) = out.as_mut() {
                w.serialize((
                    PATHS[k], hz, fps, NAMES[j], t, target.x, target.y, e.pos.x, e.pos.y, d, delay,
                    error, active,
                ))?;
            }
        }
    }
    for (r, s) in rows.iter_mut().zip(stats) {
        (r.still, r.cv) = s.values();
        r.delay /= count;
        r.error /= count;
        r.us = elapsed.as_secs_f64() * 1e6 / (10 * fps + 1) as f64;
    }
    Ok(rows)
}
pub fn export(path: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(path)?;
    let mut frames = csv::Writer::from_path(path.join("frames.csv"))?;
    let mut totals = csv::Writer::from_path(path.join("summary.csv"))?;
    frames.write_record(
        "trace,hz,fps,mode,t_s,true_x,true_y,x,y,step,delay_ms,error_px,scored".split(','),
    )?;
    totals.write_record("trace,hz,fps,mode,still_pct,cv,delay_ms,mean_error_px,end_error_px,stop_overshoot_px,engine_us".split(','))?;
    for (k, name) in PATHS.iter().enumerate() {
        for hz in [125, 250, 500, 1000] {
            for fps in [60, 120, 144, 165, 180, 240, 360, 480] {
                for (mode, r) in NAMES.iter().zip(run(k, hz, fps, Some(&mut frames))?) {
                    totals.serialize((
                        name,
                        hz,
                        fps,
                        mode,
                        r.still,
                        r.cv,
                        r.delay,
                        r.error,
                        r.final_error,
                        (k == 5).then_some(r.overshoot),
                        r.us,
                    ))?;
                }
            }
        }
    }
    frames.flush()?;
    totals.flush()?;
    Ok(())
}

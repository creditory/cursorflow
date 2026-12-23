use glam::DVec2;
use std::{collections::VecDeque, time::Duration as D};
#[derive(Clone, Copy, Default, Debug)]
pub struct MouseSample {
    pub timestamp: D,
    pub position: DVec2,
}
pub trait MotionAlgorithm {
    fn push_sample(&mut self, sample: MouseSample);
    fn position_at(&self, time: D) -> DVec2;
    fn reset(&mut self);
}
#[derive(Clone, Copy, Default)]
pub enum Mode {
    Baseline,
    #[default]
    Precision,
    Predictive,
}
#[derive(Clone, Copy, Default)]
pub struct Estimate {
    pub pos: DVec2,
    pub time: D,
}
#[derive(Default)]
pub struct Engine {
    pub mode: Mode,
    pub manual_ms: Option<f64>,
    pub prediction_ms: Option<f64>,
    history: VecDeque<MouseSample>,
    intervals: VecDeque<f64>,
    median: f64,
    pub prediction_error: Option<f64>,
    pending: Option<Estimate>,
}
impl Engine {
    pub fn poll_hz(&self) -> f64 {
        if self.intervals.is_empty() {
            0.
        } else {
            1000. * self.intervals.len() as f64 / self.intervals.iter().sum::<f64>()
        }
    }
    pub fn period(&self) -> f64 {
        if self.median == 0. { 8. } else { self.median }
    }
    pub fn delay(&self) -> f64 {
        self.manual_ms
            .map_or(self.period().clamp(1., 16.), |v| v.clamp(0., 24.))
    }
    pub fn jitter(&self) -> [f64; 3] {
        let mut a: Vec<_> = self.intervals.iter().copied().collect();
        a.sort_unstable_by(f64::total_cmp);
        [5, 50, 95].map(|i| a.get(a.len() * i / 100).copied().unwrap_or_default())
    }
    pub fn frame(&mut self, t: D) -> [Estimate; 3] {
        let results =
            [Mode::Baseline, Mode::Precision, Mode::Predictive].map(|m| self.evaluate(m, t));
        if self
            .history
            .back()
            .is_some_and(|s| results[2].time > s.timestamp)
        {
            self.pending = Some(results[2]);
        }
        results
    }
    fn evaluate(&self, m: Mode, t: D) -> Estimate {
        let Some(&s) = self.history.back() else {
            return Estimate::default();
        };
        let hold = Estimate {
            pos: s.position,
            time: s.timestamp,
        };
        match m {
            Mode::Baseline => hold,
            Mode::Precision => {
                let target = t.saturating_sub(D::from_secs_f64(self.delay() / 1000.));
                if target >= s.timestamp {
                    return hold;
                }
                let i = self.history.partition_point(|x| x.timestamp <= target);
                let b = self.history[i];
                if i == 0 {
                    return Estimate {
                        pos: b.position,
                        time: b.timestamp,
                    };
                }
                let a = self.history[i - 1];
                let u = (target - a.timestamp).as_secs_f64()
                    / (b.timestamp - a.timestamp).as_secs_f64();
                Estimate {
                    pos: a
                        .position
                        .lerp(b.position, u.clamp(0., 1.))
                        .clamp(a.position.min(b.position), a.position.max(b.position)),
                    time: target,
                }
            }
            Mode::Predictive => {
                let age = t.saturating_sub(s.timestamp).as_secs_f64() * 1000.;
                let n = self.history.len();
                if n < 2 || age > self.period() + 4. {
                    return hold;
                }
                let a = self.history[n - 2];
                let delta = s.position - a.position;
                if n >= 3 && delta.dot(a.position - self.history[n - 3].position) < 0. {
                    return hold;
                }
                let v = delta / (s.timestamp - a.timestamp).as_secs_f64();
                let dt = (age.min(self.prediction_ms.unwrap_or(4.).clamp(0., 4.)) / 1000.)
                    .min(8. / v.length());
                Estimate {
                    pos: s.position + v * dt,
                    time: s.timestamp + D::from_secs_f64(dt),
                }
            }
        }
    }
}
impl MotionAlgorithm for Engine {
    fn position_at(&self, t: D) -> DVec2 {
        self.evaluate(self.mode, t).pos
    }
    fn reset(&mut self) {
        self.history.clear();
        self.intervals.clear();
        self.median = 0.;
        self.pending = None;
        self.prediction_error = None;
    }
    fn push_sample(&mut self, s: MouseSample) {
        if let Some(&p) = self.history.back() {
            let gap = s.timestamp.saturating_sub(p.timestamp);
            if gap.is_zero() || gap > D::from_millis(100) {
                self.reset()
            } else {
                if let Some(e) = self.pending.take() {
                    let u = e.time.saturating_sub(p.timestamp).as_secs_f64() / gap.as_secs_f64();
                    self.prediction_error =
                        Some(e.pos.distance(p.position.lerp(s.position, u.min(1.))));
                }
                if p.position != s.position && gap <= D::from_millis(32) {
                    if self.intervals.len() == 128 {
                        self.intervals.pop_front();
                    }
                    self.intervals.push_back(gap.as_secs_f64() * 1000.);
                    let mut a = [0.; 128];
                    let n = self.intervals.len();
                    a[..n].copy_from_slice(self.intervals.make_contiguous());
                    a[..n].sort_unstable_by(f64::total_cmp);
                    self.median = (a[n / 2] + a[(n - 1) / 2]) / 2.;
                }
            }
        }
        if self.history.len() == 4096 {
            self.history.pop_front();
        }
        self.history.push_back(s);
    }
}

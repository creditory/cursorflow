use cursorflow::{metrics::run, motion::*};
use glam::DVec2;
use std::time::Duration as D;
fn sample(ms: u64, x: f64) -> MouseSample {
    MouseSample {
        timestamp: D::from_millis(ms),
        position: DVec2::X * x,
    }
}
#[test]
fn acceptance() {
    let r = run(1, 125, 240, None).unwrap()[1];
    println!("{r:?}");
    assert!(r.still == 0. && r.cv < 0.05 && (r.delay - 8.).abs() < 1e-6);
    let stop = run(5, 125, 240, None).unwrap()[1];
    assert!(stop.overshoot == 0. && stop.final_error < 0.01);
}
#[test]
fn bounds() {
    let mut e = Engine::default();
    e.push_sample(sample(0, 0.));
    e.push_sample(sample(8, 80.));
    assert_eq!(
        e.frame(D::from_millis(12)).map(|a| a.pos.x),
        [80., 40., 88.]
    );
    assert_eq!(e.frame(D::from_millis(21))[2].pos.x, 80.);
    e.push_sample(sample(16, 60.));
    assert_eq!(e.frame(D::from_millis(19))[2].pos.x, 60.);
    assert!(e.prediction_error.is_some());
    e.push_sample(sample(300, 6.));
    assert_eq!(e.position_at(D::from_millis(300)).x, 6.);
    e.reset();
    assert_eq!(e.position_at(D::ZERO), DVec2::ZERO);
}
#[test]
fn median() {
    let mut e = Engine::default();
    for i in 0..130 {
        e.push_sample(sample(i * 2, i as f64));
    }
    e.push_sample(sample(280, 130.));
    assert_eq!(e.delay(), 2.);
    e.manual_ms = Some(30.);
    assert_eq!(e.delay(), 24.);
}
#[test]
fn duplicate_and_backward_timestamps_restart_history() {
    let mut e = Engine::default();
    for (ms, x) in [(10, 10.), (10, 4.), (1, 0.)] {
        e.push_sample(sample(ms, x));
        assert_eq!(e.frame(D::from_millis(ms + 2)).map(|v| v.pos.x), [x; 3]);
    }
}
#[test]
fn precision_holds_during_loss_and_interpolates_in_two_dimensions() {
    let mut e = Engine::default();
    e.manual_ms = Some(8.);
    e.push_sample(sample(0, 0.));
    let mut s = sample(12, 12.);
    s.position.y = -6.;
    e.push_sample(s);
    assert_eq!(e.position_at(D::from_millis(14)), DVec2::new(6., -3.));
    assert_eq!(e.position_at(D::from_secs(1)), s.position);
    e.manual_ms = Some(0.);
    assert_eq!(e.position_at(s.timestamp), s.position);
}
#[test]
fn full_matrix_is_finite() {
    for k in 0..cursorflow::metrics::PATHS.len() {
        for hz in [125, 250, 500, 1000] {
            for fps in [60, 120, 144, 165, 180, 240, 360, 480] {
                let rows = run(k, hz, fps, None).unwrap();
                for r in rows {
                    assert!(
                        [r.still, r.delay, r.cv, r.error, r.final_error, r.overshoot]
                            .into_iter()
                            .all(f64::is_finite)
                    );
                }
                if k == 5 {
                    assert_eq!(rows[1].final_error, 0.);
                    assert_eq!(rows[1].overshoot, 0.);
                }
            }
        }
    }
}

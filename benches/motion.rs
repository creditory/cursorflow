use criterion::{Criterion, criterion_group, criterion_main};
use cursorflow::motion::*;
use std::time::Duration;
fn bench(c: &mut Criterion) {
    let mut e = Engine::default();
    let mut s = MouseSample::default();
    c.bench_function("report and three modes", |b| {
        b.iter(|| {
            s.timestamp += Duration::from_millis(8);
            s.position.x += 4.;
            e.push_sample(s);
            e.frame(s.timestamp + Duration::from_millis(2))
        })
    });
}
criterion_group!(benches, bench);
criterion_main!(benches);

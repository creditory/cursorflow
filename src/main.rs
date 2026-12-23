mod app;
mod config;
mod display;
mod gpu_usage;
mod input;
mod renderer;
mod ui;
fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().with_ansi(false).init();
    match std::env::args().nth(1).as_deref() {
        Some("--benchmark") => cursorflow::metrics::export(std::path::Path::new("results")),
        arg => app::run(arg == Some("--cadence")),
    }
}

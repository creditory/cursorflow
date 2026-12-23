use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub auto: bool,
    pub sync: bool,
    pub trails: bool,
    pub delay: f64,
    pub prediction: f64,
    pub sensitivity: f64,
    pub view: usize,
    pub selected: usize,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            auto: true,
            sync: true,
            trails: true,
            delay: 8.,
            prediction: 4.,
            sensitivity: 1.,
            view: 0,
            selected: 1,
        }
    }
}
pub enum Job {
    Save(Config),
    Run,
    Quit,
}
type Worker = (
    Config,
    std::sync::mpsc::Sender<Job>,
    std::sync::mpsc::Receiver<String>,
    std::thread::JoinHandle<()>,
);
pub fn worker() -> anyhow::Result<Worker> {
    let dir = std::path::PathBuf::from(std::env::var("LOCALAPPDATA")?).join("CursorFlow");
    let (tx, rx) = std::sync::mpsc::channel();
    let (status, recv) = std::sync::mpsc::channel();
    let (init, loaded) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("settings.toml");
        let mut config: Config = std::fs::read_to_string(&file)
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default();
        config.view = config.view.min(2);
        if !config.delay.is_finite()
            || !config.prediction.is_finite()
            || !config.sensitivity.is_finite()
        {
            config = Config::default();
        }
        config.sensitivity = config.sensitivity.clamp(0.1, 4.);
        config.selected = config.selected.min(2);
        let _ = init.send(config);
        let gpu = crate::gpu_usage::Query::open();
        loop {
            let job = match rx.recv_timeout(std::time::Duration::from_secs(1)) {
                Ok(job) => job,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if let Some(q) = &gpu {
                        q.sample();
                    }
                    continue;
                }
                Err(_) => break,
            };
            match job {
                Job::Save(c) => {
                    if let Err(e) = std::fs::write(&file, toml::to_string(&c).unwrap()) {
                        tracing::error!("{e}")
                    }
                }
                Job::Run => {
                    let dest = dir.join("results").join(
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap()
                            .as_millis()
                            .to_string(),
                    );
                    let _ = status.send(match cursorflow::metrics::export(&dest) {
                        Ok(()) => format!("Saved {}", dest.display()),
                        Err(e) => format!("Export failed: {e}"),
                    });
                }
                Job::Quit => break,
            }
        }
    });
    Ok((loaded.recv()?, tx, recv, thread))
}

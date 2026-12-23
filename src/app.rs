use crate::{
    config::{self, Job},
    display, input,
    renderer::Renderer,
    ui::Lab,
};
use anyhow::Result;
use cursorflow::motion::*;
use glam::DVec2;
use std::{cell::Cell, sync::atomic::Ordering, time::Duration as D};
use windows::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::w,
};
thread_local! {
static AREA:Cell<egui::Rect>=const{Cell::new(egui::Rect::NOTHING)};
static RECHECK:Cell<bool>=const{Cell::new(true)};
static RELEASE:Cell<bool>=const{Cell::new(false)};
static RESET:Cell<bool>=const{Cell::new(false)};
}
fn cursor(hwnd: HWND) {
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let inside = WindowFromPoint(p) == hwnd
            && GetForegroundWindow() == hwnd
            && !RELEASE.get()
            && windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut p).as_bool()
            && AREA.get().contains(egui::pos2(p.x as _, p.y as _));
        SetCursor(if inside {
            HCURSOR::default()
        } else {
            LoadCursorW(None, IDC_ARROW).unwrap_or_default()
        });
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_DESTROY => {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            WM_KILLFOCUS => {
                RESET.set(true);
                SetCursor(LoadCursorW(None, IDC_ARROW).unwrap_or_default());
            }
            WM_MOVE | WM_DISPLAYCHANGE | WM_DPICHANGED => RECHECK.set(true),
            WM_SETCURSOR if lp.0 & 65535 == HTCLIENT as isize => {
                cursor(hwnd);
                return LRESULT(1);
            }
            WM_GETMINMAXINFO => {
                (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 940, y: 650 };
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}
fn window() -> Result<HWND> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None)?;
        let class = w!("CursorFlow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        anyhow::ensure!(RegisterClassW(&wc) != 0, "Window class registration failed");
        Ok(CreateWindowExW(
            Default::default(),
            class,
            w!("CursorFlow  •  Motion laboratory"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1140,
            800,
            None,
            None,
            instance,
            None,
        )?)
    }
}
#[derive(Default)]
struct Timing {
    last: D,
    start: D,
    frames: Vec<f64>,
    cpu: f64,
    presents: u32,
    refresh: u32,
}
impl Timing {
    fn update(&mut self, t: D, l: &mut Lab, g: &Renderer) {
        if self.last != D::ZERO {
            self.frames.push((t - self.last).as_secs_f64() * 1000.);
        }
        self.last = t;
        let dt = (t - self.start).as_secs_f64();
        if dt < 1. {
            return;
        }
        let (cpu, mem) = display::usage();
        let n = self.frames.len();
        if n > 0 {
            self.frames.sort_unstable_by(f64::total_cmp);
            let [a, b, c] = [50, 95, 99].map(|p| self.frames[n * p / 100]);
            l.timing = format!(
                "{:.1} FPS    Frame P50 / 95 / 99   {a:.2} / {b:.2} / {c:.2} ms",
                n as f64 / dt
            );
            l.resources = format!(
                "CPU {:.1}%    RAM {mem} MiB    GPU {}",
                100. * (cpu - self.cpu) / dt,
                crate::gpu_usage::label()
            );
            let mut s = Default::default();
            if unsafe { g.swap.GetFrameStatistics(&mut s) }.is_ok() {
                if self.refresh != 0 {
                    tracing::info!(
                        "{} | {} | DXGI presents {} refreshes {} sync QPC {}",
                        l.timing,
                        l.resources,
                        s.PresentCount.wrapping_sub(self.presents),
                        s.PresentRefreshCount.wrapping_sub(self.refresh),
                        s.SyncQPCTime
                    );
                }
                self.presents = s.PresentCount;
                self.refresh = s.PresentRefreshCount;
            } else {
                tracing::info!(
                    "{} | {} | DXGI statistics unavailable",
                    l.timing,
                    l.resources
                );
            }
        }
        self.start = t;
        self.cpu = cpu;
        self.frames.clear();
    }
}
fn preview(stop: bool, b: DVec2, t: f64) -> DVec2 {
    if stop {
        let phase = t % 3.;
        let x = if phase < 1.5 {
            phase.min(1.)
        } else {
            1. - (phase - 1.5).min(1.)
        };
        DVec2::X * b.x * 0.85 * (2. * x - 1.)
    } else {
        b * DVec2::new((t * 1.6).sin(), (t * 1.6).cos()) * 0.85
    }
}
pub fn run(test: bool) -> Result<()> {
    unsafe {
        let hwnd = window()?;
        let mut gpu = Renderer::new(hwnd)?;
        let feed = input::start()?;
        let (mut cfg, jobs, results, worker) = config::worker()?;
        if test {
            cfg.sync = true;
        }
        let mut l = Lab {
            cadence: test,
            cfg,
            device: "Move mouse".into(),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        let mut e = Engine::default();
        let mut timing = Timing::default();
        let mut saved = cfg;
        let mut full = None;
        let mut id = 0;
        let mut position = DVec2::ZERO;
        let mut previous = None;
        let mut start = input::now();
        let mut tick = 0u64;
        let mut last_move = D::ZERO;
        let mut count = 0usize;
        let mut since = None;
        let mut ready = false;
        let mut next_frame = D::ZERO;
        'main: loop {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                match msg.message {
                    WM_QUIT => break 'main,
                    WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
                        let pos = egui::pos2(
                            msg.lParam.0 as i16 as f32,
                            (msg.lParam.0 >> 16) as i16 as f32,
                        ) / l.scale.max(1.);
                        raw.events.push(egui::Event::PointerMoved(pos));
                        if msg.message != WM_MOUSEMOVE {
                            let down = msg.message == WM_LBUTTONDOWN;
                            if down && l.canvas.0.contains(pos) {
                                RELEASE.set(false);
                                cursor(hwnd);
                            }
                            raw.events.push(egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed: down,
                                modifiers: Default::default(),
                            });
                        }
                    }
                    WM_KEYDOWN if msg.lParam.0 & (1 << 30) == 0 => match msg.wParam.0 {
                        49..=51 => {
                            l.cfg.selected = msg.wParam.0 - 49;
                            l.cfg.view = 2;
                        }
                        32 => l.paused = !l.paused,
                        84 => l.cfg.trails = !l.cfg.trails,
                        86 if !test => l.cfg.sync = !l.cfg.sync,
                        66 => l.run = true,
                        122 => display::fullscreen(hwnd, &mut full)?,
                        27 if full.is_some() => display::fullscreen(hwnd, &mut full)?,
                        27 => {
                            RELEASE.set(true);
                            cursor(hwnd);
                        }
                        _ => {}
                    },
                    _ => {}
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if !ready {
                let wait = MsgWaitForMultipleObjectsEx(
                    Some(&[gpu.wait]),
                    1000,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                );
                if wait == WAIT_FAILED {
                    return Err(windows::core::Error::from_win32().into());
                }
                ready = wait == WAIT_OBJECT_0;
                continue;
            }
            let focus = GetForegroundWindow() == hwnd;
            if !focus {
                if let Some(begin) = since.take() {
                    tracing::info!(
                        "Interrupted after {:.3}s and {} frames",
                        input::now().saturating_sub(begin).as_secs_f64(),
                        count
                    );
                    if test {
                        break;
                    }
                }
                since = None;
                count = 0;
            }
            if IsIconic(hwnd).as_bool() {
                std::thread::sleep(D::from_millis(40));
                continue;
            }
            ready = false;
            let mut rect = RECT::default();
            GetClientRect(hwnd, &mut rect)?;
            let size = [rect.right as u32, rect.bottom as u32];
            if RECHECK.replace(false) {
                let new_hz = display::refresh(&gpu.swap)?;
                if new_hz != l.hz {
                    since = None;
                    count = 0;
                }
                l.hz = new_hz;
            }
            l.scale = (GetDpiForWindow(hwnd) as f32 / 96.).clamp(
                1.,
                (rect.right as f32 / 910.)
                    .min(rect.bottom as f32 / 610.)
                    .max(1.),
            );
            if focus && l.cfg.sync {
                let step = D::from_secs_f64(1. / l.hz);
                let clock = input::now();
                if clock > next_frame + step {
                    next_frame = clock;
                }
                std::thread::sleep(next_frame.saturating_sub(clock));
                next_frame += step;
            } else {
                next_frame = D::ZERO;
            }
            let screen = egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(rect.right as _, rect.bottom as _) / l.scale,
            );
            raw.viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(l.scale);
            raw.screen_rect = Some(screen);
            raw.focused = focus;
            let now = input::now();
            raw.time = Some(now.as_secs_f64());
            let drops = feed.drops.load(Ordering::Acquire);
            let state = (
                l.synthetic,
                l.stop,
                l.paused,
                focus,
                l.cfg.view,
                size,
                l.cfg.auto,
                l.cfg.delay,
                l.cfg.prediction,
                l.cfg.sensitivity,
            );
            if RESET.replace(false) || previous != Some(state) || drops != l.drops {
                previous = Some(state);
                l.drops = drops;
                e.reset();
                l.stats = Default::default();
                l.trails = Default::default();
                tick = 0;
                l.beyond = [0.; 3];
                l.errors = [0.; 3];
                l.age = [0.; 3];
                start = now;
                last_move = D::ZERO;
                while feed.queue.pop().is_some() {}
                if !l.paused {
                    position = DVec2::ZERO;
                    l.point = Default::default();
                }
            }
            let bounds = l.bounds();
            e.manual_ms = (!l.cfg.auto).then_some(l.cfg.delay);
            e.prediction_ms = Some(l.cfg.prediction);
            while let Some(p) = feed.queue.pop() {
                if !focus || l.synthetic || l.paused {
                    continue;
                }
                if p.id != id || p.delta == DVec2::ZERO {
                    l.point = Default::default();
                    last_move = D::ZERO;
                    e.reset();
                    id = p.id;
                    l.device = if id == 0 {
                        "Move mouse".into()
                    } else {
                        input::name(id)
                    };
                    l.stats = Default::default();
                    l.trails = Default::default();
                    if p.delta == DVec2::ZERO {
                        continue;
                    }
                }
                position = (position + p.delta * l.cfg.sensitivity).clamp(-bounds, bounds);
                e.push_sample(MouseSample {
                    position,
                    timestamp: p.at,
                });
                last_move = p.at;
            }
            let now = input::now();
            if !l.paused && focus {
                if l.synthetic {
                    while start + D::from_millis(tick * 8) <= now {
                        let timestamp = start + D::from_millis(tick * 8);
                        let a = tick as f64 * 0.008;
                        position = preview(l.stop, bounds, a);
                        e.push_sample(MouseSample {
                            position,
                            timestamp,
                        });
                        tick += 1;
                        last_move = timestamp;
                    }
                }
                l.active = now.saturating_sub(last_move) < D::from_millis(32);
                l.poll = if l.active { e.poll_hz() } else { 0. };
                if last_move != D::ZERO {
                    let pts = e.frame(now);
                    l.age = pts.map(|x| {
                        if l.active {
                            now.saturating_sub(x.time).as_secs_f64() * 1000.
                        } else {
                            0.
                        }
                    });
                    for (i, p) in pts.iter().enumerate() {
                        if l.synthetic {
                            let truth = preview(l.stop, bounds, (now - start).as_secs_f64());
                            l.errors[i] = p.pos.distance(truth);
                            l.beyond[i] = l.beyond[i].max(p.pos.x.abs() - bounds.x * 0.85);
                        }
                        if l.active
                            && l.point[i].time != D::ZERO
                            && now.saturating_sub(l.point[0].time) < D::from_millis(100)
                        {
                            l.stats[i].add(l.point[i].pos.distance(p.pos));
                        }
                        if l.trails[i].len() == 30 {
                            l.trails[i].pop_front();
                        }
                        l.trails[i].push_back(p.pos);
                    }
                    l.point = pts;
                }
            }
            if let Ok(s) = results.try_recv() {
                l.status = s;
                l.busy = false;
            }
            let output = ctx.run(raw.take(), |ctx| l.show(ctx, &e));
            AREA.set(l.canvas.0 * l.scale);
            if focus && !RELEASE.get() {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                if WindowFromPoint(pt) == hwnd
                    && windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt).as_bool()
                    && screen.contains(egui::pos2(pt.x as _, pt.y as _) / l.scale)
                {
                    cursor(hwnd);
                }
            }
            if !test && l.cfg != saved {
                saved = l.cfg;
                jobs.send(Job::Save(saved))?;
            }
            if l.run && !l.busy {
                l.busy = true;
                l.status = "Running full synthetic suite…".into();
                jobs.send(Job::Run)?;
            }
            l.run = false;
            gpu.draw(size, &ctx, output, l.cfg.sync)?;
            let t = input::now();
            timing.update(t, &mut l, &gpu);
            if focus && test {
                let dt = (t - *since.get_or_insert(t)).as_secs_f64();
                if dt >= 60. {
                    let expected = (dt * l.hz).round() as usize;
                    tracing::info!(
                        "Foreground {:.3}s: {} submitted, {} target, {} missed (net), {:.2}%",
                        dt,
                        count,
                        expected,
                        expected.saturating_sub(count),
                        100. * count as f64 / expected as f64
                    );
                    break;
                }
                count += 1;
            }
            if !focus {
                std::thread::sleep(D::from_millis(30));
            }
        }
        jobs.send(Job::Quit)?;
        let _ = worker.join();
        Ok(())
    }
}

use crossbeam_queue::ArrayQueue;
use glam::DVec2;
use std::{
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Performance::*},
        UI::{Input::*, WindowsAndMessaging::*},
    },
    core::w,
};
pub fn now() -> Duration {
    unsafe {
        static F: OnceLock<i64> = OnceLock::new();
        let hz = *F.get_or_init(|| {
            let mut v = 0;
            QueryPerformanceFrequency(&mut v).unwrap();
            v
        });
        let mut n = 0;
        QueryPerformanceCounter(&mut n).unwrap();
        Duration::from_secs_f64(n as f64 / hz as f64)
    }
}
pub struct Packet {
    pub at: Duration,
    pub id: usize,
    pub delta: DVec2,
}
pub struct Feed {
    pub queue: ArrayQueue<Packet>,
    pub drops: AtomicU64,
}
pub fn name(id: usize) -> String {
    unsafe {
        let mut data = [0u16; 512];
        let mut len = 512;
        let n = GetRawInputDeviceInfoW(
            HANDLE(id as _),
            RIDI_DEVICENAME,
            Some(data.as_mut_ptr().cast()),
            &mut len,
        );
        if n >= 512 {
            return "Unknown mouse".into();
        }
        let path = String::from_utf16_lossy(&data[..n as usize]);

        path.split('#')
            .nth(1)
            .unwrap_or("Mouse")
            .split('&')
            .take(2)
            .collect::<Vec<_>>()
            .join(" ")
    }
}
fn list_mice() {
    unsafe {
        let mut count = 0;
        let size = size_of::<RAWINPUTDEVICELIST>() as u32;
        if GetRawInputDeviceList(None, &mut count, size) != 0 {
            return;
        }
        let mut devices = vec![RAWINPUTDEVICELIST::default(); count as usize];
        let read = GetRawInputDeviceList(Some(devices.as_mut_ptr()), &mut count, size);
        if read == u32::MAX {
            return;
        }
        for d in devices
            .iter()
            .take(read as usize)
            .filter(|d| d.dwType == RIM_TYPEMOUSE)
        {
            tracing::info!("Mouse {}", name(d.hDevice.0 as usize));
        }
    }
}
pub fn start() -> anyhow::Result<Arc<Feed>> {
    let feed = Arc::new(Feed {
        queue: ArrayQueue::new(4096),
        drops: AtomicU64::new(0),
    });
    let f = feed.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let setup = || -> windows::core::Result<HWND> {
            let hwnd = CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                None,
                Default::default(),
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                None,
                GetModuleHandleW(None)?,
                None,
            )?;
            RegisterRawInputDevices(
                &[RAWINPUTDEVICE {
                    usUsagePage: 1,
                    usUsage: 2,
                    dwFlags: RIDEV_DEVNOTIFY,
                    hwndTarget: hwnd,
                }],
                size_of::<RAWINPUTDEVICE>() as _,
            )?;
            Ok(hwnd)
        };
        let result = setup();
        let ready = result.is_ok();
        let _ = tx.send(result.map(|_| ()));
        if !ready {
            return;
        }
        list_mice();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_INPUT || msg.message == WM_INPUT_DEVICE_CHANGE {
                let at = now();
                let mut raw = RAWINPUT::default();
                let mut len = size_of::<RAWINPUT>() as u32;
                let packet = if msg.message == WM_INPUT_DEVICE_CHANGE {
                    Some(Packet {
                        at,
                        id: 0,
                        delta: DVec2::ZERO,
                    })
                } else if GetRawInputData(
                    HRAWINPUT(msg.lParam.0 as _),
                    RID_INPUT,
                    Some((&mut raw as *mut RAWINPUT).cast()),
                    &mut len,
                    size_of::<RAWINPUTHEADER>() as _,
                ) != u32::MAX
                    && raw.header.dwType == RIM_TYPEMOUSE.0
                {
                    let m = raw.data.mouse;
                    let delta = DVec2::new(m.lLastX as _, m.lLastY as _);
                    (delta != DVec2::ZERO && m.usFlags.0 & 1 == 0).then_some(Packet {
                        at,
                        id: raw.header.hDevice.0 as usize,
                        delta,
                    })
                } else {
                    None
                };
                if let Some(p) = packet
                    && f.queue.push(p).is_err()
                {
                    f.drops.fetch_add(1, Ordering::Release);
                }
            }
            DispatchMessageW(&msg);
        }
    });
    rx.recv()??;
    Ok(feed)
}

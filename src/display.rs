use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dxgi::IDXGISwapChain2, Gdi::*},
        System::{ProcessStatus::*, SystemInformation::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    core::PCWSTR,
};
pub fn refresh(s: &IDXGISwapChain2) -> anyhow::Result<f64> {
    unsafe {
        let output = s.GetContainingOutput()?.GetDesc()?;
        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as _,
            ..Default::default()
        };
        EnumDisplaySettingsW(
            PCWSTR(output.DeviceName.as_ptr()),
            ENUM_CURRENT_SETTINGS,
            &mut mode,
        )
        .ok()?;
        let hz = precise_rate(output.DeviceName).unwrap_or(mode.dmDisplayFrequency as f64);
        tracing::info!(
            "Display {} {} Hz",
            String::from_utf16_lossy(&output.DeviceName).trim_end_matches('\0'),
            hz
        );
        Ok(if hz > 1. { hz } else { 60. })
    }
}
fn precise_rate(device: [u16; 32]) -> Option<f64> {
    unsafe {
        use windows::Win32::Devices::Display::*;
        let flags = QDC_ONLY_ACTIVE_PATHS;
        let (mut n, mut m) = (0, 0);
        GetDisplayConfigBufferSizes(flags, &mut n, &mut m)
            .ok()
            .ok()?;
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); n as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); m as usize];
        QueryDisplayConfig(
            flags,
            &mut n,
            paths.as_mut_ptr(),
            &mut m,
            modes.as_mut_ptr(),
            None,
        )
        .ok()
        .ok()?;
        for p in paths.iter().take(n as usize) {
            let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as _,
                    adapterId: p.sourceInfo.adapterId,
                    id: p.sourceInfo.id,
                },
                ..Default::default()
            };
            let rate = p.targetInfo.refreshRate;
            if DisplayConfigGetDeviceInfo(&mut name.header) == 0
                && name.viewGdiDeviceName == device
                && rate.Denominator > 0
                && rate.Numerator > 0
            {
                return Some(rate.Numerator as f64 / rate.Denominator as f64);
            }
        }
        None
    }
}
pub fn fullscreen(hwnd: HWND, old: &mut Option<RECT>) -> anyhow::Result<()> {
    unsafe {
        let (rect, style) = if let Some(r) = old.take() {
            (r, WS_OVERLAPPEDWINDOW)
        } else {
            let mut r = RECT::default();
            GetWindowRect(hwnd, &mut r)?;
            *old = Some(r);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as _,
                ..Default::default()
            };
            GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info).ok()?;
            (info.rcMonitor, WS_POPUP)
        };
        SetWindowLongW(hwnd, GWL_STYLE, (style | WS_VISIBLE).0 as _);
        SetWindowPos(
            hwnd,
            None,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            SWP_FRAMECHANGED | SWP_NOZORDER,
        )?;
        Ok(())
    }
}
pub fn usage() -> (f64, usize) {
    unsafe {
        let p = GetCurrentProcess();
        let mut mem = PROCESS_MEMORY_COUNTERS::default();
        let _ = GetProcessMemoryInfo(p, &mut mem, size_of::<PROCESS_MEMORY_COUNTERS>() as _);
        let [mut a, mut b, mut k, mut u] = [FILETIME::default(); 4];
        let _ = GetProcessTimes(p, &mut a, &mut b, &mut k, &mut u);
        let mut sys = SYSTEM_INFO::default();
        GetSystemInfo(&mut sys);
        let seconds =
            |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 * 1e-7;
        (
            (seconds(k) + seconds(u)) / sys.dwNumberOfProcessors as f64,
            mem.WorkingSetSize / 1048576,
        )
    }
}

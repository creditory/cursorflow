use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use windows::{Win32::System::Performance::*, core::w};
static TENTHS: AtomicU32 = AtomicU32::new(u32::MAX);
pub fn label() -> String {
    match TENTHS.load(Relaxed) {
        u32::MAX => "n/a".into(),
        n => format!("{:.1}%", n as f32 / 10.),
    }
}
pub struct Query {
    handle: isize,
    counter: isize,
    prefix: String,
}
impl Drop for Query {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.handle);
        }
    }
}
impl Query {
    pub fn open() -> Option<Self> {
        unsafe {
            let mut handle = 0;
            if PdhOpenQueryW(None, 0, &mut handle) != 0 {
                return None;
            }
            let mut q = Self {
                handle,
                counter: 0,
                prefix: format!("pid_{}_", std::process::id()),
            };
            if PdhAddEnglishCounterW(
                handle,
                w!("\\GPU Engine(*)\\Utilization Percentage"),
                0,
                &mut q.counter,
            ) != 0
            {
                return None;
            }
            PdhCollectQueryData(handle);
            Some(q)
        }
    }
    pub fn sample(&self) {
        TENTHS.store(
            self.read().map_or(u32::MAX, |v| (v * 10.).round() as u32),
            Relaxed,
        );
    }
    fn read(&self) -> Option<f64> {
        unsafe {
            if PdhCollectQueryData(self.handle) != 0 {
                return None;
            }
            let (mut bytes, mut count) = (0, 0);
            PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                None,
            );
            if bytes == 0 {
                return None;
            }
            let mut buf = vec![
                PDH_FMT_COUNTERVALUE_ITEM_W::default();
                (bytes as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>())
            ];
            if PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                Some(buf.as_mut_ptr()),
            ) != 0
            {
                return None;
            }
            buf.iter()
                .take(count as usize)
                .filter(|v| {
                    v.FmtValue.CStatus <= 1
                        && !v.szName.is_null()
                        && v.szName
                            .to_string()
                            .is_ok_and(|s| s.starts_with(&self.prefix))
                })
                .map(|v| v.FmtValue.Anonymous.doubleValue)
                .reduce(f64::max)
        }
    }
}

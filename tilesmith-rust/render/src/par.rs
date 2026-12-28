//! Spreading CPU drawing over the processor's cores (std threads, no thread pool)

/// how many threads to use for drawing
pub fn threads() -> usize {
    use std::sync::OnceLock;
    static N: OnceLock<usize> = OnceLock::new();
    let n = *N.get_or_init(|| {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .clamp(1, 16)
    });
    CAP.with(|c| c.get()).min(n)
}

thread_local! {
    /// at most this many threads for drawing started on this thread (1 for work done beside the frames)
    static CAP: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
}

/// drawing started on this thread stays on it (a set-up made while frames go on being drawn)
pub fn one_thread() {
    CAP.with(|c| c.set(1));
}

/// what drawing reads from the thread it runs on (video export clocks, the ink lines' time, the layers drawn), taken
/// from the calling thread and set on each drawing thread
#[derive(Clone, Copy)]
pub(crate) struct Tls(Option<Option<f64>>, Option<f64>, f64, u8, usize);

impl Tls {
    pub(crate) fn get() -> Tls {
        Tls(
            crate::build::get_time(),
            crate::dvd::loop_time(),
            crate::hd::time(),
            crate::overlay::LYR.with(|l| l.get()),
            crate::overlay::LIT.with(|l| l.get()),
        )
    }
    pub(crate) fn set(self) {
        crate::build::set_time(self.0);
        crate::dvd::set_loop_time(self.1);
        crate::hd::set_time_raw(self.2);
        crate::overlay::LYR.with(|l| l.set(self.3));
        crate::overlay::LIT.with(|l| l.set(self.4));
    }
}

/// runs f(first row, rows) over bands of rows of `data` (rows of `stride` bytes) on up to `n` threads
pub fn rows<F: Fn(usize, &mut [u8]) + Sync>(data: &mut [u8], stride: usize, n: usize, f: F) {
    if stride == 0 || data.is_empty() {
        return;
    }
    let h = data.len() / stride;
    let n = n.clamp(1, h.max(1));
    // small jobs are not worth a thread
    if n == 1 || data.len() < 256 * 1024 {
        f(0, data);
        return;
    }
    let band = h.div_ceil(n);
    let tls = Tls::get();
    std::thread::scope(|sc| {
        let f = &f;
        let mut rest = data;
        let mut y = 0;
        let mut first = None;
        while !rest.is_empty() {
            let take = (band * stride).min(rest.len());
            let (a, b) = rest.split_at_mut(take);
            rest = b;
            let y0 = y;
            y += band;
            if first.is_none() {
                first = Some((y0, a));
            } else {
                sc.spawn(move || {
                    tls.set();
                    f(y0, a)
                });
            }
        }
        if let Some((y0, a)) = first {
            f(y0, a);
        }
    });
}

/// f(i) for i in 0..n on up to `nt` threads, results in order
pub fn map<T: Send, F: Fn(usize) -> T + Sync>(n: usize, nt: usize, f: F) -> Vec<T> {
    let nt = nt.clamp(1, n.max(1));
    if nt <= 1 {
        return (0..n).map(&f).collect();
    }
    use std::sync::atomic::{AtomicUsize, Ordering};
    let next = AtomicUsize::new(0);
    let tls = Tls::get();
    let mut out: Vec<(usize, T)> = std::thread::scope(|sc| {
        let work = || {
            let mut v = vec![];
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break v;
                }
                v.push((i, f(i)));
            }
        };
        let hs: Vec<_> = (1..nt)
            .map(|_| {
                sc.spawn(move || {
                    tls.set();
                    work()
                })
            })
            .collect();
        let mut v = work();
        for h in hs {
            v.extend(h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)));
        }
        v
    });
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}

/// this thread gives way to the others (a set-up made while frames go on being drawn)
pub fn low_priority() {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        extern "C" {
            fn setpriority(which: i32, who: u32, prio: i32) -> i32;
        }
        // on Linux this sets the calling thread's nice value
        unsafe {
            setpriority(0, 0, 10);
        }
    }
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentThread() -> isize;
            fn SetThreadPriority(h: isize, p: i32) -> i32;
        }
        // THREAD_PRIORITY_BELOW_NORMAL
        unsafe {
            SetThreadPriority(GetCurrentThread(), -1);
        }
    }
}

//! Benchmark-only instrumentation, injected identically into both revisions.
//! Read the kernel's lifetime peak while the process is still alive; avoid
//! sampling races and do not include the query/file write in timed scan results.
#[repr(C)]
#[derive(Default)]
struct Counters {
    cb: u32,
    faults: u32,
    peak_working_set: usize,
    working_set: usize,
    quota_peak_paged: usize,
    quota_paged: usize,
    quota_peak_nonpaged: usize,
    quota_nonpaged: usize,
    pagefile: usize,
    peak_pagefile: usize,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut std::ffi::c_void;
    fn K32GetProcessMemoryInfo(process: *mut std::ffi::c_void, counters: *mut Counters, size: u32) -> i32;
}
pub fn record() {
    let Some(path) = std::env::var_os("ZHANDU_BENCH_MEMORY") else { return };
    let mut counters = Counters { cb: std::mem::size_of::<Counters>() as u32, ..Default::default() };
    // SAFETY: correctly sized writable PROCESS_MEMORY_COUNTERS and the current
    // process pseudo-handle. Both are valid throughout the synchronous call.
    assert_ne!(unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, std::mem::size_of::<Counters>() as u32) }, 0);
    std::fs::write(path, counters.peak_working_set.to_string()).unwrap();
}

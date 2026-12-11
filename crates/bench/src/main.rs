//! Speed and resource benchmarks for Riftlight, run by hand.
//!
//! Build with `cargo build --release -p rl-bench -p riftlight`, then:
//!
//! - `rl-bench discover [runs]` times the League Client scan
//!   (`rl_lcu::discover`). The engine runs it every two seconds while no
//!   client is found, so its cost is most of the app's idle load.
//! - `rl-bench app [seconds] [--demo] [--page <page>]` starts the
//!   `riftlight` binary next to this one, waits for startup to finish, then
//!   reports its CPU use and memory over `seconds` (default 30). On Windows
//!   it also reports private memory, which counts GPU textures too, unlike
//!   the resident set; that is the number to compare for memory work.
//!
//! Windows counts process CPU time in 15.6 ms steps, so a 30 s window
//! cannot tell loads below about 0.05% apart. Measure longer for those.
//!
//! Numbers depend on the machine and on how many processes run, so compare
//! runs made on the same machine at the same time.

use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

/// Seconds the app gets to start, load static data and settle.
const WARMUP: Duration = Duration::from_secs(10);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("discover") => {
            let runs = args
                .get(1)
                .and_then(|n| n.parse().ok())
                .unwrap_or(60)
                .max(1);
            discover(runs);
        }
        Some("app") => app(&args[1..]),
        _ => {
            eprintln!("usage: rl-bench discover [runs] | app [seconds] [--demo] [--page <page>]");
            std::process::exit(2);
        }
    }
}

/// Times `runs` client scans, first with a fresh process table each time
/// (`discover`), then with one kept [`ProcessScanner`](rl_engine::lcu::ProcessScanner) the way the engine
/// runs it. Prints the spread and the idle load at one scan every
/// [`rl_engine::RETRY_INTERVAL`].
fn discover(runs: usize) {
    use rl_engine::lcu::{ProcessScanner, discover};

    // The first scan pays one-time costs (privileges, caches); not counted.
    let _ = discover();
    time_scans("discover (fresh table each scan)", runs, discover);
    // Scans the engine's scanner makes in `runs` scans, rebuilds included.
    let mut scanner = ProcessScanner::new();
    time_scans("ProcessScanner (as the engine runs it)", runs, || {
        scanner.scan()
    });
}

fn time_scans<T>(label: &str, runs: usize, mut scan: impl FnMut() -> T) {
    let cpu_before = own_cpu_ms();
    let mut times: Vec<f64> = (0..runs)
        .map(|_| {
            let start = Instant::now();
            std::hint::black_box(scan());
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    let cpu_ms = own_cpu_ms().saturating_sub(cpu_before) as f64 / runs as f64;
    times.sort_by(f64::total_cmp);
    let median = times[times.len() / 2];
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    let interval_ms = rl_engine::RETRY_INTERVAL.as_secs_f64() * 1000.0;
    println!("{label}: {runs} runs");
    println!(
        "  wall ms   min {:.2}  median {median:.2}  mean {mean:.2}  max {:.2}",
        times[0],
        times[times.len() - 1]
    );
    println!("  cpu ms per scan  {cpu_ms:.2}");
    println!(
        "  idle load at one scan per {:.0} s: {:.3}% of one core",
        interval_ms / 1000.0,
        cpu_ms / interval_ms * 100.0
    );
}

/// CPU time used by this process so far, in milliseconds.
fn own_cpu_ms() -> u64 {
    let pid = Pid::from_u32(std::process::id());
    process_sample(&mut new_system(), pid).map_or(0, |s| s.cpu_ms)
}

fn new_system() -> System {
    match System::new() {
        Ok(sys) => sys,
        Err(e) => {
            eprintln!("cannot read the process table: {e}");
            std::process::exit(1);
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Sample {
    cpu_ms: u64,
    /// Resident memory (the working set on Windows), shared pages included.
    rss: u64,
    /// Memory only this process uses (private bytes on Windows, virtual
    /// size elsewhere, see `sysinfo::Process::virtual_memory`).
    private: u64,
}

fn process_sample(sys: &mut System, pid: Pid) -> Option<Sample> {
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_cpu().with_memory(),
    );
    sys.process(pid).map(|p| Sample {
        cpu_ms: p.accumulated_cpu_time(),
        rss: p.memory(),
        private: p.virtual_memory(),
    })
}

/// Kills the app when the benchmark ends, also on a panic.
struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn app(args: &[String]) {
    let seconds = args.first().and_then(|s| s.parse().ok()).unwrap_or(30u64);
    let demo = args.iter().any(|a| a == "--demo");
    let page = args
        .iter()
        .position(|a| a == "--page")
        .and_then(|i| args.get(i + 1));

    let exe = match std::env::current_exe() {
        Ok(path) => path.with_file_name(format!("riftlight{}", std::env::consts::EXE_SUFFIX)),
        Err(e) => {
            eprintln!("cannot find this program's folder: {e}");
            std::process::exit(1);
        }
    };
    let mut cmd = Command::new(&exe);
    // The app's log would mix with the report.
    cmd.stdout(Stdio::null()).stderr(Stdio::null());
    cmd.env(
        "RIFTLIGHT_WINDOW_TITLE",
        format!("rl-bench-{}", std::process::id()),
    );
    if demo {
        cmd.env("RIFTLIGHT_DEMO", "1");
    }
    if let Some(page) = page {
        cmd.env("RIFTLIGHT_PAGE", page);
    }
    let child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => {
            eprintln!("cannot start {}: {e}", exe.display());
            std::process::exit(1);
        }
    };
    let pid = Pid::from_u32(child.id());
    let mut guard = Guard(child);
    let mut sys = new_system();

    std::thread::sleep(WARMUP);
    // An exited child stays in the process table until it is reaped.
    let started = !matches!(guard.0.try_wait(), Ok(Some(_)));
    let Some(first) = process_sample(&mut sys, pid).filter(|_| started) else {
        eprintln!("the app exited during startup");
        std::process::exit(1);
    };
    let start = Instant::now();
    let mut peak = first.rss;
    let mut peak_private = first.private;
    let mut last = first;
    for _ in 0..seconds {
        std::thread::sleep(Duration::from_secs(1));
        let exited = matches!(guard.0.try_wait(), Ok(Some(_)));
        match process_sample(&mut sys, pid).filter(|_| !exited) {
            Some(sample) => {
                peak = peak.max(sample.rss);
                peak_private = peak_private.max(sample.private);
                last = sample;
            }
            None => {
                eprintln!("the app exited during the measurement");
                std::process::exit(1);
            }
        }
    }
    let wall_ms = start.elapsed().as_secs_f64() * 1000.0;
    let cpu_ms = last.cpu_ms.saturating_sub(first.cpu_ms) as f64;
    let mb = |bytes: u64| bytes as f64 / (1024.0 * 1024.0);
    println!(
        "app ({}{}): {seconds} s after {} s warmup",
        if demo { "demo" } else { "engine" },
        page.map(|p| format!(", page {p}")).unwrap_or_default(),
        WARMUP.as_secs()
    );
    println!("  startup cpu ms  {}", first.cpu_ms);
    println!(
        "  idle cpu        {cpu_ms:.0} ms = {:.3}% of one core",
        cpu_ms / wall_ms * 100.0
    );
    println!(
        "  rss MB          start {:.1}  end {:.1}  peak {:.1}",
        mb(first.rss),
        mb(last.rss),
        mb(peak)
    );
    println!(
        "  {:<15} start {:.1}  end {:.1}  peak {:.1}",
        if cfg!(windows) {
            "private MB"
        } else {
            "virtual MB"
        },
        mb(first.private),
        mb(last.private),
        mb(peak_private)
    );
}

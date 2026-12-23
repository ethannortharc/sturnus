//! The machine, read: its memory, processor and disk in one look (`reading`), and its processes (`procs`). Only the
//! system is asked, by a few calls: on macOS sysctl, the Mach host's figures and libproc, on Linux `/proc`. No program
//! is started, no folder is walked, nothing is written. What cannot be read is 0 or left out.

use std::path::Path;

use sturnus_base::procs;

/// The processor's time so far, in the system's ticks: at work, and in all (work and rest).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ticks {
    pub work: u64,
    pub all: u64,
}

/// Memory, in bytes. `used` is what the system's own monitor calls used: what programs hold and what the system
/// itself needs, not the files it keeps at hand and can drop. `tight`: how the system itself says it stands (macOS),
/// 0 at ease, 1 tight, 2 very; None where it does not say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mem {
    pub total: u64,
    pub used: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    pub tight: Option<u8>,
}

/// The disk a folder is on, in bytes: its size, and what may still be written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Disk {
    pub total: u64,
    pub left: u64,
}

/// One look at the whole machine.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    pub ticks: Ticks,
    pub mem: Mem,
    pub disk: Disk,
    pub load: [f64; 3],
}

/// A process: who started it, what it is called (its app's name where it is one of an app's), when it began, the
/// memory that is its own in bytes, and the processor time it has had in nanoseconds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proc {
    pub pid: i64,
    pub parent: i64,
    pub name: String,
    pub began: f64,
    pub mem: u64,
    pub cpu: u64,
}

/// How many processors the machine has at work: all of them, as the ticks are of all, also where this program itself may
/// use only some.
pub fn cores() -> usize {
    here::cores().max(1)
}

/// One look at the machine; the disk is the one HOME is on.
pub fn reading(home: &Path) -> Reading {
    let mut load = [0.0f64; 3];
    // SAFETY: getloadavg writes at most the three numbers it is given room for.
    if unsafe { libc::getloadavg(load.as_mut_ptr(), 3) } != 3 {
        load = [0.0; 3];
    }
    Reading {
        ticks: here::ticks(),
        mem: here::mem(),
        disk: here::disk(home),
        load,
    }
}

/// One's own processes (on macOS root reads all of them).
pub fn procs() -> Vec<Proc> {
    procs::pids()
        .into_iter()
        .filter_map(|pid| {
            let (mem, cpu) = here::used(pid)?;
            let (name, parent, began) = procs::proc(pid)?;
            let name = app_of(&procs::proc_exe(pid)).map_or(name, String::from);
            Some(Proc {
                pid,
                parent,
                name,
                began,
                mem,
                cpu,
            })
        })
        .collect()
}

/// The app a program at PATH is a part of, by the outermost `NAME.app` it lies in: a browser's many helpers are the
/// browser. None where it lies in none.
pub fn app_of(path: &str) -> Option<&str> {
    path.split('/')
        .find_map(|part| part.strip_suffix(".app"))
        .filter(|n| !n.is_empty())
}

#[cfg(target_os = "macos")]
mod here {
    use std::ffi::{CStr, CString, c_int, c_void};
    use std::path::Path;
    use std::sync::OnceLock;

    use super::{Disk, Mem, Ticks};

    // (named here: libc has marked its own as moved to another crate)
    unsafe extern "C" {
        fn mach_host_self() -> libc::mach_port_t;
        fn mach_timebase_info(info: *mut [u32; 2]) -> c_int;
    }

    /// The host's port, asked for once: each asking would keep one more right to it.
    fn host() -> libc::mach_port_t {
        static HOST: OnceLock<libc::mach_port_t> = OnceLock::new();
        // SAFETY: takes nothing and gives a port's name.
        *HOST.get_or_init(|| unsafe { mach_host_self() })
    }

    /// The system's value NAME, when it is as long as a T.
    fn sysctl<T: Copy + Default>(name: &CStr) -> Option<T> {
        let mut v = T::default();
        let mut n = std::mem::size_of::<T>();
        // SAFETY: at most n bytes are written into v, which is a plain value of that size.
        let r = unsafe {
            libc::sysctlbyname(
                name.as_ptr(),
                &mut v as *mut T as *mut c_void,
                &mut n,
                std::ptr::null_mut(),
                0,
            )
        };
        (r == 0 && n == std::mem::size_of::<T>()).then_some(v)
    }

    pub fn cores() -> usize {
        // SAFETY: sysconf only reads a value.
        let n = unsafe { libc::sysconf(libc::_SC_NPROCESSORS_ONLN) };
        usize::try_from(n).unwrap_or(1)
    }

    pub fn ticks() -> Ticks {
        let mut t = [0u32; libc::CPU_STATE_MAX as usize];
        let mut n = libc::CPU_STATE_MAX as libc::mach_msg_type_number_t;
        // SAFETY: at most n numbers are written into t, which has room for n.
        let r = unsafe {
            libc::host_statistics(
                host(),
                libc::HOST_CPU_LOAD_INFO,
                t.as_mut_ptr() as libc::host_info_t,
                &mut n,
            )
        };
        if r != 0 {
            return Ticks::default();
        }
        // (user, system, idle, nice; each a counter of 32 bits that begins again after some weeks, so their sums do
        // not follow one another for that one look: `share` gives nothing for it)
        let at = |i: c_int| u64::from(t[i as usize]);
        let work = at(libc::CPU_STATE_USER) + at(libc::CPU_STATE_SYSTEM) + at(libc::CPU_STATE_NICE);
        Ticks {
            work,
            all: work + at(libc::CPU_STATE_IDLE),
        }
    }

    pub fn mem() -> Mem {
        let total = sysctl::<u64>(c"hw.memsize").unwrap_or(0);
        // SAFETY: a struct of plain numbers, for which all zeroes is a value.
        let mut v: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
        let mut n = libc::HOST_VM_INFO64_COUNT;
        // SAFETY: at most n numbers of 32 bits are written into v, whose size n is.
        let r = unsafe {
            libc::host_statistics64(
                host(),
                libc::HOST_VM_INFO64,
                &mut v as *mut libc::vm_statistics64 as libc::host_info64_t,
                &mut n,
            )
        };
        let used = if r == 0 {
            // SAFETY: sysconf only reads a value.
            let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(0) as u64;
            // (what Activity Monitor adds up: the programs' own pages but those they said may go, what is wired
            // down, and what is held compressed)
            let own = u64::from(v.internal_page_count).saturating_sub(u64::from(v.purgeable_count));
            (own + u64::from(v.wire_count) + u64::from(v.compressor_page_count)) * page
        } else {
            0
        };
        let swap = sysctl::<[u64; 4]>(c"vm.swapusage").unwrap_or_default(); // (struct xsw_usage: total, left, used, …)
        let tight = sysctl::<c_int>(c"kern.memorystatus_vm_pressure_level").and_then(|l| match l {
            1 => Some(0),
            2 => Some(1),
            4 => Some(2),
            _ => None,
        });
        Mem {
            total,
            used: used.min(total),
            swap_used: swap[2],
            swap_total: swap[0],
            tight,
        }
    }

    pub fn disk(home: &Path) -> Disk {
        use std::os::unix::ffi::OsStrExt;
        let Ok(path) = CString::new(home.as_os_str().as_bytes()) else {
            return Disk::default();
        };
        // SAFETY: a struct of plain numbers and bytes, for which all zeroes is a value.
        let mut s: libc::statfs = unsafe { std::mem::zeroed() };
        // SAFETY: path ends in NUL, and s is what the call fills. (statfs and not statvfs: that one counts blocks in
        // 32 bits here)
        if unsafe { libc::statfs(path.as_ptr(), &mut s) } != 0 {
            return Disk::default();
        }
        let block = u64::from(s.f_bsize);
        Disk {
            total: s.f_blocks * block,
            left: s.f_bavail * block,
        }
    }

    /// (its own memory in bytes, its processor time in nanoseconds) of a process of one's own.
    pub fn used(pid: i64) -> Option<(u64, u64)> {
        static TICK: OnceLock<[u32; 2]> = OnceLock::new();
        let [numer, denom] = *TICK.get_or_init(|| {
            let mut t = [0u32; 2];
            // SAFETY: two numbers of 32 bits are written into t.
            match unsafe { mach_timebase_info(&mut t) } {
                0 if t[1] != 0 => t,
                _ => [1, 1],
            }
        });
        let pid = c_int::try_from(pid).ok()?;
        // SAFETY: a struct of plain numbers and bytes, for which all zeroes is a value.
        let mut r: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
        // SAFETY: with this flavor the call fills a rusage_info_v2.
        let ok = unsafe {
            libc::proc_pid_rusage(
                pid,
                libc::RUSAGE_INFO_V2,
                &mut r as *mut libc::rusage_info_v2 as *mut libc::rusage_info_t,
            )
        };
        if ok != 0 {
            return None;
        }
        let time = u128::from(r.ri_user_time) + u128::from(r.ri_system_time);
        let cpu = (time * u128::from(numer) / u128::from(denom)) as u64;
        Some((r.ri_phys_footprint, cpu))
    }
}

#[cfg(not(target_os = "macos"))]
mod here {
    use std::ffi::CString;
    use std::path::Path;

    use super::{Disk, Mem, Ticks, linux};

    pub fn ticks() -> Ticks {
        linux::ticks(&std::fs::read_to_string("/proc/stat").unwrap_or_default())
    }

    // (from where the ticks are: what the C library says is, with musl, how many this program may use)
    pub fn cores() -> usize {
        linux::cores(&std::fs::read_to_string("/proc/stat").unwrap_or_default())
    }

    pub fn mem() -> Mem {
        linux::mem(&std::fs::read_to_string("/proc/meminfo").unwrap_or_default())
    }

    pub fn disk(home: &Path) -> Disk {
        use std::os::unix::ffi::OsStrExt;
        let Ok(path) = CString::new(home.as_os_str().as_bytes()) else {
            return Disk::default();
        };
        // SAFETY: a struct of plain numbers, for which all zeroes is a value.
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: path ends in NUL, and s is what the call fills.
        if unsafe { libc::statvfs(path.as_ptr(), &mut s) } != 0 {
            return Disk::default();
        }
        #[allow(clippy::unnecessary_cast)] // (32 bits on some machines)
        let (block, all, left) = (s.f_frsize as u64, s.f_blocks as u64, s.f_bavail as u64);
        Disk {
            total: all * block,
            left: left * block,
        }
    }

    pub fn used(pid: i64) -> Option<(u64, u64)> {
        use std::os::unix::fs::MetadataExt;
        // (every process's figures can be read here, another person's too: only one's own are taken, as on macOS)
        // SAFETY: geteuid only gives a number.
        let me = unsafe { libc::geteuid() };
        let theirs = std::fs::metadata(format!("/proc/{pid}")).ok()?.uid();
        if theirs != me {
            return None;
        }
        // SAFETY: sysconf only reads a value.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(0) as u64;
        // (None for a thread of the kernel's, which has no memory of its own at all)
        let own = linux::own(&std::fs::read_to_string(format!("/proc/{pid}/statm")).ok()?)? * page;
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let tick = (*sturnus_base::procs::TICK).max(1) as u64;
        Some((own, linux::time(&stat)? * (1_000_000_000 / tick)))
    }
}

/// What Linux writes in `/proc`, read (on every system, so that a test on any holds it).
pub mod linux {
    use super::{Mem, Ticks};

    /// `/proc/stat`: its first line, `cpu` and the ticks spent as user, nice, system, idle, iowait, irq, softirq,
    /// steal (guests' time is in user's already). Waiting for a disk is rest.
    pub fn ticks(stat: &str) -> Ticks {
        let Some(line) = stat.lines().find_map(|l| l.strip_prefix("cpu ")) else {
            return Ticks::default();
        };
        let t: Vec<u64> = line
            .split_whitespace()
            .take(8)
            .map(|x| x.parse().unwrap_or(0))
            .collect();
        let all = t.iter().sum();
        let rest = t.get(3).unwrap_or(&0) + t.get(4).unwrap_or(&0);
        Ticks {
            work: all - rest,
            all,
        }
    }

    /// `/proc/stat`: how many processors it has a line for, `cpu0` and on.
    pub fn cores(stat: &str) -> usize {
        stat.lines()
            .filter_map(|l| l.strip_prefix("cpu"))
            .filter(|l| l.starts_with(|c: char| c.is_ascii_digit()))
            .count()
    }

    /// `/proc/meminfo`: used is all but what the kernel says a new program could still have.
    pub fn mem(info: &str) -> Mem {
        let kb = |name: &str| {
            info.lines()
                .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))
                .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
        };
        let total = kb("MemTotal").unwrap_or(0) * 1024;
        // (a kernel before 3.14 does not say it: what is free, and the files it can drop, reckoned as `free` did)
        let reckoned = || {
            let more = |k: &str| kb(k).unwrap_or(0);
            let files = (more("Buffers") + more("Cached")).saturating_sub(more("Shmem"));
            Some(kb("MemFree")? + files)
        };
        // (neither said: nothing is known, which is not a full machine)
        let left = kb("MemAvailable")
            .or_else(reckoned)
            .map_or(total, |k| k * 1024);
        let swap = kb("SwapTotal").unwrap_or(0) * 1024;
        Mem {
            total,
            used: total.saturating_sub(left),
            swap_used: swap.saturating_sub(kb("SwapFree").unwrap_or(0) * 1024),
            swap_total: swap,
            tight: None,
        }
    }

    /// `/proc/PID/statm`: the pages a process holds that are no file's (resident less shared): an estimate, as what a
    /// program and one it forked still hold together is counted at both; telling them apart takes the kernel a walk
    /// through all their memory. None for a thread of the kernel's, whose every figure is 0.
    pub fn own(statm: &str) -> Option<u64> {
        let mut t = statm.split_whitespace().map(str::parse::<u64>);
        t.next()?.ok().filter(|size| *size > 0)?;
        Some(t.next()?.ok()?.saturating_sub(t.next()?.ok()?))
    }

    /// `/proc/PID/stat`: the ticks a process has had, as user and as system. (Its name, the second field, may hold
    /// spaces and brackets: the fields are counted from the last bracket)
    pub fn time(stat: &str) -> Option<u64> {
        let mut t = stat.rsplit_once(')')?.1.split_whitespace().skip(11);
        Some(t.next()?.parse::<u64>().ok()? + t.next()?.parse::<u64>().ok()?)
    }
}

//! The program's start: reads the arguments and runs the host's steps in order.

use crate::seam::{self, Fibers, Yield};
use sha2::{Digest, Sha256};
use std::ffi::{c_char, c_int, c_void, CString};
use std::path::Path;

const EXECUTABLE_FILE: &str = "EBOOT.ELF";
const DISC_IMAGE_FILE: &str = "disc.iso";
const EXECUTABLE_SHA256: &str = "55c0598436c0753b04331f8e95d406f832d9217806e3a896fed0e88b33637d8c";
const NIDS: &str = include_str!("../config/nids.csv");

const USAGE: &str = "usage: yokuma [game_dir]
       yokuma --adhoc-server [port]
  game_dir        the prepared game: EBOOT.ELF, disc.iso and ms0/ (default: MHP3RD_GAME_DIR);
                  settings, caches and logs are kept there too
  --adhoc-server  run only the ad hoc server that Network > Host a session
                  starts, on TCP port (default 27312) and the next one up,
                  announced on the local network, until Ctrl+C
";

/// Why the host's run returned, see legacy/seam/seam.hpp.
#[repr(C)]
struct Halt {
    kind: u32,
    value: u32,
}

const NATIVE: u32 = 0;
const RETURN: u32 = 1;
const EXIT: u32 = 2;

/// A firmware function the game imports.
#[repr(C)]
struct Nid {
    library: *const c_char,
    nid: u32,
    name: *const c_char,
}

/// The steps of the C++ host, from `yokuma_host`. Each reports its own errors.
#[repr(C)]
pub struct Host {
    /// Runs the ad hoc server until Ctrl+C; port 0 is the default port. Returns the exit code.
    adhoc_server: extern "C" fn(port: u16) -> c_int,
    /// Loads the game from the UTF-8 game directory, the checked executable and disc image, with the firmware
    /// functions, the entries that run native code and the interface's font; `supported` is whether the executable is
    /// the one the recompiled code was generated from. Null on failure.
    load: extern "C" fn(
        game_dir: *const c_char,
        executable: *const c_char,
        disc_image: *const c_char,
        supported: bool,
        nids: *const Nid,
        nid_count: usize,
        entries: *const u32,
        entry_count: usize,
        font: *const u8,
        font_size: usize,
    ) -> *mut c_void,
    /// Runs the game until it reaches a native entry, returns into native code or stops.
    run: extern "C" fn(game: *mut c_void) -> Halt,
    /// Sets up a call of the game code at `address`, to be run next.
    call: extern "C" fn(game: *mut c_void, address: u32, args: *const u32, count: u32),
    /// Sets up the game's own code of `entry`, to be run next.
    call_original: extern "C" fn(game: *mut c_void, entry: u32),
    /// Sets up the return to `caller`, to be run next.
    finish: extern "C" fn(game: *mut c_void, caller: u32),
    /// The guest thread that halted.
    thread: extern "C" fn(game: *mut c_void) -> i32,
    /// v1:v0 of the call that returned.
    result: extern "C" fn(game: *mut c_void) -> u64,
    /// The return address of the entry that halted.
    caller: extern "C" fn(game: *mut c_void) -> u32,
    close: extern "C" fn(game: *mut c_void),
}

extern "C" {
    fn yokuma_host() -> &'static Host;
}

pub fn main() -> c_int {
    #[cfg(target_os = "linux")]
    ensure_main_stack();
    #[cfg(windows)]
    unsafe {
        SetConsoleOutputCP(65001);
        SetConsoleCP(65001);
    }
    run(unsafe { yokuma_host() })
}

#[cfg(windows)]
extern "system" {
    fn SetConsoleOutputCP(code_page: u32) -> i32;
    fn SetConsoleCP(code_page: u32) -> i32;
}

// From <bits/resource.h> on Linux: struct rlimit holds two rlim_t (unsigned long), RLIMIT_STACK is 3 and
// RLIM_INFINITY is all bits set.
#[cfg(target_os = "linux")]
#[repr(C)]
struct Rlimit {
    cur: std::ffi::c_ulong,
    max: std::ffi::c_ulong,
}

#[cfg(target_os = "linux")]
extern "C" {
    fn getrlimit(resource: c_int, limit: *mut Rlimit) -> c_int;
    fn setrlimit(resource: c_int, limit: *const Rlimit) -> c_int;
}

// Chained AOT calls nest native frames deeply and need the 64 MiB stack the other platforms get from their linker.
// ELF has no such option: the main thread's stack is sized by RLIMIT_STACK when the program starts, so raise the
// limit and start again once. A launcher that already ran `ulimit -s 65536` never gets here.
#[cfg(target_os = "linux")]
fn ensure_main_stack() {
    use std::os::unix::process::CommandExt;
    const WANTED: std::ffi::c_ulong = 64 << 20;
    const INFINITY: std::ffi::c_ulong = std::ffi::c_ulong::MAX;
    const RLIMIT_STACK: c_int = 3;
    const MARKER: &str = "MHP3RD_STACK_RAISED";
    let mut limit = Rlimit { cur: 0, max: 0 };
    if unsafe { getrlimit(RLIMIT_STACK, &mut limit) } != 0 {
        return eprintln!("warning: cannot read the stack limit: {}", std::io::Error::last_os_error());
    }
    if limit.cur == INFINITY || limit.cur >= WANTED || std::env::var_os(MARKER).is_some() {
        return;
    }
    let target = if limit.max == INFINITY || limit.max >= WANTED { WANTED } else { limit.max };
    if target <= limit.cur {
        return eprintln!("warning: the stack is limited to {} MiB and cannot be raised to 64 MiB", limit.cur >> 20);
    }
    limit.cur = target;
    if unsafe { setrlimit(RLIMIT_STACK, &limit) } != 0 {
        return eprintln!("warning: cannot raise the stack limit: {}", std::io::Error::last_os_error());
    }
    std::env::set_var(MARKER, "1");
    // Through the resolved path: executing /proc/self/exe itself would rename the process to "exe".
    let mut args = std::env::args_os();
    let error = match std::env::current_exe() {
        Ok(path) => std::process::Command::new(path).arg0(args.next().unwrap()).args(args).exec(),
        Err(error) => error,
    };
    eprintln!("warning: could not restart with a larger stack ({error}); deep call chains may overflow");
}

fn run(host: &Host) -> c_int {
    let args: Vec<String> = match std::env::args_os().skip(1).map(|a| a.into_string()).collect() {
        Ok(args) => args,
        Err(arg) => return usage_error(&format!("argument {arg:?} is not UTF-8")),
    };
    match args.as_slice() {
        [flag, rest @ ..] if flag == "--adhoc-server" => adhoc_server(host, rest),
        [help] if help == "--help" || help == "-h" => {
            print!("{USAGE}");
            0
        }
        [option] if option.starts_with('-') => usage_error(&format!("unknown option {option}")),
        [dir] => play(host, dir),
        [] => match std::env::var_os("MHP3RD_GAME_DIR").map(|d| d.into_string()) {
            Some(Ok(dir)) if !dir.is_empty() => play(host, &dir),
            Some(Err(dir)) => usage_error(&format!("MHP3RD_GAME_DIR {dir:?} is not UTF-8")),
            _ => usage_error("no game directory: pass game_dir or set MHP3RD_GAME_DIR"),
        },
        [_, extra, ..] => usage_error(&format!("unexpected argument {extra}")),
    }
}

fn usage_error(message: &str) -> c_int {
    eprint!("ERROR: startup: {message}\n{USAGE}");
    2
}

fn adhoc_server(host: &Host, args: &[String]) -> c_int {
    match args {
        [] => (host.adhoc_server)(0),
        [port] => match port.parse::<u16>() {
            Ok(port) if (1024..=65534).contains(&port) => (host.adhoc_server)(port),
            _ => usage_error("--adhoc-server takes a port from 1024 to 65534"),
        },
        [_, extra, ..] => usage_error(&format!("unexpected argument {extra}")),
    }
}

fn parse_nid(line: &str) -> Option<(CString, u32, CString)> {
    let [library, nid, name] = line.split(',').collect::<Vec<_>>()[..] else { return None };
    let word = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let nid = nid.strip_prefix("0x").or(nid.strip_prefix("0X")).unwrap_or(nid);
    if !word(library) || !word(name) || !word(nid) {
        return None;
    }
    Some((CString::new(library).ok()?, u32::from_str_radix(nid, 16).ok()?, CString::new(name).ok()?))
}

fn startup_error(message: &str) -> c_int {
    eprintln!("ERROR: startup: {message}");
    1
}

fn play(host: &Host, dir: &str) -> c_int {
    let Ok(game_dir) = CString::new(dir) else { return usage_error("the game directory contains a NUL") };
    let strings: Vec<(CString, u32, CString)> = NIDS
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            parse_nid(line).unwrap_or_else(|| {
                eprintln!("ERROR: nids: {line}");
                std::process::exit(1)
            })
        })
        .collect();
    let nids: Vec<Nid> = strings.iter().map(|(library, nid, name)| Nid { library: library.as_ptr(), nid: *nid, name: name.as_ptr() }).collect();

    let (executable, disc_image) = (Path::new(dir).join(EXECUTABLE_FILE), Path::new(dir).join(DISC_IMAGE_FILE));
    for needed in [&executable, &disc_image] {
        if !needed.is_file() {
            return startup_error(&format!("missing {} (prepare the game directory with scripts/prepare_game.sh)", needed.display()));
        }
    }
    let bytes = match std::fs::read(&executable) {
        Ok(bytes) => bytes,
        Err(error) => return startup_error(&format!("cannot read {}: {error}", executable.display())),
    };
    let sha256 = format!("{:x}", Sha256::digest(bytes));
    let supported = sha256 == EXECUTABLE_SHA256;
    if !supported {
        eprintln!("warning: unsupported executable hash {sha256}");
    }
    println!("yokuma PSP bootstrap\nExecutable: {}\nSHA-256:    {sha256}\nDisc image: {}", executable.display(), disc_image.display());

    let c_path = |path: &Path| CString::new(path.to_str().unwrap()).unwrap();
    let (executable, disc_image) = (c_path(&executable), c_path(&disc_image));
    let (entries, font) = (crate::entries(), crate::font());
    let game = (host.load)(
        game_dir.as_ptr(),
        executable.as_ptr(),
        disc_image.as_ptr(),
        supported,
        nids.as_ptr(),
        nids.len(),
        entries.as_ptr(),
        entries.len(),
        font.as_ptr(),
        font.len(),
    );
    if game.is_null() {
        return 1;
    }
    let trace = std::env::var_os("MHP3RD_TRACE_SEAM").is_some();
    let mut fibers = Fibers::default();
    let status = loop {
        let halt = (host.run)(game);
        let thread = (host.thread)(game);
        let ask = match halt.kind {
            NATIVE => {
                if trace {
                    println!("[seam] enter {:08x}", halt.value);
                }
                fibers.enter(thread, halt.value, Some((host.caller)(game)))
            }
            RETURN => {
                let v = (host.result)(game);
                fibers.resume(thread, v as u32, (v >> 32) as u32)
            }
            EXIT => break halt.value as c_int,
            kind => seam::fail(&format!("the host halted for {kind}")),
        };
        match ask {
            Yield::Call(address, args) => {
                if trace {
                    println!("[seam] call {address:08x}");
                }
                (host.call)(game, address, args.as_ptr(), args.len() as u32)
            }
            Yield::Original => {
                if trace {
                    println!("[seam] original {:08x}", fibers.entry());
                }
                (host.call_original)(game, fibers.entry())
            }
            Yield::Done => (host.finish)(game, fibers.caller().unwrap_or_else(|| seam::fail("the finished entry has no caller"))),
        }
    };
    // Dropping a suspended fiber would unwind its stack
    std::mem::forget(fibers);
    (host.close)(game);
    status
}

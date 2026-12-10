//! The program's start: reads the arguments and runs the host's steps in order.

use crate::seam::{self, Fibers, Yield};
use std::ffi::{c_char, c_int, c_void, CString};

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

/// The steps of the C++ host, handed over by main. Each reports its own errors.
#[repr(C)]
pub struct Host {
    /// Runs the ad hoc server until Ctrl+C; port 0 is the default port. Returns the exit code.
    adhoc_server: extern "C" fn(port: u16) -> c_int,
    /// Loads the game from the UTF-8 game directory, with the entries that run native code and the interface's font;
    /// null on failure.
    load: extern "C" fn(
        game_dir: *const c_char,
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

#[no_mangle]
pub extern "C" fn yokuma_main(host: &Host) -> c_int {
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

fn play(host: &Host, dir: &str) -> c_int {
    let Ok(dir) = CString::new(dir) else { return usage_error("the game directory contains a NUL") };
    let (entries, font) = (crate::entries(), crate::font());
    let game = (host.load)(dir.as_ptr(), entries.as_ptr(), entries.len(), font.as_ptr(), font.len());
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

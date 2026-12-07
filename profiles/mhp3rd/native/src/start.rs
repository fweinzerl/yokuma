//! The program's start: reads the arguments and runs the host's steps in order.

use std::ffi::{c_char, c_int, c_void, CString};

const USAGE: &str = "usage: yokuma [game_dir]
       yokuma --adhoc-server [port]
  game_dir        the prepared game: EBOOT.ELF, disc.iso and ms0/ (default: MHP3RD_GAME_DIR);
                  settings, caches and logs are kept there too
  --adhoc-server  run only the ad hoc server that Network > Host a session
                  starts, on TCP port (default 27312) and the next one up,
                  announced on the local network, until Ctrl+C
";

const DEFAULT_MAX_DISPATCHES: u64 = 4_000_000_000;

/// The steps of the C++ host, handed over by main. Each reports its own errors.
#[repr(C)]
pub struct Host {
    /// Runs the ad hoc server until Ctrl+C; port 0 is the default port. Returns the exit code.
    adhoc_server: extern "C" fn(port: u16) -> c_int,
    /// Loads the game from the UTF-8 game directory; null on failure.
    load: extern "C" fn(game_dir: *const c_char) -> *mut c_void,
    /// Runs the game until it stops. Returns the exit code.
    run: extern "C" fn(game: *mut c_void, max_dispatches: u64) -> c_int,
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
    let max_dispatches = match std::env::var("PSPRECOMP_MAX_DISPATCHES") {
        Err(_) => DEFAULT_MAX_DISPATCHES,
        Ok(text) => match text.parse::<u64>() {
            Ok(max) if max > 0 => max,
            _ => return usage_error(&format!("invalid PSPRECOMP_MAX_DISPATCHES value {text:?}")),
        },
    };
    let Ok(dir) = CString::new(dir) else { return usage_error("the game directory contains a NUL") };
    let game = (host.load)(dir.as_ptr());
    if game.is_null() {
        return 1;
    }
    let status = (host.run)(game, max_dispatches);
    (host.close)(game);
    status
}

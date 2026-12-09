//! The test bench: runs a cut's native code without the game against a recording of the original code
//! (host/record/cut_recorder.cpp) and stops at the first difference on the cut's interface.
//!
//!     bench CUT.json RECORDING_DIR
//!
//! Each recorded guest thread runs the native code on a host thread of its own; one runs at a time, in the order of
//! the recording. A thread runs from one crossing of the interface to the next as one segment. Before it runs, the
//! bench reads the thread's events up to the next crossing: memory the original read from outside the cut's data is
//! offered to the native code with the values the original saw; other threads' events wait until the segment is done.
//! Compared at the end of a segment: the crossing (call into the original code with its arguments and the memory the
//! recording holds for them, firmware call of the interface, return with v0 and pointer arguments) and every
//! write outside the cut's data. Calls the cut description lists as helpers and firmware calls outside its interface
//! are left to the native code. Memory neither the cut's data nor seen in the recording cannot be read.
mod json;
mod similar;

use json::Json;
use similar::Similar;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Lines};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};

const PAGE: u32 = 4096;
const STACK: usize = 8 << 20;

static SEQ: AtomicU64 = AtomicU64::new(0);

pub fn fail(message: &str) -> ! {
    eprintln!("ERROR: bench: seq {}: {message}", SEQ.load(Relaxed));
    std::process::exit(1);
}

struct Page {
    bytes: [u8; PAGE as usize],
    known: [bool; PAGE as usize],
}

#[derive(Default)]
struct Memory {
    pages: HashMap<u32, Box<Page>>,
}

impl Memory {
    fn write(&mut self, addr: u32, data: &[u8]) {
        for (k, &b) in data.iter().enumerate() {
            let a = addr.wrapping_add(k as u32);
            let page = self.pages.entry(a / PAGE).or_insert_with(|| {
                Box::new(Page { bytes: [0; PAGE as usize], known: [false; PAGE as usize] })
            });
            page.bytes[(a % PAGE) as usize] = b;
            page.known[(a % PAGE) as usize] = true;
        }
    }

    /// The bytes at addr, or the first address nobody wrote.
    fn read(&self, addr: u32, out: &mut [u8]) -> Result<(), u32> {
        for (k, b) in out.iter_mut().enumerate() {
            let a = addr.wrapping_add(k as u32);
            match self.pages.get(&(a / PAGE)) {
                Some(page) if page.known[(a % PAGE) as usize] => *b = page.bytes[(a % PAGE) as usize],
                _ => return Err(a),
            }
        }
        Ok(())
    }

    fn get(&self, addr: u32, size: usize) -> Vec<u8> {
        let mut out = vec![0; size];
        if let Err(a) = self.read(addr, &mut out) {
            fail(&format!("the native code holds nothing at {a:08x}"));
        }
        out
    }
}

/// What the running native code and the bench share; only one of them runs at a time.
struct Shared {
    memory: Memory,
    data: Vec<(u32, u32)>,
    /// the native code's writes outside the cut's data in the running segment
    written: BTreeMap<u32, u8>,
}

static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();

fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.get().unwrap().lock().unwrap()
}

enum Resume {
    Enter(u32, [u32; 8]),
    Returned(u32, u32),
}

enum Action {
    Call(u32, Vec<u32>),
    /// the results the native code set, None when it set none
    Return(Option<(u32, u32)>),
}

/// The native code's side, one per host thread.
struct Link {
    args: [u32; 8],
    result: Option<(u32, u32)>,
    resume: Receiver<Resume>,
    actions: Sender<Action>,
}

thread_local! {
    static LINK: RefCell<Option<Link>> = const { RefCell::new(None) };
}

fn link<R>(f: impl FnOnce(&mut Link) -> R) -> R {
    LINK.with(|l| f(l.borrow_mut().as_mut().unwrap()))
}

fn run_entry(entry: u32, args: [u32; 8]) {
    let saved = link(|l| std::mem::replace(&mut l.args, args));
    let saved_result = link(|l| l.result.take());
    yokuma_native::native_enter(entry);
    let result = link(|l| std::mem::replace(&mut l.result, saved_result));
    link(|l| {
        l.args = saved;
        l.actions.send(Action::Return(result)).unwrap()
    });
}

/// Waits for the original code to return, running entries the recording enters meanwhile.
fn wait_return() -> (u32, u32) {
    loop {
        match link(|l| l.resume.recv()) {
            Ok(Resume::Returned(v0, v1)) => return (v0, v1),
            Ok(Resume::Enter(entry, args)) => run_entry(entry, args),
            Err(_) => fail("the bench stopped while native code waited"),
        }
    }
}

fn worker(resume: Receiver<Resume>, actions: Sender<Action>) {
    LINK.with(|l| *l.borrow_mut() = Some(Link { args: [0; 8], result: None, resume, actions }));
    loop {
        match link(|l| l.resume.recv()) {
            Ok(Resume::Enter(entry, args)) => run_entry(entry, args),
            Ok(Resume::Returned(..)) => fail("a return for a thread that called nothing"),
            Err(_) => return,
        }
    }
}

// The seam as the native code sees it (native/src/seam.rs), answered from the recording.

#[no_mangle]
pub extern "C" fn seam_arg(i: u32) -> u32 {
    if i >= 8 {
        fail(&format!("argument {i} beyond t3"));
    }
    link(|l| l.args[i as usize])
}

#[no_mangle]
pub extern "C" fn seam_stack_arg(_i: u32) -> u32 {
    fail("the native code reads a stack argument, which the recording does not hold")
}

#[no_mangle]
pub extern "C" fn seam_caller() -> u32 {
    fail("the native code asks for its caller, which the recording does not hold")
}

#[no_mangle]
pub extern "C" fn seam_flips() -> u64 {
    fail("the native code asks for the frame count, which the recording does not hold")
}

#[no_mangle]
pub extern "C" fn seam_vblank() -> u64 {
    fail("the native code asks for the vblank count, which the recording does not hold")
}

#[no_mangle]
pub extern "C" fn seam_set_return(v0: u32, v1: u32) {
    link(|l| l.result = Some((v0, v1)));
}

#[no_mangle]
pub extern "C" fn seam_call(address: u32, args: *const u32, count: u32) -> u64 {
    let args = unsafe { std::slice::from_raw_parts(args, count as usize) }.to_vec();
    link(|l| l.actions.send(Action::Call(address, args)).unwrap());
    let (v0, v1) = wait_return();
    (v1 as u64) << 32 | v0 as u64
}

#[no_mangle]
pub extern "C" fn seam_call_original() -> u64 {
    fail("the native code calls the original code, which the bench does not have")
}

#[no_mangle]
pub extern "C" fn seam_ge_run(_runs: *const u32, _count: u32, _jumped: bool) {
    fail("the native code draws on the GE, which the bench does not have")
}

#[no_mangle]
pub extern "C" fn seam_hud_part() -> u32 {
    fail("the native code asks for the HUD part, which the bench does not have")
}

#[no_mangle]
pub extern "C" fn seam_packet_filed(_packet: u32, _part: u32) {
    fail("the native code files a GE packet, which the bench does not follow")
}

#[no_mangle]
pub extern "C" fn seam_ui_scale() -> u32 {
    fail("the native code asks for the UI scale, which the bench does not have")
}

#[no_mangle]
pub extern "C" fn seam_atlas_upload(_page: u32, _x: u32, _y: u32, _width: u32, _height: u32, _pixels: *const u8) {
    fail("the native code uploads to the glyph atlas, which the bench does not have")
}

#[no_mangle]
pub extern "C" fn seam_quads(_page: u32, _quads: *const u8, _count: u32, _part: u32) {
    fail("the native code draws quads, which the bench does not have")
}

#[no_mangle]
pub extern "C" fn seam_read(address: u32, out: *mut u8, size: u32) {
    let out = unsafe { std::slice::from_raw_parts_mut(out, size as usize) };
    if let Err(a) = shared().memory.read(address, out) {
        fail(&format!("the native code reads {a:08x}, which neither the cut's data nor the recording holds"));
    }
}

#[no_mangle]
pub extern "C" fn seam_write(address: u32, data: *const u8, size: u32) {
    let data = unsafe { std::slice::from_raw_parts(data, size as usize) };
    let mut s = shared();
    s.memory.write(address, data);
    for (k, &b) in data.iter().enumerate() {
        let a = address.wrapping_add(k as u32);
        if !s.data.iter().any(|&(lo, hi)| a >= lo && a < hi) {
            s.written.insert(a, b);
        }
    }
}

/// What a thread of the recording is inside, innermost last.
enum Open {
    Entry([u32; 8]),
    Call,
}

struct Thread {
    resume: Sender<Resume>,
    open: Vec<Open>,
}

struct Events {
    lines: Lines<BufReader<std::fs::File>>,
    queue: VecDeque<Json>,
}

impl Events {
    fn next(&mut self) -> Option<Json> {
        if let Some(e) = self.queue.pop_front() {
            return Some(e);
        }
        let line = self.lines.next()?.unwrap_or_else(|e| fail(&format!("cannot read the recording: {e}")));
        Some(Json::parse(&line).unwrap_or_else(|e| fail(&format!("bad event: {e}"))))
    }
}

struct Bench {
    events: Events,
    threads: HashMap<i64, Thread>,
    actions: Receiver<Action>,
    action_sender: Sender<Action>,
    helpers: HashSet<u32>,
    imports: HashSet<String>,
    returns: HashSet<u32>,
    // writes of the original whose value nobody reads later, which the native code may leave out
    ignored_writes: Vec<(u32, u32)>,
    // per call target and pointer register whose memory is audio: compared by how it sounds, at the end
    similar: HashMap<(u32, String), Similar>,
    entries: u64,
    calls: u64,
    writes: u64,
}

fn args(e: &Json) -> [u32; 8] {
    let mut out = [0; 8];
    for (k, a) in e.at("args").arr().iter().enumerate() {
        out[k] = a.hex();
    }
    out
}

fn register(name: &str) -> usize {
    match name.as_bytes() {
        [b'a', d @ b'0'..=b'3'] => (d - b'0') as usize,
        _ => fail(&format!("pointer argument {name} is not a0-a3")),
    }
}

fn kind(e: &Json) -> &str {
    e.at("kind").str()
}

impl Bench {
    fn thread(&mut self, id: i64) -> &mut Thread {
        let actions = self.action_sender.clone();
        self.threads.entry(id).or_insert_with(|| {
            let (resume, receive) = channel();
            std::thread::Builder::new()
                .stack_size(STACK)
                .spawn(move || worker(receive, actions))
                .unwrap_or_else(|e| fail(&format!("cannot start a thread: {e}")));
            Thread { resume, open: Vec::new() }
        })
    }

    fn run(&mut self) {
        while let Some(e) = self.events.next() {
            SEQ.store(e.at("seq").num() as u64, Relaxed);
            let id = e.at("thread").num();
            match kind(&e) {
                "enter" => {
                    let a = args(&e);
                    for (reg, bytes) in e.at("mem").obj() {
                        if let Some(bytes) = bytes.bytes() {
                            shared().memory.write(a[register(reg)], &bytes);
                        }
                    }
                    self.entries += 1;
                    self.thread(id).open.push(Open::Entry(a));
                    self.segment(id, Resume::Enter(e.at("pc").hex(), a));
                }
                "call_return" | "import_return" => {
                    if !matches!(self.thread(id).open.pop(), Some(Open::Call)) {
                        fail("a return from a call the thread did not make");
                    }
                    let v = e.at("v").arr();
                    self.segment(id, Resume::Returned(v[0].hex(), v[1].hex()));
                }
                "access" => {
                    if !e.at("call").bool() {
                        self.access(&e);
                    }
                }
                "memory" => memory(&e),
                "audio_output" => {}
                other => fail(&format!("{other} of thread {id} outside a segment of it")),
            }
        }
        for ((target, reg), similar) in &self.similar {
            let what = format!("{target:08x}: {reg}");
            match similar.check() {
                Ok(w) => println!(
                    "bench: {what}: {} blocks sound alike; worst block {}: {:.2} dB loudness, {:.2} dB in a band, {:.2} dB in the treble",
                    similar.blocks(), w.block, w.deviation[0], w.deviation[1], w.deviation[2]
                ),
                Err(w) => fail(&format!(
                    "{what}: block {} sounds different at every allowed offset: at best {:.2} dB loudness, {:.2} dB in a band, {:.2} dB in the treble",
                    w.block, w.deviation[0], w.deviation[1], w.deviation[2]
                )),
            }
        }
        println!(
            "bench: recording passed: {} entries, {} calls and firmware calls, {} bytes written outside the cut's data",
            self.entries, self.calls, self.writes
        );
    }

    /// Code outside the cut reading or writing the cut's data: the native code must hold the original's value.
    fn access(&mut self, e: &Json) {
        let addr = e.at("addr").hex() & !3;
        let want = e.at("value").hex().to_le_bytes();
        let got = shared().memory.get(addr, 4);
        if got != want {
            fail(&format!(
                "code at {} {} {addr:08x}: the original holds {}, the native code {}",
                e.at("pc").str(),
                if e.at("write").bool() { "writes" } else { "reads" },
                hex(&want),
                hex(&got)
            ));
        }
    }

    /// Runs thread `id` from `resume` to its next crossing and compares it.
    fn segment(&mut self, id: i64, resume: Resume) {
        let mut deferred = VecDeque::new();
        let mut own = Vec::new();
        let mut helper = 0;
        let crossing = loop {
            // the recording ends inside this segment: nothing left to compare it with
            let Some(e) = self.events.next() else { return };
            if e.at("thread").num() != id {
                deferred.push_back(e);
                continue;
            }
            match kind(&e) {
                "call" if helper > 0 || self.helpers.contains(&e.at("pc").hex()) => helper += 1,
                "call_return" if helper > 0 => helper -= 1,
                _ if helper > 0 => {}
                "foreign" | "memory" | "audio_output" => own.push(e),
                "import" if !self.imports.contains(e.at("name").str()) => {}
                "import_return" => {}
                "call" | "import" | "return" => break e,
                other => fail(&format!("{other} inside a segment of thread {id}")),
            }
        };
        deferred.append(&mut self.events.queue);
        self.events.queue = deferred;

        // memory the original read before writing it in this segment, and what it wrote
        let mut wrote = HashSet::new();
        let mut expected = BTreeMap::new();
        for e in &own {
            match kind(e) {
                "memory" => memory(e),
                "foreign" => {
                    let addr = e.at("addr").hex();
                    let size = e.at("size").num() as usize;
                    let value = e.at("value").hex().to_le_bytes();
                    for k in 0..size {
                        let a = addr.wrapping_add(k as u32);
                        if e.at("write").bool() && self.ignored_writes.iter().any(|&(lo, hi)| a >= lo && a < hi) {
                            continue;
                        }
                        if e.at("write").bool() {
                            wrote.insert(a);
                            expected.insert(a, value[k]);
                        } else if !wrote.contains(&a) {
                            shared().memory.write(a, &value[k..k + 1]);
                        }
                    }
                }
                _ => {}
            }
        }

        shared().written.clear();
        self.thread(id).resume.send(resume).unwrap();
        let action = self.actions.recv().unwrap();
        SEQ.store(crossing.at("seq").num() as u64, Relaxed);

        // pointer arguments the recording holds at a call: the native code's writes there are compared with them
        let mut covered = Vec::new();
        match (kind(&crossing), &action) {
            ("call" | "import", Action::Call(target, got)) => {
                let (want_target, name) = if kind(&crossing) == "call" {
                    (crossing.at("pc").hex(), crossing.at("pc").str().to_string())
                } else {
                    (crossing.at("stub").hex(), crossing.at("name").str().to_string())
                };
                if *target != want_target {
                    fail(&format!("the original calls {name}, the native code {target:08x}"));
                }
                let want = args(&crossing);
                if got.len() > 8 || got[..] != want[..got.len()] {
                    fail(&format!("{name}: the original passes {:08x?}, the native code {got:08x?}", &want[..got.len().min(8)]));
                }
                if let Some(mem) = crossing.get("mem") {
                    for (reg, bytes) in mem.obj() {
                        let Some(want) = bytes.bytes() else { continue };
                        let at = got.get(register(reg)).copied().unwrap_or_else(|| fail(&format!("{name}: no {reg}")));
                        match self.similar.get_mut(&(want_target, reg.to_string())) {
                            Some(similar) => similar.push(&want, &shared().memory.get(at, want.len())),
                            None => compare(&format!("{name}: {reg}"), at, &want),
                        }
                        covered.push((at, at.wrapping_add(want.len() as u32)));
                    }
                }
                self.calls += 1;
                self.thread(id).open.push(Open::Call);
            }
            ("return", Action::Return(result)) => {
                let entry = crossing.at("pc");
                match (self.returns.contains(&entry.hex()), *result) {
                    (true, Some((v0, _))) if v0 != crossing.at("v").arr()[0].hex() => fail(&format!(
                        "{} returns {} in the original, {v0:08x} in the native code",
                        entry.str(),
                        crossing.at("v").arr()[0].str()
                    )),
                    (true, None) => fail(&format!("{} returns a value, the native code sets none", entry.str())),
                    (false, Some(_)) => fail(&format!("{} returns no value, the native code sets one", entry.str())),
                    _ => {}
                }
                let Some(Open::Entry(a)) = self.thread(id).open.pop() else { fail("a return from no entry") };
                for (reg, bytes) in crossing.at("mem").obj() {
                    if let Some(want) = bytes.bytes() {
                        compare(&format!("{} at return: {reg}", crossing.at("pc").str()), a[register(reg)], &want);
                    }
                }
            }
            (k, Action::Call(target, _)) => fail(&format!("the original's next crossing is a {k}, the native code calls {target:08x}")),
            (k, Action::Return(_)) => fail(&format!("the original's next crossing is a {k}, the native code returns")),
        }

        let s = shared();
        for (&a, &b) in &expected {
            let got = s.memory.get(a, 1)[0];
            if got != b {
                fail(&format!("the original writes {b:02x} at {a:08x}, the native code leaves {got:02x}"));
            }
        }
        for &a in s.written.keys() {
            if !expected.contains_key(&a) && !covered.iter().any(|&(lo, hi)| a >= lo && a < hi) {
                fail(&format!("the native code writes {a:08x}, which the original does not here"));
            }
        }
        self.writes += expected.len() as u64;
    }
}

fn memory(e: &Json) {
    let bytes = e.at("bytes").bytes().unwrap_or_else(|| fail("memory event without bytes"));
    shared().memory.write(e.at("addr").hex(), &bytes);
}

fn compare(what: &str, at: u32, want: &[u8]) {
    let got = shared().memory.get(at, want.len());
    let differing: Vec<usize> = (0..want.len()).filter(|&k| got[k] != want[k]).collect();
    if let Some(&first) = differing.first() {
        let shown: Vec<String> = differing
            .iter()
            .take(8)
            .map(|&k| format!("{k}: {} / {}", want[k], got[k]))
            .collect();
        fail(&format!(
            "{what} at {at:08x}: {} of {} bytes differ, first at byte {first}; original / native per byte: {}",
            differing.len(),
            want.len(),
            shown.join(", ")
        ));
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    if argv.len() != 3 {
        eprintln!("usage: bench CUT.json RECORDING_DIR");
        std::process::exit(2);
    }
    let text = std::fs::read_to_string(&argv[1]).unwrap_or_else(|e| fail(&format!("cannot read {}: {e}", argv[1])));
    let cut = Json::parse(&text).unwrap_or_else(|e| fail(&format!("{}: {e}", argv[1])));

    let mut memory = Memory::default();
    let mut data = Vec::new();
    for range in cut.at("data").arr() {
        let (lo, hi) = (range.arr()[0].hex(), range.arr()[1].hex());
        // the cut's data lies in .bss: zero before the first entry
        memory.write(lo, &vec![0; (hi - lo) as usize]);
        data.push((lo, hi));
    }
    SHARED.set(Mutex::new(Shared { memory, data, written: BTreeMap::new() })).ok().unwrap();

    let path = format!("{}/events.jsonl", argv[2]);
    let file = std::fs::File::open(&path).unwrap_or_else(|e| fail(&format!("cannot read {path}: {e}")));
    let (action_sender, actions) = channel();
    let mut bench = Bench {
        events: Events { lines: BufReader::new(file).lines(), queue: VecDeque::new() },
        threads: HashMap::new(),
        actions,
        action_sender,
        helpers: cut.at("helpers").arr().iter().map(Json::hex).collect(),
        imports: cut.at("imports").arr().iter().map(|n| n.str().to_string()).collect(),
        returns: cut.at("returns").arr().iter().map(Json::hex).collect(),
        ignored_writes: cut.at("ignored_writes").arr().iter().map(|r| (r.arr()[0].hex(), r.arr()[1].hex())).collect(),
        similar: cut
            .at("similar")
            .obj()
            .iter()
            .flat_map(|(target, regs)| {
                let target = u32::from_str_radix(target, 16).unwrap_or_else(|e| fail(&format!("similar: {target}: {e}")));
                regs.obj().iter().map(move |(reg, s)| {
                    let limit = |key| s.at(key).num() as f64;
                    let similar = Similar::new(s.at("lag").num() as usize, [limit("loudness_db"), limit("band_db"), limit("treble_db")]);
                    ((target, reg.to_string()), similar)
                })
            })
            .collect(),
        entries: 0,
        calls: 0,
        writes: 0,
    };
    bench.run();
    std::process::exit(0);
}

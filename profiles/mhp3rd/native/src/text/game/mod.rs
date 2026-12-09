//! The game's side of the text engine: its entries, its memory and the original code the engine's draws still use.

mod cells;
mod context;
mod format;
mod measure;
mod trace;

use crate::text::{Align, Draw};
use cells::CELL_BASELINE;
use context::{Context, Shadow, COLOURS, QUEUE_LAYERS};
use format::Args;
use measure::At;
use crate::seam::{self, arg, read_u32, set_return, stack_arg, Quad};
use crate::{frame_list, glyphs};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

fn fail(message: &str) -> ! {
    eprintln!("ERROR: text: {message}");
    std::process::exit(1)
}

pub const ENTRIES: &[u32] = &[
    BEGIN_FRAME, SET_CELL, SET_POS, SET_QUEUE, SET_COLOUR, SET_LINE_HEIGHT, CLASS, WIDTH, APPEND, APPEND_AT, APPEND_AT_COLOURED,
    APPEND_GRID, CHARS, LIST_WIDTH, CHARS_CENTRED, FIRST_LINE, LINE_COUNT, FULL_WIDTH, FONT_ALLOC, FONT_FREE, INIT, FIRST_LINE_WIDTH,
    TILDE_WIDTH, CHAR_AT, PRINT_COLOURED, SHADOW, SHADOW_RIGHT, SHADOW_CENTRED, SHADOW_CENTRED_LINES, PRINT_PLAIN, PRINT_TILDE,
    PRINT_TILDE_COLOURED, PRINT_TILDE_AT, LINES_RIGHT, LINES_CENTRED, LINES_CENTRED_BOTH, CONSTRUCTOR, DRAW_NOW, DRAW_UI,
    DRAW_UI_CENTRED, DRAW_FRAME,
];

const BEGIN_FRAME: u32 = 0x088e8950;
const SET_CELL: u32 = 0x088e8aa8;
const SET_POS: u32 = 0x088e8ac0;
const SET_QUEUE: u32 = 0x088e8ad0;
const SET_COLOUR: u32 = 0x088e8b00;
const SET_LINE_HEIGHT: u32 = 0x088e8b0c;
const CLASS: u32 = 0x088e8b18;
const WIDTH: u32 = 0x088e8bc8;
const APPEND: u32 = 0x088e8dd0;
const APPEND_AT: u32 = 0x088e8ee8;
const APPEND_AT_COLOURED: u32 = 0x088e8f30;
const APPEND_GRID: u32 = 0x088e8f94;
const CHARS: u32 = 0x088e90f8;
const LIST_WIDTH: u32 = 0x088e9258;
const CHARS_CENTRED: u32 = 0x088e9318;
const FIRST_LINE: u32 = 0x088e952c;
const LINE_COUNT: u32 = 0x088e9618;
const FULL_WIDTH: u32 = 0x088e97a0;
/// The memory callbacks of the font library, which no longer exists.
const FONT_ALLOC: u32 = 0x088e9cc4;
const FONT_FREE: u32 = 0x088e9d28;
const INIT: u32 = 0x088ea8d0;
const FIRST_LINE_WIDTH: u32 = 0x088eb07c;
const TILDE_WIDTH: u32 = 0x088eb25c;
const CHAR_AT: u32 = 0x088eb40c;
const PRINT_COLOURED: u32 = 0x088ebf0c;
const SHADOW: u32 = 0x088ec060;
const SHADOW_RIGHT: u32 = 0x088ec0f8;
const SHADOW_CENTRED: u32 = 0x088ec1f0;
const SHADOW_CENTRED_LINES: u32 = 0x088ec2ec;
const PRINT_PLAIN: u32 = 0x088ec3e0;
const PRINT_TILDE: u32 = 0x088ec63c;
const PRINT_TILDE_COLOURED: u32 = 0x088ecb74;
const PRINT_TILDE_AT: u32 = 0x088ecc38;
const LINES_RIGHT: u32 = 0x088ecce4;
const LINES_CENTRED: u32 = 0x088ecd9c;
const LINES_CENTRED_BOTH: u32 = 0x088ece58;
const CONSTRUCTOR: u32 = 0x088ed368;
const DRAW_NOW: u32 = 0x088ed51c;
const DRAW_UI: u32 = 0x088edd90;
const DRAW_UI_CENTRED: u32 = 0x088edf38;
const DRAW_FRAME: u32 = 0x088ee410;

/// The colour table: `GAME_COLOURS` words, the rest of the engine's table stays 0.
const COLOUR_TABLE: u32 = 0x0896da34;
const GAME_COLOURS: usize = 59;
/// The icon draw of the UI library: (graphics object, x, y, sprite, layer, -1).
const DRAW_ICON: u32 = 0x08900970;
/// Per icon id: the offset of its sprite (two s16) and the UI sprite (a word).
const ICON_OFFSETS: u32 = 0x089f383c;
const ICON_SPRITES: u32 = 0x089f3894;
/// The pointer to the UI library's graphics object, the layer it draws into, and the call that ends an immediate draw.
const UI_GRAPHICS: u32 = 0x09ff1dfc;
const UI_LAYER: u32 = 0x088fcfb4;
const UI_END_TEXT: u32 = 0x088fcafc;
/// compat: the original text left linear filtering and alpha test NOTEQUAL 0 set, which UI packets after it use.
/// A GE packet of those two commands, in the cut's own static memory, follows each glyph batch.
const COMPAT_STATE: u32 = 0x09ee2350;
const COMPAT_COMMANDS: [u32; 2] = [0xc600_0101, 0xdbff_0003];
/// Bytes read from a guest string at a time.
const CHUNK: usize = 16;

static TEXT: Mutex<Option<Context>> = Mutex::new(None);
/// The layer of the last queue a frame drew, which the UI library's layers above the queues keep drawing into.
static LAST_QUEUE_LAYER: AtomicU8 = AtomicU8::new(QUEUE_LAYERS[0]);

pub fn enter(entry: u32) {
    match entry {
        BEGIN_FRAME => with(Context::begin_frame),
        SET_CELL => with(|t| t.set_cell(arg(1) as u8, arg(2) as u8)),
        SET_POS => with(|t| t.set_pos(arg(1) as i16, arg(2) as i16)),
        SET_QUEUE => with(|t| t.set_queue(arg(1) as i8)),
        SET_COLOUR => with(|t| t.colour = arg(1) as u8),
        SET_LINE_HEIGHT => with(|t| t.line_height = arg(1) as u8),
        CLASS => set_return(measure::class(char_of(arg(1) as u16)) as u32, 0),
        WIDTH => set_return(measure::width_chars(&string(arg(1))) as u32, 0),
        APPEND => queue(|t| t.append(&list(arg(1)))),
        APPEND_AT => queue(|t| {
            t.set_pos(arg(1) as i16, arg(2) as i16);
            t.append(&list(arg(3)));
        }),
        APPEND_AT_COLOURED => queue(|t| {
            t.set_pos(arg(1) as i16, arg(2) as i16);
            t.colour = arg(3) as u8;
            t.append(&list(arg(4)));
        }),
        APPEND_GRID => queue(|t| {
            let (list, colour) = (list(arg(3)), arg(4) as u8);
            t.append_grid(arg(1) as i16, arg(2) as i16, &list, colour, arg(5) as u8, arg(6) as u8, arg(7) as i16, stack_arg(0) as i16);
        }),
        CHARS | CHARS_CENTRED => {
            let list = list(arg(7));
            let last = queue(|t| {
                t.draw_chars(t.layer, arg(1) as i16, arg(2) as i16, arg(3) as u8, arg(4) as u8, arg(5) as u8, arg(6) as u8, &list, entry == CHARS_CENTRED);
                t.pen.0 as i32 + arg(4) as u8 as i32
            });
            if !list.is_empty() {
                set_return(last as u32, 0);
            }
        }
        LIST_WIDTH => set_return(measure::list_width(arg(1) as u8, arg(2) as u8, &list(arg(3))) as u32, 0),
        FIRST_LINE => {
            let src = string(arg(1));
            let (line, next) = measure::split_line(&src);
            let mut out = line.to_vec();
            out.push(0);
            seam::write(arg(2), &out);
            set_return(next.map_or(0, |n| arg(1) + n as u32), 0);
        }
        LINE_COUNT => set_return(measure::line_count(&string(arg(1))) as u32, 0),
        FULL_WIDTH => {
            let mut out = measure::fullwidth(&string(arg(1)));
            out.push(0);
            seam::write(arg(2), &out);
        }
        FONT_ALLOC | FONT_FREE => fail(&format!("the font library's callback {entry:08x} is entered")),
        INIT => {
            with(|t| {
                for (i, colour) in t.colours.iter_mut().take(GAME_COLOURS).enumerate() {
                    *colour = read_u32(COLOUR_TABLE + 4 * i as u32);
                }
                t.begin_frame();
            });
            for (i, command) in COMPAT_COMMANDS.iter().enumerate() {
                seam::write_u32(COMPAT_STATE + 4 * i as u32, *command);
            }
            set_return(0, 0);
        }
        FIRST_LINE_WIDTH => set_return(measure::first_line_width(&string(arg(1))) as u32, 0),
        TILDE_WIDTH => set_return(measure::text_width(&string(arg(1))) as u32, 0),
        CHAR_AT => {
            let text = string(arg(3));
            let (found, used) = measure::char_at(arg(1) as i16, &text);
            let (status, mut out) = match found {
                At::Half(c) => (0, c.to_string().into_bytes()),
                At::Full(c) => (1, c.to_string().into_bytes()),
                At::Icon(id) => (2, vec![id]),
                At::End => (4, vec![]),
            };
            out.push(0);
            seam::write(arg(2), &out);
            seam::write(arg(4), &(arg(3) + used as u32).to_le_bytes());
            set_return(status, 0);
        }
        PRINT_COLOURED => queue(|t| {
            t.set_pos(arg(1) as i16, arg(2) as i16);
            t.colour = arg(3) as u8;
            let fmt = string(arg(4));
            t.print(&fmt, &mut Args { word: &mut || arg(5), string: &string }, false);
        }),
        SHADOW | SHADOW_RIGHT | SHADOW_CENTRED => {
            let align = if entry == SHADOW { Align::Left } else if entry == SHADOW_RIGHT { Align::Right } else { Align::Centre };
            let v0 = lines(align, None, 5, shadow(arg(3), arg(4), arg(6), arg(7)));
            if entry != SHADOW {
                set_return(v0, 0);
            }
        }
        SHADOW_CENTRED_LINES => {
            let v0 = lines(Align::Centre, Some(arg(3) as i32), 6, shadow(arg(4), arg(5), arg(7), stack_arg(0)));
            set_return(v0, 0);
        }
        PRINT_PLAIN | PRINT_TILDE_AT => queue(|t| {
            t.set_pos(arg(1) as i16, arg(2) as i16);
            let fmt = string(arg(3));
            with_words(4, |args| t.print(&fmt, args, entry == PRINT_TILDE_AT));
        }),
        PRINT_TILDE => queue(|t| t.print_tilde(&string(arg(2)), arg(1) as i16 as i32)),
        PRINT_TILDE_COLOURED => queue(|t| {
            t.set_pos(arg(1) as i16, arg(2) as i16);
            t.colour = arg(3) as u8;
            let fmt = string(arg(4));
            with_words(5, |args| t.print(&fmt, args, true));
        }),
        LINES_RIGHT => set_return(lines(Align::Right, None, 3, None), 0),
        LINES_CENTRED => set_return(lines(Align::Centre, None, 3, None), 0),
        LINES_CENTRED_BOTH => set_return(lines(Align::Centre, Some(arg(3) as i32), 4, None), 0),
        CONSTRUCTOR => {}
        DRAW_NOW => drawn_at_once(|t| {
            let list = list(arg(5));
            t.draw_now(arg(4) as u8, arg(1) as i16, arg(2) as i16, arg(3) as u8, &list);
        }),
        DRAW_UI | DRAW_UI_CENTRED => {
            let graphics = read_u32(UI_GRAPHICS);
            let layer = ui_layer(seam::call(UI_LAYER, &[graphics]).0);
            drawn_at_once(|t| {
                let list = list(arg(7));
                t.draw_chars(layer, arg(1) as i16, arg(2) as i16, arg(3) as u8, arg(4) as u8, arg(5) as u8, arg(6) as u8, &list, entry == DRAW_UI_CENTRED);
            });
            seam::call(UI_END_TEXT, &[graphics, 0]);
        }
        DRAW_FRAME => {
            let draws = with(|t| {
                if let Some(layer) = t.lines.iter().map(|l| l.layer).max() {
                    LAST_QUEUE_LAYER.store(layer, Relaxed);
                }
                trace::lines(&t.lines, &t.colours);
                t.draw()
            });
            draw(draws);
        }
        _ => fail(&format!("no native code for entry {entry:08x}")),
    }
}

/// The engine starts like the game's zeroed context: the UI library sets cell and queue before the init entry runs.
fn with<R>(f: impl FnOnce(&mut Context) -> R) -> R {
    f(TEXT.lock().unwrap().get_or_insert_with(|| Context::new([0; COLOURS])))
}

/// `with` for the entries that queue lines: the lines are tagged with the HUD part of the guest call.
fn queue<R>(f: impl FnOnce(&mut Context) -> R) -> R {
    with(|t| {
        t.group = seam::hud_part();
        f(t)
    })
}

fn char_of(code: u16) -> char {
    char::from_u32(code as u32).unwrap_or_else(|| fail(&format!("the code {code:#06x} is no character")))
}

/// The NUL-terminated bytes at `address`.
fn string(address: u32) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let mut chunk = [0; CHUNK];
        seam::read(address + out.len() as u32, &mut chunk);
        if let Some(end) = chunk.iter().position(|&b| b == 0) {
            out.extend(&chunk[..end]);
            return out;
        }
        out.extend(chunk);
    }
}

/// The NUL-terminated list of 16-bit codes at `address`.
fn list(address: u32) -> Vec<char> {
    let mut out = Vec::new();
    loop {
        let mut code = [0; 2];
        seam::read(address + 2 * out.len() as u32, &mut code);
        match u16::from_le_bytes(code) {
            0 => return out,
            code => out.push(char_of(code)),
        }
    }
}

/// Runs `f` with the arguments of a format: from argument register `first` on, then the stack.
fn with_words<R>(first: u32, f: impl FnOnce(&mut Args) -> R) -> R {
    let mut next = first;
    let mut word = || {
        next += 1;
        if next <= 8 { arg(next - 1) } else { stack_arg(next - 9) }
    };
    f(&mut Args { word: &mut word, string: &string })
}

fn shadow(colour: u32, colour2: u32, dx: u32, dy: u32) -> Option<Shadow> {
    Some(Shadow { colour: colour as u8, colour2: colour2 as u8, dx: dx as i16, dy: dy as i16 })
}

/// The multi-line prints at (a1, a2) of the text in register `text`; returns the y after the last line.
fn lines(align: Align, vcentre: Option<i32>, text: u32, shadow: Option<Shadow>) -> u32 {
    let text = string(arg(text));
    queue(|t| with_words(4, |args| t.print_lines(arg(1) as i16, arg(2) as i16, align, vcentre, shadow, &text, args)) as u32)
}

/// The layer of the text queue the UI library's layer `v` draws into.
fn ui_layer(v: u32) -> u8 {
    match v {
        0..=3 => QUEUE_LAYERS[0],
        4..=8 => QUEUE_LAYERS[v as usize - 3],
        9 | 10 => QUEUE_LAYERS[6],
        _ => LAST_QUEUE_LAYER.load(Relaxed),
    }
}

/// Draws what `f` adds to the engine's lines now, not with the frame's.
fn drawn_at_once(f: impl FnOnce(&mut Context)) {
    let draws = queue(|t| {
        let first = t.lines.len();
        f(t);
        let lines = t.lines.split_off(first);
        trace::lines(&lines, &t.colours);
        cells::draw(&lines, &t.colours)
    });
    draw(draws);
}

/// Files the glyphs as quads and the icons through the UI library, in order.
fn draw(draws: Vec<Draw>) {
    let mut batch: Option<(u8, u32, u8, Vec<Quad>)> = None;
    for d in draws {
        match d {
            Draw::Glyph(g) => {
                let Some((page, quad)) = glyphs::quad(g.c, g.x, g.y, g.px, g.x_scale, g.colour) else { continue };
                match &mut batch {
                    Some((layer, at, group, quads)) if (*layer, *at, *group) == (g.layer, page, g.group) => quads.push(quad),
                    _ => {
                        file(batch.take());
                        batch = Some((g.layer, page, g.group, vec![quad]));
                    }
                }
            }
            Draw::Icon(i) => {
                file(batch.take());
                let (x, y) = (i.x.round() as i32, (i.y - i.height * CELL_BASELINE).round() as i32);
                let offset = read_u32(ICON_OFFSETS + 4 * i.id);
                let (dx, dy) = (offset as i16 as i32, (offset >> 16) as i16 as i32);
                let sprite = read_u32(ICON_SPRITES + 4 * i.id);
                let args = [read_u32(UI_GRAPHICS), (x + dx) as u32, (y + dy) as u32, sprite, i.layer as u32, u32::MAX];
                frame_list::game::filed_as(i.group, || seam::call(DRAW_ICON, &args));
            }
        }
    }
    file(batch);
}

fn file(batch: Option<(u8, u32, u8, Vec<Quad>)>) {
    if let Some((layer, page, group, quads)) = batch {
        frame_list::file_quads(layer, page, group, quads);
        frame_list::file_packet(layer, [COMPAT_STATE, COMPAT_STATE + 4 * COMPAT_COMMANDS.len() as u32]);
    }
}

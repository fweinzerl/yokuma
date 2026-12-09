//! The guest's text context: pen, cell, colour and queue, and the lines the game's text calls make of it.

use super::cells::{self, Item, Line};
use super::format::{self, Args};
use super::measure::{self, class, decode, Tag};
use crate::text::{Align, Draw};

pub const COLOURS: usize = 75;
const RESET_CELL: u8 = 20;
pub const QUEUE_LAYERS: [u8; 7] = [11, 12, 13, 14, 15, 16, 18];

pub struct Shadow {
    pub colour: u8,
    pub colour2: u8,
    pub dx: i16,
    pub dy: i16,
}

pub struct Context {
    pub pen: (i16, i16),
    pub cell: (u8, u8),
    pub colour: u8,
    pub layer: u8,
    pub group: u8,
    pub line_height: u8,
    pub lines: Vec<Line>,
    pub colours: [u32; COLOURS],
}

impl Context {
    pub fn new(colours: [u32; COLOURS]) -> Self {
        let mut text = Context { pen: (0, 0), cell: (0, 0), colour: 0, layer: 0, group: 0, line_height: 0, lines: Vec::new(), colours };
        text.begin_frame();
        text
    }

    pub fn begin_frame(&mut self) {
        self.lines.clear();
        self.pen = (0, 0);
        self.cell = (RESET_CELL, RESET_CELL);
        self.line_height = RESET_CELL;
        self.colour = 0;
        self.layer = QUEUE_LAYERS[0];
    }

    pub fn set_cell(&mut self, w: u8, h: u8) {
        self.cell = (w, h);
        self.line_height = h;
    }

    pub fn set_pos(&mut self, x: i16, y: i16) {
        self.pen = (x, y);
    }

    pub fn set_queue(&mut self, q: i8) {
        self.layer = QUEUE_LAYERS[q.clamp(0, QUEUE_LAYERS.len() as i8 - 1) as usize];
    }

    fn push(&mut self, layer: u8, anchor: (i16, i16), items: Vec<Item>) {
        if !items.is_empty() {
            self.lines.push(Line { layer, group: self.group, anchor, align: Align::Left, cell: self.cell, shadow: None, items });
        }
    }

    fn flush(&mut self, items: &mut Vec<Item>, run: &mut Vec<char>) {
        if !run.is_empty() {
            items.push(Item::Run { colour: self.colour, chars: std::mem::take(run) });
        }
    }

    /// One line per `\n`-separated part of `chars`, in the queue's layer.
    fn place(&mut self, layer: u8, at: (i16, i16), colour: u8, chars: &[char]) {
        let mut y = at.1 as i32;
        for part in chars.split(|&c| c == '\n') {
            let items = if part.is_empty() { vec![] } else { vec![Item::Run { colour, chars: part.to_vec() }] };
            self.push(layer, (at.0, y as i16), items);
            y += self.line_height as i32;
        }
    }

    pub fn append(&mut self, chars: &[char]) {
        self.place(self.layer, self.pen, self.colour, chars);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn append_grid(&mut self, x: i16, y: i16, list: &[char], colour: u8, cw: u8, ch: u8, cols: i16, rows: i16) {
        self.colour = colour;
        self.set_cell(cw, ch);
        let n = cols as i32 * rows as i32;
        if n <= 0 {
            return;
        }
        for (i, &c) in list.iter().take(n as usize).enumerate() {
            let i = i as i32;
            self.set_pos((x as i32 + i % cols as i32 * cw as i32) as i16, (y as i32 + i / cols as i32 * ch as i32) as i16);
            self.append(&[c]);
        }
    }

    /// Characters with a cell of their own, each at its own advance; also the centred variant.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_chars(&mut self, layer: u8, mut x: i16, y: i16, colour: u8, wfull: u8, whalf: u8, h: u8, list: &[char], centred: bool) {
        if centred {
            x = (x as f32 - measure::list_width(wfull, whalf, list) as f32 / 2.0) as i32 as i16;
        }
        self.colour = colour;
        for &c in list {
            let full = class(c) == 0;
            self.set_cell(if full { wfull } else { whalf }, h);
            self.set_pos(x, y);
            self.place(layer, self.pen, colour, &[c]);
            x = (x as i32 + if full { wfull as i32 } else { whalf as i32 >> 1 }) as i16;
        }
    }

    /// A line placed directly in `layer`; a `\n` is an advance, not a break.
    pub fn draw_now(&mut self, layer: u8, x: i16, y: i16, colour: u8, chars: &[char]) {
        self.push(layer, (x, y), vec![Item::Run { colour, chars: chars.to_vec() }]);
    }

    pub fn print(&mut self, fmt: &[u8], args: &mut Args, tilde: bool) {
        let text = format::format(fmt, args);
        if tilde {
            self.print_tilde(&text, -1);
        } else {
            self.append(&decode(&text));
        }
    }

    /// Context with `~` sequences at the pen; a positive `budget` cuts it after that many visible characters.
    pub fn print_tilde(&mut self, text: &[u8], budget: i32) {
        let base_x = self.pen.0 as i32;
        let (mut x, mut y, mut line_y) = (base_x, self.pen.1 as i32, self.pen.1 as i32);
        let mut left = (budget > 0).then_some(budget);
        let (mut items, mut run) = (Vec::new(), Vec::new());
        let (mut input, mut i, mut raw, mut literal) = (text.to_vec(), 0, false, false);
        while i < input.len() && left != Some(0) {
            let b = input[i];
            if b == b'~' && !literal {
                if raw {
                    if input.get(i + 1) == Some(&b'%') {
                        raw = false;
                        i += 2;
                        continue;
                    }
                } else {
                    let (tag, digits) = measure::tag(&input, i);
                    self.pen = (x as i16, y as i16);
                    match tag {
                        Tag::Colour(n) => {
                            self.flush(&mut items, &mut run);
                            self.colour = n;
                            i += 2 + digits;
                        }
                        Tag::Icon(id) => {
                            self.flush(&mut items, &mut run);
                            items.push(Item::Icon { id });
                            x += self.cell.0 as i32;
                            self.pen = (x as i16, y as i16);
                            left = left.map(|n| n - 1);
                            i += 2 + digits;
                        }
                        Tag::Insert(n) => {
                            input.splice(i..(i + 2 + digits).min(input.len()), measure::expansion(n));
                        }
                        Tag::Raw => {
                            raw = true;
                            i += 2;
                        }
                        Tag::Pair | Tag::Other => {
                            literal = true;
                            i += 1;
                        }
                    }
                    continue;
                }
            }
            literal = false;
            if b == b'\n' {
                self.flush(&mut items, &mut run);
                self.push(self.layer, (base_x as i16, line_y as i16), std::mem::take(&mut items));
                (x, y) = (base_x, y + self.line_height as i32);
                line_y = y;
                self.pen = (x as i16, y as i16);
                i += 1;
                continue;
            }
            let (c, n) = measure::decode_at(&input, i);
            i += n;
            run.push(c);
            x += if class(c) != 0 { self.cell.0 as i32 >> 1 } else { self.cell.0 as i32 };
            left = left.map(|n| n - 1);
        }
        self.flush(&mut items, &mut run);
        self.push(self.layer, (base_x as i16, line_y as i16), items);
    }

    /// `text` split at `\n`, each line aligned around `x`; returns the y after the last line.
    #[allow(clippy::too_many_arguments)]
    pub fn print_lines(&mut self, x: i16, y: i16, align: Align, vcentre: Option<i32>, shadow: Option<Shadow>, text: &[u8], args: &mut Args) -> i32 {
        let lh = self.line_height as i32;
        let mut y = y as i32;
        if let Some(n) = vcentre {
            let rem = n - measure::line_count(text);
            y = (y + rem / 2 * lh + lh * (rem % 2) / 2) as i16 as i32;
        }
        let mut rest = text;
        loop {
            let (line, next) = measure::split_line(rest);
            let first = self.lines.len();
            match &shadow {
                Some(s) => {
                    self.colour = s.colour2;
                    self.set_pos(x, y as i16);
                    self.append(&decode(line));
                }
                None => {
                    self.set_pos(x, y as i16);
                    self.print(line, args, true);
                }
            }
            for line in &mut self.lines[first..] {
                line.align = align;
                line.shadow = shadow.as_ref().map(|s| (s.colour, s.dx, s.dy));
            }
            y = (y + lh) as i16 as i32;
            match next {
                Some(n) => rest = &rest[n..],
                None => return y,
            }
        }
    }

    pub fn draw(&self) -> Vec<Draw> {
        cells::draw(&self.lines, &self.colours)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::fail;

    fn text() -> Context {
        Context::new(std::array::from_fn(|i| 0xff00_0000 | i as u32))
    }

    fn run(colour: u8, s: &str) -> Item {
        Item::Run { colour, chars: s.chars().collect() }
    }

    fn print(t: &mut Context, s: &str, tilde: bool) {
        t.print(s.as_bytes(), &mut Args { word: &mut || fail("no argument"), string: &|_| fail("no string") }, tilde);
    }

    fn lines(t: &mut Context, x: i16, y: i16, align: Align, vcentre: Option<i32>, shadow: Option<Shadow>, s: &str) -> i32 {
        let mut word = || 0;
        let string = |_: u32| Vec::new();
        t.print_lines(x, y, align, vcentre, shadow, s.as_bytes(), &mut Args { word: &mut word, string: &string })
    }

    #[test]
    fn begin_frame_restores_the_reset_values() {
        let mut t = text();
        t.set_pos(5, 6);
        t.set_cell(14, 15);
        t.colour = 9;
        t.set_queue(3);
        t.append(&['a']);
        t.begin_frame();
        assert_eq!((t.pen, t.cell, t.line_height, t.colour, t.layer, t.lines.len()), ((0, 0), (20, 20), 20, 0, 11, 0));
    }

    #[test]
    fn set_cell_sets_the_line_height() {
        let mut t = text();
        t.set_cell(14, 15);
        assert_eq!((t.cell, t.line_height), ((14, 15), 15));
    }

    #[test]
    fn the_queue_is_clamped_and_mapped_to_a_layer() {
        let mut t = text();
        let layers: Vec<u8> = [-128, -1, 0, 1, 2, 3, 4, 5, 6, 7, 127]
            .map(|q| {
                t.set_queue(q);
                t.layer
            })
            .to_vec();
        assert_eq!(layers, [11, 11, 11, 12, 13, 14, 15, 16, 18, 18, 18]);
    }

    #[test]
    fn append_makes_one_left_aligned_line_with_the_current_state() {
        let mut t = text();
        t.set_pos(3, 4);
        t.colour = 7;
        t.set_cell(14, 14);
        t.append(&['a', 'b']);
        assert_eq!(t.lines, [Line { layer: 11, group: 0, anchor: (3, 4), align: Align::Left, cell: (14, 14), shadow: None, items: vec![run(7, "ab")] }]);
    }

    #[test]
    fn append_breaks_lines_at_newlines() {
        let mut t = text();
        t.set_pos(3, 4);
        t.set_cell(14, 16);
        t.append(&['a', '\n', '\n', 'b']);
        let at: Vec<_> = t.lines.iter().map(|l| l.anchor).collect();
        assert_eq!(at, [(3, 4), (3, 36)]);
    }

    #[test]
    fn the_grid_places_one_character_per_cell() {
        let mut t = text();
        t.append_grid(10, 20, &['a', 'b', 'c', 'd', 'e'], 4, 12, 14, 2, 2);
        let at: Vec<_> = t.lines.iter().map(|l| l.anchor).collect();
        assert_eq!(at, [(10, 20), (22, 20), (10, 34), (22, 34)]);
        assert_eq!((t.colour, t.cell, t.pen), (4, (12, 14), (22, 34)));
        t.begin_frame();
        t.append_grid(0, 0, &['a'], 0, 12, 14, 0, 5);
        assert!(t.lines.is_empty());
    }

    #[test]
    fn per_character_draws_advance_by_class() {
        let mut t = text();
        t.draw_chars(13, 100, 50, 2, 18, 14, 16, &['a', 'あ', 'b'], false);
        let at: Vec<_> = t.lines.iter().map(|l| (l.layer, l.anchor, l.cell)).collect();
        assert_eq!(at, [(13, (100, 50), (14, 16)), (13, (107, 50), (18, 16)), (13, (125, 50), (14, 16))]);
        t.begin_frame();
        t.draw_chars(13, 100, 50, 2, 18, 14, 16, &['a', 'あ', 'b'], true);
        assert_eq!(t.lines[0].anchor.0, 100 - (7 + 18 + 7) / 2);
    }

    #[test]
    fn draw_now_keeps_newlines_in_the_run() {
        let mut t = text();
        t.draw_now(17, 1, 2, 3, &['a', '\n', 'b']);
        assert_eq!(t.lines[0].layer, 17);
        assert_eq!(t.lines[0].items, [run(3, "a\nb")]);
    }

    #[test]
    fn print_formats_and_only_the_tilde_variant_reads_tilde() {
        let mut t = text();
        t.set_queue(1);
        print(&mut t, "a%%~C01b", false);
        assert_eq!(t.lines[0].items, [run(0, "a%~C01b")]);
        print(&mut t, "a~C01b", true);
        assert_eq!(t.lines[1].items, [run(0, "a"), run(1, "b")]);
        assert_eq!(t.lines[1].layer, 12);
    }

    #[test]
    fn the_colour_tag_persists_after_the_call() {
        let mut t = text();
        print(&mut t, "~C05x", true);
        assert_eq!(t.colour, 5);
        print(&mut t, "y", true);
        assert_eq!(t.lines[1].items, [run(5, "y")]);
    }

    #[test]
    fn the_icon_tag_adds_an_item_and_moves_the_pen() {
        let mut t = text();
        t.set_cell(14, 14);
        t.set_pos(10, 20);
        print(&mut t, "a~B04b", true);
        assert_eq!(t.lines[0].items, [run(0, "a"), Item::Icon { id: 4 }, run(0, "b")]);
        assert_eq!(t.pen, (10 + 7 + 14, 20));
    }

    #[test]
    fn the_insert_tag_splices_full_width_digits() {
        let mut t = text();
        print(&mut t, "x~A02~A09y", true);
        assert_eq!(t.lines[0].items, [run(0, "x０y")]);
    }

    #[test]
    fn raw_regions_and_unknown_tags() {
        let mut t = text();
        t.print_tilde(b"~%~C01~%~C02a~~b~qc~", -1);
        assert_eq!(t.lines[0].items, [run(0, "~C01"), run(2, "a~bqc")]);
    }

    #[test]
    fn raw_regions_survive_formatting() {
        let mut t = text();
        print(&mut t, "~%~C01~%x%%", true);
        assert_eq!(t.lines[0].items, [run(0, "~C01x%")]);
    }

    #[test]
    fn a_newline_starts_a_line_at_the_base_x() {
        let mut t = text();
        t.set_cell(14, 16);
        t.set_pos(10, 20);
        print(&mut t, "a\n\nb", true);
        let at: Vec<_> = t.lines.iter().map(|l| l.anchor).collect();
        assert_eq!(at, [(10, 20), (10, 52)]);
        assert_eq!(t.pen, (10, 52));
    }

    #[test]
    fn the_budget_cuts_the_text_after_that_many_visible_characters() {
        let mut t = text();
        t.print_tilde(b"~C01ab~B02cd", 3);
        assert_eq!(t.lines[0].items, [run(1, "ab"), Item::Icon { id: 2 }]);
        t.print_tilde("あ\nb".as_bytes(), 2);
        assert_eq!(t.lines[1].items, [run(1, "あ")]);
        assert_eq!(t.lines[2].items, [run(1, "b")]);
        t.print_tilde(b"abc", 0);
        assert_eq!(t.lines[3].items, [run(1, "abc")]);
    }

    #[test]
    fn print_lines_returns_the_y_after_an_extra_empty_line() {
        let mut t = text();
        t.set_cell(14, 16);
        assert_eq!(lines(&mut t, 100, 10, Align::Centre, None, None, "a\nb\n"), 10 + 3 * 16);
        assert_eq!(t.lines.len(), 2);
        assert!(t.lines.iter().all(|l| l.align == Align::Centre && l.anchor.0 == 100));
        assert_eq!(t.lines[1].anchor, (100, 26));
    }

    #[test]
    fn vertical_centring_splits_the_remainder() {
        let mut t = text();
        t.set_cell(14, 16);
        lines(&mut t, 0, 100, Align::Centre, Some(4), None, "a\nb");
        assert_eq!(t.lines[0].anchor.1, 100 + 16);
        t.begin_frame();
        t.set_cell(14, 16);
        lines(&mut t, 0, 100, Align::Centre, Some(5), None, "a\nb");
        assert_eq!(t.lines[0].anchor.1, 100 + 16 + 8);
    }

    #[test]
    fn a_shadow_line_carries_its_shadow_and_draws_in_the_second_colour() {
        let mut t = text();
        lines(&mut t, 50, 60, Align::Right, None, Some(Shadow { colour: 1, colour2: 2, dx: 1, dy: 2 }), "a~C03");
        assert_eq!(t.lines.len(), 1);
        let l = &t.lines[0];
        assert_eq!((l.anchor, &l.items, l.align, l.shadow), ((50, 60), &vec![run(2, "a~C03")], Align::Right, Some((1, 1, 2))));
        assert_eq!((t.pen, t.colour), ((50, 60), 2));
    }
}

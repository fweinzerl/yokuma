//! A line's cell layout, which the game's boxes are sized by, its conversion to engine blocks and the metric between the two.

use super::{fail, measure};
use crate::text::{self, Align, Draw};

// The product draws the font at 17.0188 px em in a 20 px cell with the baseline 15 px down; the shares of the cell height.
pub const CELL_EM: f32 = 17.0188 / 20.0;
pub const CELL_BASELINE: f32 = 15.0 / 20.0;
const ANCHOR_TOLERANCE_PX: f32 = 1.0;
const WIDTH_EPSILON_PX: f32 = 0.01;

#[derive(Debug, PartialEq)]
pub enum Item {
    Run { colour: u8, chars: Vec<char> },
    Icon { id: u8 },
}

/// What the original aligns as one: colour changes and icons split it into items, not into lines.
/// A shadow is (colour, dx, dy) of the copy drawn behind it.
#[derive(Debug, PartialEq)]
pub struct Line {
    pub layer: u8,
    pub group: u8,
    pub anchor: (i16, i16),
    pub align: Align,
    pub cell: (u8, u8),
    pub shadow: Option<(u8, i16, i16)>,
    pub items: Vec<Item>,
}

pub struct Cells {
    pub start: i32,
    pub width: f32,
    pub baseline: f32,
}

fn chars(line: &Line) -> impl Iterator<Item = char> + '_ {
    line.items.iter().flat_map(|i| match i {
        Item::Run { chars, .. } => chars.as_slice(),
        Item::Icon { .. } => &[],
    }).copied()
}

fn icon_count(line: &Line) -> usize {
    line.items.iter().filter(|i| matches!(i, Item::Icon { .. })).count()
}

/// The line's width in half cells.
fn units(line: &Line) -> i32 {
    chars(line).map(|c| if measure::class(c) == 0 { 2 } else { 1 }).sum::<i32>() + 2 * icon_count(line) as i32
}

pub fn cells(line: &Line) -> Cells {
    let ((w, h), (x, y)) = (line.cell, line.anchor);
    let product = units(line) * w as i32;
    let start = match line.align {
        Align::Left => x as i32,
        Align::Centre => (x as i32 - product / 4) as i16 as i32,
        Align::Right => (x as i32 - product / 2) as i16 as i32,
    };
    Cells { start, width: product as f32 / 2.0, baseline: y as f32 + h as f32 * CELL_BASELINE }
}

fn rgba(colours: &[u32; 75], index: u8) -> u32 {
    match colours.get(index as usize) {
        Some(&colour) => colour,
        None => fail(&format!("colour index {index} is outside the table")),
    }
}

/// The line as the engine lays it out: font size from the cell height, squeezed to the cell width.
pub fn block(line: &Line, colours: &[u32; 75]) -> text::Block {
    let ((w, h), (x, y)) = (line.cell, line.anchor);
    let items = line
        .items
        .iter()
        .map(|item| match item {
            Item::Run { colour, chars } => text::Item::Run { colour: rgba(colours, *colour), text: chars.iter().collect() },
            Item::Icon { id } => text::Item::Icon { id: *id as u32, width: w as f32, height: h as f32 },
        })
        .collect();
    text::Block {
        layer: line.layer,
        group: line.group,
        anchor: (x as f32, y as f32 + h as f32 * CELL_BASELINE),
        align: line.align,
        px: h as f32 * CELL_EM,
        max_width: Some(units(line) as f32 * w as f32 / 2.0),
        shadow: line.shadow.map(|(colour, dx, dy)| text::Shadow { colour: rgba(colours, colour), dx: dx as f32, dy: dy as f32 }),
        items,
    }
}

pub fn draw(lines: &[Line], colours: &[u32; 75]) -> Vec<Draw> {
    text::draw(&lines.iter().map(|l| block(l, colours)).collect::<Vec<_>>())
}

/// How the engine's layout of a line departs from its cell layout.
pub fn violations(line: &Line, cells: &Cells, laid: &text::Laid) -> Vec<String> {
    let mut found = Vec::new();
    let (cell_start, real_start) = (cells.start as f32, laid.start);
    let (cell_at, real_at) = match line.align {
        Align::Left => (cell_start, real_start),
        Align::Centre => (cell_start + cells.width / 2.0, real_start + laid.width / 2.0),
        Align::Right => (cell_start + cells.width, real_start + laid.width),
    };
    if (cell_at - real_at).abs() > ANCHOR_TOLERANCE_PX {
        found.push(format!("the {:?} anchor is at {cell_at} in cells and at {real_at} drawn", line.align));
    }
    if (cells.baseline - laid.baseline).abs() > ANCHOR_TOLERANCE_PX {
        found.push(format!("the baseline is at {} in cells and at {} drawn", cells.baseline, laid.baseline));
    }
    if laid.width > cells.width + WIDTH_EPSILON_PX {
        found.push(format!("the drawn width {} exceeds the cell width {}", laid.width, cells.width));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::super::context::Context;
    use super::super::Args;
    use super::*;

    fn text() -> Context {
        Context::new(std::array::from_fn(|i| 0xff00_0000 | i as u32))
    }

    fn line(s: &str, align: Align, size: u8, x: i16) -> Line {
        let mut t = text();
        t.set_cell(size, size);
        t.set_pos(x, 40);
        t.print_tilde(s.as_bytes(), -1);
        let mut line = t.lines.remove(0);
        line.align = align;
        line
    }

    fn char_line(w: u8, h: u8, chars: &[char]) -> Line {
        let mut t = text();
        t.set_cell(w, h);
        t.set_pos(100, 50);
        t.append(chars);
        t.lines.remove(0)
    }

    fn laid(line: &Line) -> text::Laid {
        text::lay_out(&block(line, &text().colours))
    }

    #[test]
    fn centre_and_right_round_toward_zero_in_cells() {
        let mut l = char_line(15, 15, &['a', 'b', 'c', 'あ']);
        l.align = Align::Centre;
        assert_eq!(cells(&l).start, 100 - 75 / 4);
        l.align = Align::Right;
        assert_eq!(cells(&l).start, 100 - 75 / 2);
        l.anchor.0 = -100;
        assert_eq!(cells(&l).start, -100 - 37);
    }

    #[test]
    fn icons_take_a_cell() {
        assert_eq!(cells(&line("a~B03b", Align::Left, 14, 10)).width, 7.0 + 14.0 + 7.0);
    }

    #[test]
    fn blocks_squeeze_to_the_cell_width_and_keep_narrow_lines() {
        let wide = line("WWWWWWWW", Align::Left, 14, 10);
        assert!((laid(&wide).width - 4.0 * 14.0).abs() < 0.01);
        let narrow = laid(&line("iiii", Align::Left, 14, 10));
        assert!(narrow.width < 28.0);
    }

    #[test]
    fn blocks_carry_layer_colour_size_and_baseline() {
        let mut t = text();
        t.set_cell(16, 16);
        t.set_queue(2);
        t.colour = 4;
        t.set_pos(5, 6);
        t.append(&['a', ' ']);
        let b = block(&t.lines[0], &t.colours);
        assert_eq!((b.layer, b.px, b.anchor), (13, 16.0 * CELL_EM, (5.0, 6.0 + 16.0 * CELL_BASELINE)));
        assert_eq!(b.items, [text::Item::Run { colour: 0xff00_0004, text: "a ".to_string() }]);
    }

    #[test]
    fn drawing_orders_by_layer_with_icons_after_their_glyphs() {
        let mut t = text();
        t.set_queue(3);
        t.append(&['x']);
        t.set_queue(1);
        t.print(b"a~B01b", &mut Args { word: &mut || 0, string: &|_| vec![] }, true);
        t.append(&['y']);
        let order: Vec<String> = t
            .draw()
            .iter()
            .map(|d| match d {
                Draw::Glyph(g) => format!("{}{}", g.layer, g.c),
                Draw::Icon(i) => format!("{}#{}", i.layer, i.id),
            })
            .collect();
        assert_eq!(order, ["12a", "12b", "12#1", "12y", "14x"]);
    }

    #[test]
    fn typical_lines_stay_within_the_metric() {
        let samples = [
            "Quest accepted",
            "ハンターランク",
            "報酬 1600z を受け取る",
            "~C02Attack~C00 up ~B01 まで",
            "Привет мир",
            "Wiiiii WWWWW",
            "ÀÉ ok~B08~B09",
        ];
        for size in [12u8, 13, 14, 16, 18, 20, 24] {
            for s in samples {
                for align in [Align::Left, Align::Centre, Align::Right] {
                    let l = line(s, align, size, 240);
                    let found = violations(&l, &cells(&l), &laid(&l));
                    assert!(found.is_empty(), "{s:?} size {size} {align:?}: {found:?}");
                }
            }
        }
    }

    #[test]
    fn the_metric_reports_a_wider_real_line() {
        let l = line("abcd", Align::Left, 14, 10);
        let mut r = laid(&l);
        r.width += 5.0;
        r.start += 3.0;
        r.baseline += 2.0;
        assert_eq!(violations(&l, &cells(&l), &r).len(), 3);
    }
}

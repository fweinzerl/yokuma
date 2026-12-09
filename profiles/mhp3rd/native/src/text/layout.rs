use super::{Align, Block, Draw, Glyph, Icon, Item};
use crate::glyphs;

pub struct Laid {
    pub start: f32,
    pub width: f32,
    pub baseline: f32,
    pub draws: Vec<Draw>,
}

fn chars(block: &Block) -> impl Iterator<Item = char> + '_ {
    block.items.iter().flat_map(|i| match i {
        Item::Run { text, .. } => text.as_str(),
        Item::Icon { .. } => "",
    }.chars())
}

/// The block's own draws: its glyphs, then its icons.
pub fn lay_out(block: &Block) -> Laid {
    let (x, y) = block.anchor;
    let glyph_width: f32 = chars(block).map(|c| glyphs::advance(c, block.px)).sum();
    let icon_width: f32 = block.items.iter().map(|i| if let Item::Icon { width, .. } = i { *width } else { 0.0 }).sum();
    let x_scale = match block.max_width {
        Some(max) if glyph_width + icon_width > max => (max - icon_width) / glyph_width,
        _ => 1.0,
    };
    let width = glyph_width * x_scale + icon_width;
    let start = match block.align {
        Align::Left => x,
        Align::Centre => x - width / 2.0,
        Align::Right => x - width,
    };
    let (mut pen, mut glyph_draws, mut icon_draws) = (start, Vec::new(), Vec::new());
    for item in &block.items {
        match item {
            Item::Run { colour, text } => {
                for c in text.chars() {
                    if !c.is_control() {
                        glyph_draws.push(Draw::Glyph(Glyph { layer: block.layer, group: block.group, c, x: pen, y, px: block.px, colour: *colour, x_scale }));
                    }
                    pen += glyphs::advance(c, block.px) * x_scale;
                }
            }
            Item::Icon { id, width, height } => {
                icon_draws.push(Draw::Icon(Icon { layer: block.layer, group: block.group, x: pen, y, id: *id, height: *height }));
                pen += width;
            }
        }
    }
    glyph_draws.extend(icon_draws);
    Laid { start, width, baseline: y, draws: glyph_draws }
}

/// The draws of all blocks, by layer and within a layer in the order the blocks were made; a shadow comes before its block.
pub fn draw(blocks: &[Block]) -> Vec<Draw> {
    let mut ordered: Vec<&Block> = blocks.iter().collect();
    ordered.sort_by_key(|b| b.layer);
    let mut out = Vec::new();
    for block in ordered {
        let laid = lay_out(block);
        if let Some(s) = &block.shadow {
            let glyphs = laid.draws.iter().filter_map(|d| match d {
                Draw::Glyph(g) => Some(Draw::Glyph(Glyph { x: g.x + s.dx, y: g.y + s.dy, colour: s.colour, ..*g })),
                Draw::Icon(_) => None,
            });
            out.extend(glyphs);
        }
        out.extend(laid.draws);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(colour: u32, text: &str) -> Item {
        Item::Run { colour, text: text.to_string() }
    }

    fn block(layer: u8, align: Align, max_width: Option<f32>, items: Vec<Item>) -> Block {
        Block { layer, group: 0, anchor: (100.0, 50.0), align, px: 14.0, max_width, shadow: None, items }
    }

    fn glyphs_of(laid: &Laid) -> Vec<Glyph> {
        laid.draws.iter().filter_map(|d| if let Draw::Glyph(g) = d { Some(*g) } else { None }).collect()
    }

    #[test]
    fn wide_lines_are_squeezed_to_the_maximum_and_narrow_ones_are_kept() {
        let wide = lay_out(&block(1, Align::Left, Some(56.0), vec![run(1, "WWWWWWWW")]));
        assert!(glyphs_of(&wide)[0].x_scale < 1.0);
        assert!((wide.width - 56.0).abs() < 0.01);
        let narrow = lay_out(&block(1, Align::Left, Some(56.0), vec![run(1, "iiii")]));
        assert_eq!(glyphs_of(&narrow)[0].x_scale, 1.0);
        assert!(narrow.width < 56.0);
        let free = lay_out(&block(1, Align::Left, None, vec![run(1, "WWWWWWWW")]));
        assert_eq!(glyphs_of(&free)[0].x_scale, 1.0);
    }

    #[test]
    fn the_anchor_is_the_left_the_middle_or_the_right_edge() {
        let at = |align| {
            let laid = lay_out(&block(1, align, None, vec![run(1, "abc")]));
            (laid.start, laid.width)
        };
        let (left, width) = at(Align::Left);
        assert_eq!((left, at(Align::Centre).0, at(Align::Right).0), (100.0, 100.0 - width / 2.0, 100.0 - width));
    }

    #[test]
    fn control_characters_advance_without_a_glyph() {
        let laid = lay_out(&block(1, Align::Left, None, vec![run(0xff00_0004, "a\nb")]));
        let seen: Vec<_> = glyphs_of(&laid).iter().map(|g| (g.layer, g.c, g.y, g.px, g.colour)).collect();
        assert_eq!(seen, [(1, 'a', 50.0, 14.0, 0xff00_0004), (1, 'b', 50.0, 14.0, 0xff00_0004)]);
        assert_eq!(glyphs_of(&laid)[1].x, 100.0 + glyphs::advance('a', 14.0) + glyphs::advance('\n', 14.0));
    }

    #[test]
    fn icons_advance_by_their_width_and_draw_after_their_glyphs() {
        let laid = lay_out(&block(1, Align::Left, None, vec![run(1, "a"), Item::Icon { id: 7, width: 14.0, height: 16.0 }, run(1, "b")]));
        let a = glyphs::advance('a', 14.0);
        let (Draw::Glyph(b), Draw::Icon(i)) = (laid.draws[1], laid.draws[2]) else { panic!("order") };
        assert_eq!((i.id, i.height, i.x, b.x), (7, 16.0, 100.0 + a, 100.0 + a + 14.0));
    }

    #[test]
    fn drawing_orders_by_layer_and_puts_shadows_first() {
        let mut shadowed = block(2, Align::Left, None, vec![run(1, "a"), Item::Icon { id: 3, width: 14.0, height: 14.0 }]);
        shadowed.shadow = Some(super::super::Shadow { colour: 9, dx: 1.0, dy: 2.0 });
        let blocks = [block(3, Align::Left, None, vec![run(1, "x")]), shadowed, block(2, Align::Left, None, vec![run(1, "y")])];
        let order: Vec<String> = draw(&blocks)
            .iter()
            .map(|d| match d {
                Draw::Glyph(g) => format!("{}{}:{}@{},{}", g.layer, g.c, g.colour, g.x, g.y),
                Draw::Icon(i) => format!("{}#{}", i.layer, i.id),
            })
            .collect();
        assert_eq!(order, ["2a:9@101,52", "2a:1@100,50", "2#3", "2y:1@100,50", "3x:1@100,50"]);
    }
}

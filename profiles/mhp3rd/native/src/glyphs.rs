//! The glyph atlas: glyphs of the bundled font, rasterised at the renderer's UI scale, packed into pages and handed
//! to the renderer as they are packed.

use crate::seam::{self, Quad};
use etagere::{size2, AtlasAllocator};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

pub(crate) const FONT: &[u8] = include_bytes!("../../third_party/noto_sans_cjk_jp/NotoSansCJKjp-Regular.otf");
const PAGE_SIZE: u32 = 2048;
const MAX_PAGES: usize = 4;
/// Empty texels right of and below each glyph, so linear filtering of one does not show its neighbour.
const PADDING: u32 = 1;

type Upload = fn(page: u32, x: u32, y: u32, width: u32, height: u32, pixels: &[u8]);

/// A rasterised glyph: its rectangle in the atlas and its metrics in raster pixels.
#[derive(Clone, Copy)]
struct Glyph {
    page: u32,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    xmin: i32,
    ymin: i32,
}

struct Atlas {
    font: &'static fontdue::Font,
    upload: Upload,
    scale: u32,
    pages: Vec<AtlasAllocator>,
    /// Keyed by character and the bits of the pixel size.
    glyphs: HashMap<(char, u32), Glyph>,
}

fn fail(message: &str) -> ! {
    eprintln!("ERROR: glyphs: {message}");
    std::process::exit(1)
}

fn font() -> &'static fontdue::Font {
    static PARSED: OnceLock<fontdue::Font> = OnceLock::new();
    PARSED.get_or_init(|| fontdue::Font::from_bytes(FONT, fontdue::FontSettings::default()).unwrap_or_else(|e| fail(e)))
}

/// The pen advance of `c` at `px` pixels per em.
pub fn advance(c: char, px: f32) -> f32 {
    font().metrics(c, px).advance_width
}

impl Atlas {
    fn new(upload: Upload) -> Self {
        Atlas { font: font(), upload, scale: 0, pages: Vec::new(), glyphs: HashMap::new() }
    }

    fn pack(&mut self, width: u32, height: u32) -> (u32, u32, u32) {
        let size = size2((width + PADDING) as i32, (height + PADDING) as i32);
        for (page, allocator) in self.pages.iter_mut().enumerate() {
            if let Some(found) = allocator.allocate(size) {
                return (page as u32, found.rectangle.min.x as u32, found.rectangle.min.y as u32);
            }
        }
        if self.pages.len() == MAX_PAGES {
            fail("atlas full");
        }
        let mut allocator = AtlasAllocator::new(size2(PAGE_SIZE as i32, PAGE_SIZE as i32));
        let found = allocator.allocate(size).unwrap_or_else(|| fail("a glyph larger than a page"));
        self.pages.push(allocator);
        ((self.pages.len() - 1) as u32, found.rectangle.min.x as u32, found.rectangle.min.y as u32)
    }

    /// The atlas is a cache owned by this module: a new UI scale invalidates every glyph, so all pages and the map are
    /// cleared and glyphs are uploaded again.
    fn glyph(&mut self, c: char, px: f32, scale: u32) -> Glyph {
        if scale != self.scale {
            self.pages.clear();
            self.glyphs.clear();
            self.scale = scale;
        }
        let key = (c, px.to_bits());
        if let Some(glyph) = self.glyphs.get(&key) {
            return *glyph;
        }
        let (metrics, coverage) = self.font.rasterize(c, px * scale as f32);
        let (width, height) = (metrics.width as u32, metrics.height as u32);
        let (page, x, y) = if coverage.is_empty() {
            (0, 0, 0)
        } else {
            let at = self.pack(width, height);
            (self.upload)(at.0, at.1, at.2, width, height, &coverage);
            at
        };
        let glyph = Glyph { page, x, y, width, height, xmin: metrics.xmin, ymin: metrics.ymin };
        self.glyphs.insert(key, glyph);
        glyph
    }

    /// The quad of `c` whose pen is at (`x`, `baseline`) in PSP pixels, squeezed horizontally by `x_scale`; none for a
    /// glyph without ink.
    fn quad(&mut self, c: char, x: f32, baseline: f32, px: f32, x_scale: f32, scale: u32, color: u32) -> Option<(u32, Quad)> {
        let glyph = self.glyph(c, px, scale);
        if glyph.width == 0 {
            return None;
        }
        let (scale, page) = (scale as f32, PAGE_SIZE as f32);
        let x0 = x + glyph.xmin as f32 / scale * x_scale;
        let y1 = baseline - glyph.ymin as f32 / scale;
        let quad = Quad {
            x0,
            y0: y1 - glyph.height as f32 / scale,
            x1: x0 + glyph.width as f32 / scale * x_scale,
            y1,
            u0: glyph.x as f32 / page,
            v0: glyph.y as f32 / page,
            u1: (glyph.x + glyph.width) as f32 / page,
            v1: (glyph.y + glyph.height) as f32 / page,
            color,
        };
        Some((glyph.page, quad))
    }
}

static ATLAS: Mutex<Option<Atlas>> = Mutex::new(None);

/// The quad of `c` at the renderer's UI scale and the atlas page it samples.
pub fn quad(c: char, x: f32, baseline: f32, px: f32, x_scale: f32, color: u32) -> Option<(u32, Quad)> {
    ATLAS
        .lock()
        .unwrap()
        .get_or_insert_with(|| Atlas::new(seam::atlas_upload))
        .quad(c, x, baseline, px, x_scale, seam::ui_scale(), color)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    thread_local!(static UPLOADS: Cell<usize> = const { Cell::new(0) });

    fn count(_: u32, _: u32, _: u32, _: u32, _: u32, _: &[u8]) {
        UPLOADS.with(|n| n.set(n.get() + 1));
    }

    fn uploads() -> usize {
        UPLOADS.with(Cell::get)
    }

    fn overlap(a: Glyph, b: Glyph) -> bool {
        a.page == b.page && a.x < b.x + b.width + PADDING && b.x < a.x + a.width + PADDING && a.y < b.y + b.height + PADDING && b.y < a.y + a.height + PADDING
    }

    #[test]
    fn distinct_glyphs_keep_a_gap() {
        let mut atlas = Atlas::new(count);
        let glyphs: Vec<Glyph> = "あAЖ漢字".chars().map(|c| atlas.glyph(c, 16.0, 2)).collect();
        for (i, a) in glyphs.iter().enumerate() {
            assert!(a.width > 0 && a.height > 0);
            for b in &glyphs[i + 1..] {
                assert!(!overlap(*a, *b));
            }
        }
    }

    #[test]
    fn a_glyph_is_packed_once() {
        let mut atlas = Atlas::new(count);
        let first = atlas.glyph('A', 16.0, 2);
        let again = atlas.glyph('A', 16.0, 2);
        assert_eq!((first.page, first.x, first.y), (again.page, again.x, again.y));
        assert_eq!(uploads(), 1);
        atlas.glyph('A', 24.0, 2);
        assert_eq!(uploads(), 2);
    }

    #[test]
    fn a_scale_change_clears_the_map() {
        let mut atlas = Atlas::new(count);
        atlas.glyph('A', 16.0, 1);
        atlas.glyph('B', 16.0, 1);
        assert_eq!(atlas.glyphs.len(), 2);
        let again = atlas.glyph('A', 16.0, 2);
        assert_eq!(atlas.glyphs.len(), 1);
        assert_eq!((again.page, again.x, again.y), (0, 0, 0));
        assert_eq!(uploads(), 3);
    }
}

//! The text engine: lays out finished rich text with real font advances into glyph and icon draws.

pub mod game;
mod layout;

pub use layout::{draw, lay_out, Laid};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Left,
    Centre,
    Right,
}

#[derive(Debug, PartialEq)]
pub enum Item {
    Run { colour: u32, text: String },
    Icon { id: u32, width: f32, height: f32 },
}

pub struct Shadow {
    pub colour: u32,
    pub dx: f32,
    pub dy: f32,
}

/// One line, aligned around `anchor` (x, baseline) and squeezed to `max_width` when wider.
/// `group` is an opaque tag the draws of the block carry for the renderer.
pub struct Block {
    pub layer: u8,
    pub group: u8,
    pub anchor: (f32, f32),
    pub align: Align,
    pub px: f32,
    pub max_width: Option<f32>,
    pub shadow: Option<Shadow>,
    pub items: Vec<Item>,
}

#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub layer: u8,
    pub group: u8,
    pub c: char,
    pub x: f32,
    pub y: f32,
    pub px: f32,
    pub colour: u32,
    pub x_scale: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Icon {
    pub layer: u8,
    pub group: u8,
    pub x: f32,
    pub y: f32,
    pub id: u32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum Draw {
    Glyph(Glyph),
    Icon(Icon),
}

//! MHP3RD_TRACE_GLYPHS=N/K: per line drawn in the traced frames, its cell layout against the drawn layout and the metric.

use super::cells::{self, Line};
use crate::seam;
use crate::text;
use std::sync::OnceLock;

/// (first frame, period): from the first frame on, every period-th frame; a period of 0 traces the first frame only.
static FRAMES: OnceLock<Option<(u64, u64)>> = OnceLock::new();

fn frames() -> Option<(u64, u64)> {
    *FRAMES.get_or_init(|| {
        let text = std::env::var("MHP3RD_TRACE_GLYPHS").ok()?;
        let (first, period) = text.split_once('/').unwrap_or((&text, "0"));
        match (first.parse(), period.parse()) {
            (Ok(first), Ok(period)) => Some((first, period)),
            _ => super::fail("MHP3RD_TRACE_GLYPHS needs N or N/K"),
        }
    })
}

pub fn lines(lines: &[Line], colours: &[u32; 75]) {
    let Some((first, period)) = frames() else { return };
    let flip = seam::flips();
    if flip != first && (period == 0 || flip < first || (flip - first) % period != 0) {
        return;
    }
    for line in lines {
        let c = cells::cells(line);
        let laid = text::lay_out(&cells::block(line, colours));
        let found = cells::violations(line, &c, &laid);
        let found: Vec<String> = found.iter().map(|f| format!("{f:?}")).collect();
        println!(
            "[text-line] {{\"flip\": {flip}, \"layer\": {}, \"align\": \"{:?}\", \"anchor\": [{}, {}], \"cell\": [{}, {}], \"start\": [{}, {}], \"width\": [{}, {}], \"baseline\": [{}, {}], \"ok\": {}, \"violations\": [{}]}}",
            line.layer, line.align, line.anchor.0, line.anchor.1, line.cell.0, line.cell.1, c.start, laid.start, c.width, laid.width,
            c.baseline, laid.baseline, found.is_empty(), found.join(", ")
        );
    }
}

//! Decoding, character classes and the measuring helpers; all widths are in half cells.

use super::fail;

const INSERTS: [&[u8]; 3] = [b"1600", b"540", b"0"];
const FULL_SPACE: char = '\u{3000}';
const FULL_BASE: u32 = 0xff00 - 0x20;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tag {
    Colour(u8),
    Icon(u8),
    Insert(u8),
    Raw,
    Pair,
    Other,
}

#[derive(Debug, PartialEq)]
pub enum At {
    Half(char),
    Full(char),
    Icon(u8),
    End,
}

/// UTF-8 length of the sequence a lead byte starts.
pub fn step(b: u8) -> usize {
    match b {
        0x01..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        _ => fail(&format!("byte {b:#04x} has no UTF-8 length")),
    }
}

/// The character at `b[i]` and its length; invalid lead bytes and code points above U+FFFF give '?'.
pub fn decode_at(b: &[u8], i: usize) -> (char, usize) {
    let n = step(b[i]);
    let Some(seq) = b.get(i..i + n) else { fail("truncated UTF-8 sequence") };
    if n == 1 {
        return (seq[0] as char, 1);
    }
    let cp = seq[1..].iter().fold((seq[0] & (0x7f >> n)) as u32, |a, c| a << 6 | (c & 0x3f) as u32);
    (char::from_u32(cp).filter(|_| (0xc2..=0xf4).contains(&seq[0]) && cp <= 0xffff).unwrap_or('?'), n)
}

pub fn decode(b: &[u8]) -> Vec<char> {
    let (mut chars, mut i) = (Vec::new(), 0);
    while i < b.len() {
        let (c, n) = decode_at(b, i);
        chars.push(c);
        i += n;
    }
    chars
}

/// 0 full width, 1 half width, 2 half-width katakana.
pub fn class(c: char) -> u8 {
    // compat: the UI library sizes boxes in cell units and the original class has no Cyrillic case. Drop when the UI is native: classify by the real advance.
    match c as u32 {
        0x400..=0x52f => 1,
        0..=0x24f => 1,
        0x250..=0x209f => 0,
        0x20a0..=0x20cf => 1,
        0x20d0..=0xff5f => 0,
        0xff60..=0xffdf => 2,
        0xffe0..=0xffef => 0,
        _ => 1,
    }
}

/// Characters of `b` in half cells: 2 per full width character, 1 per other.
pub fn width_chars(b: &[u8]) -> i32 {
    decode(b).iter().map(|&c| if class(c) == 0 { 2 } else { 1 }).sum()
}

/// Width of a character list at the full and half cell widths, in pixels.
pub fn list_width(wfull: u8, whalf: u8, list: &[char]) -> i32 {
    list.iter().map(|&c| if class(c) != 0 { (whalf >> 1) as i32 } else { wfull as i32 }).sum()
}

fn newline(b: &[u8]) -> Option<usize> {
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\n' {
            return Some(i);
        }
        i += step(b[i]);
    }
    None
}

/// The first line of `src` and the offset after its `\n`, if it has one.
pub fn split_line(src: &[u8]) -> (&[u8], Option<usize>) {
    match newline(src) {
        Some(n) => (&src[..n], Some(n + 1)),
        None => (src, None),
    }
}

pub fn line_count(mut s: &[u8]) -> i32 {
    let mut n = 0;
    while !s.is_empty() {
        n += 1;
        match newline(s) {
            Some(i) => s = &s[i + 1..],
            None => break,
        }
    }
    n
}

/// ASCII 0x20-0x7e as full-width forms.
pub fn fullwidth(b: &[u8]) -> Vec<u8> {
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        let n = step(b[i]);
        match b[i] {
            b' ' => out.extend(FULL_SPACE.to_string().bytes()),
            0x21..=0x7e => out.extend(char::from_u32(FULL_BASE + b[i] as u32).unwrap().to_string().bytes()),
            _ => out.extend(&b[i..(i + n).min(b.len())]),
        }
        i += n;
    }
    out
}

pub fn expansion(n: u8) -> Vec<u8> {
    INSERTS.get(n as usize).map_or_else(Vec::new, |s| fullwidth(s))
}

/// The `~` sequence at `b[i]` and the number of digits it took.
pub fn tag(b: &[u8], i: usize) -> (Tag, usize) {
    let digits: Vec<u8> = b[(i + 2).min(b.len())..].iter().take(2).take_while(|d| d.is_ascii_digit()).map(|d| d - b'0').collect();
    let n = digits.iter().fold(0, |a, d| a * 10 + d);
    let tag = match b.get(i + 1) {
        Some(b'C') => Tag::Colour(n),
        Some(b'B') => Tag::Icon(n),
        Some(b'A') => Tag::Insert(n),
        Some(b'%') => Tag::Raw,
        Some(b'~') => Tag::Pair,
        _ => Tag::Other,
    };
    (tag, if matches!(tag, Tag::Colour(_) | Tag::Icon(_) | Tag::Insert(_)) { digits.len() } else { 0 })
}

pub fn text_width(text: &[u8]) -> i32 {
    let (mut w, mut i, mut raw) = (width_chars(text), 0, false);
    while i < text.len() {
        if text[i] != b'~' {
            i += step(text[i]);
        } else if raw {
            let close = text.get(i + 1) == Some(&b'%');
            raw = !close;
            w -= if close { 2 } else { 0 };
            i += if close { 2 } else { 1 };
        } else {
            let (t, nd) = tag(text, i);
            let (delta, used) = match t {
                Tag::Colour(_) => (-4, 4),
                Tag::Icon(_) => (-2, 4),
                Tag::Insert(n) => (width_chars(&expansion(n)) - 4, 2 + nd),
                Tag::Raw => {
                    raw = true;
                    (-2, 2)
                }
                Tag::Pair => (-1, 2),
                Tag::Other => (-1, 1),
            };
            w += delta;
            i += used;
        }
    }
    let mut i = 0;
    while i + 1 < text.len() {
        if text[i] == b'%' && text[i + 1] == b'%' {
            w -= 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    w
}

pub fn first_line_width(text: &[u8]) -> i32 {
    match newline(text) {
        Some(n) => text_width(&text[..n]),
        None => width_chars(text),
    }
}

/// The character at position `index` of `text` and the offset after it.
pub fn char_at(index: i16, text: &[u8]) -> (At, usize) {
    let (mut i, mut k, mut raw, index) = (0, 0, false, index as i32);
    while i < text.len() {
        if text[i] == b'~' {
            if raw {
                if text.get(i + 1) == Some(&b'%') {
                    raw = false;
                    i += 2;
                    continue;
                }
            } else {
                let (t, nd) = tag(text, i);
                match t {
                    Tag::Colour(_) => i += 4,
                    Tag::Icon(n) => {
                        if k == index {
                            return (At::Icon(n), (i + 4).min(text.len()));
                        }
                        k += 1;
                        i += 4;
                    }
                    Tag::Insert(n) => {
                        let chars = decode(&expansion(n));
                        i += 2 + nd;
                        if (0..chars.len() as i32).contains(&(index - k)) {
                            return (At::Full(chars[(index - k) as usize]), i.min(text.len()));
                        }
                        k += chars.len() as i32;
                    }
                    Tag::Raw => {
                        raw = true;
                        i += 2;
                    }
                    Tag::Pair => {
                        if k == index {
                            return (At::Half('~'), i + 2);
                        }
                        k += 1;
                        i += 2;
                    }
                    Tag::Other => i += 1,
                }
                continue;
            }
        }
        let (c, n) = decode_at(text, i);
        i += n;
        if k == index {
            return (if class(c) == 0 { At::Full(c) } else { At::Half(c) }, i);
        }
        k += 1;
    }
    (At::End, text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_table_boundaries() {
        let cases = [
            (0x0, 1), (0x24f, 1), (0x250, 0), (0x3ff, 0), (0x400, 1), (0x52f, 1), (0x530, 0), (0x209f, 0), (0x20a0, 1),
            (0x20cf, 1), (0x20d0, 0), (0xff5f, 0), (0xff60, 2), (0xffdf, 2), (0xffe0, 0), (0xffef, 0), (0xfff0, 1), (0xffff, 1),
        ];
        for (c, class_) in cases {
            assert_eq!(class(char::from_u32(c).unwrap()), class_, "{c:#x}");
        }
    }

    #[test]
    fn decoding_maps_invalid_sequences_to_question_marks() {
        assert_eq!(decode("aé漢".as_bytes()), ['a', 'é', '漢']);
        assert_eq!(decode(&[0xc0, 0x80]), ['?']);
        assert_eq!(decode(&[0xf0, 0x9f, 0x98, 0x80]), ['?']);
        assert_eq!(decode(&[0xed, 0xa0, 0x80]), ['?']);
        assert_eq!(decode(&[0xf5, 0x80, 0x80, 0x80, b'x']), ['?', 'x']);
    }

    #[test]
    fn step_lengths() {
        assert_eq!([step(b'a'), step(0xc3), step(0xe6), step(0xf0)], [1, 2, 3, 4]);
    }

    #[test]
    fn width_counts_full_width_twice() {
        assert_eq!(width_chars("aあЖ".as_bytes()), 4);
        assert_eq!(width_chars(b""), 0);
    }

    #[test]
    fn list_width_uses_the_half_cell_for_half_characters() {
        assert_eq!(list_width(12, 16, &['a', 'あ', 'b']), 8 + 12 + 8);
        assert_eq!(list_width(12, 16, &[]), 0);
    }

    #[test]
    fn split_line_keeps_the_extra_empty_line() {
        assert_eq!(split_line(b"ab\ncd"), (&b"ab"[..], Some(3)));
        assert_eq!(split_line(b"cd"), (&b"cd"[..], None));
        assert_eq!(split_line(b"ab\n"), (&b"ab"[..], Some(3)));
        assert_eq!(split_line(b""), (&b""[..], None));
    }

    #[test]
    fn line_count_ignores_a_trailing_newline() {
        let counts = [&b""[..], b"a", b"a\n", b"a\nb", b"\n", b"a\n\nb\n"].map(line_count);
        assert_eq!(counts, [0, 1, 1, 2, 1, 3]);
    }

    #[test]
    fn fullwidth_maps_ascii() {
        assert_eq!(fullwidth(b"1 !~"), "１\u{3000}！～".as_bytes());
        assert_eq!(fullwidth("あ\u{7}".as_bytes()), "あ\u{7}".as_bytes());
        assert_eq!(expansion(0), "１６００".as_bytes());
        assert_eq!(expansion(1), "５４０".as_bytes());
        assert_eq!(expansion(2), "０".as_bytes());
        assert!(expansion(3).is_empty());
    }

    #[test]
    fn text_width_applies_the_tilde_deltas() {
        assert_eq!(text_width(b"ab"), 2);
        assert_eq!(text_width(b"~C02ab"), 2);
        assert_eq!(text_width(b"~B01ab"), 4);
        assert_eq!(text_width(b"a~~b"), 3);
        assert_eq!(text_width(b"a~xb"), 3);
        assert_eq!(text_width(b"~A00"), 8);
        assert_eq!(text_width(b"~A05"), 0);
        assert_eq!(text_width(b"~%~C02~%"), 4);
        assert_eq!(text_width(b"100%%"), 4);
        assert_eq!(text_width(b"%%%"), 2);
        assert_eq!(text_width("~B01あ".as_bytes()), 4);
    }

    #[test]
    fn first_line_width_stops_at_the_newline() {
        assert_eq!(first_line_width(b"ab\ncdef"), 2);
        assert_eq!(first_line_width(b"~C01ab\n~C02"), 2);
        assert_eq!(first_line_width(b"ab~C01"), 6);
    }

    #[test]
    fn char_at_reports_all_four_statuses() {
        let text = "a~C01あ~B05~~~A02".as_bytes();
        assert_eq!(char_at(0, text), (At::Half('a'), 1));
        assert_eq!(char_at(1, text), (At::Full('あ'), 8));
        assert_eq!(char_at(2, text), (At::Icon(5), 12));
        assert_eq!(char_at(3, text), (At::Half('~'), 14));
        assert_eq!(char_at(4, text), (At::Full('０'), 18));
        assert_eq!(char_at(5, text), (At::End, text.len()));
        assert_eq!(char_at(0, b"~%~~~%b"), (At::Half('~'), 3));
    }
}

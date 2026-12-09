//! `%` formatting of the game's strings.

use super::{fail, measure};

const FLAGS: &[u8] = b"-+ #0";

/// Where the arguments of a format come from.
pub struct Args<'a> {
    pub word: &'a mut dyn FnMut() -> u32,
    pub string: &'a dyn Fn(u32) -> Vec<u8>,
}

fn number(fmt: &[u8], i: &mut usize) -> Option<usize> {
    let digits = fmt[*i..].iter().take_while(|d| d.is_ascii_digit()).count();
    let n = (digits > 0).then(|| std::str::from_utf8(&fmt[*i..*i + digits]).unwrap().parse().unwrap());
    *i += digits;
    n
}

pub fn format(fmt: &[u8], args: &mut Args) -> Vec<u8> {
    let (mut out, mut i) = (Vec::new(), 0);
    while i < fmt.len() {
        if fmt[i] != b'%' {
            let n = measure::step(fmt[i]);
            out.extend(&fmt[i..(i + n).min(fmt.len())]);
            i += n;
            continue;
        }
        let start = i;
        i += 1;
        if start > 0 && fmt[start - 1] == b'~' {
            out.push(b'%');
            continue;
        }
        let flags: Vec<u8> = fmt[i..].iter().copied().take_while(|c| FLAGS.contains(c)).collect();
        i += flags.len();
        let width = number(fmt, &mut i);
        let precision = (fmt.get(i) == Some(&b'.')).then(|| {
            i += 1;
            number(fmt, &mut i).unwrap_or(0)
        });
        let Some(&conv) = fmt.get(i) else {
            out.extend(&fmt[start..]);
            break;
        };
        i += 1;
        let (left, zero) = (flags.contains(&b'-'), flags.contains(&b'0') && precision.is_none());
        let mut prefix = Vec::new();
        let mut body;
        match conv {
            b'%' => {
                out.extend(std::iter::repeat(b'%').take(width.unwrap_or(1)));
                continue;
            }
            b's' => {
                body = (args.string)((args.word)());
                body.truncate(precision.unwrap_or(body.len()));
            }
            b'd' | b'u' | b'x' | b'X' | b'o' => {
                let word = (args.word)();
                let (negative, magnitude) = if conv == b'd' { ((word as i32) < 0, (word as i32).unsigned_abs()) } else { (false, word) };
                let mut digits = match conv {
                    b'x' => format!("{magnitude:x}"),
                    b'X' => format!("{magnitude:X}"),
                    b'o' => format!("{magnitude:o}"),
                    _ => magnitude.to_string(),
                };
                if precision == Some(0) && magnitude == 0 {
                    digits.clear();
                }
                digits.insert_str(0, &"0".repeat(precision.unwrap_or(0).saturating_sub(digits.len())));
                if conv == b'd' {
                    prefix = match (negative, flags.contains(&b'+'), flags.contains(&b' ')) {
                        (true, _, _) => b"-".to_vec(),
                        (_, true, _) => b"+".to_vec(),
                        (_, _, true) => b" ".to_vec(),
                        _ => Vec::new(),
                    };
                } else if flags.contains(&b'#') {
                    match conv {
                        b'x' if magnitude != 0 => prefix = b"0x".to_vec(),
                        b'X' if magnitude != 0 => prefix = b"0X".to_vec(),
                        b'o' if !digits.starts_with('0') => digits.insert(0, '0'),
                        _ => {}
                    }
                }
                body = digits.into_bytes();
            }
            _ => fail(&format!("unsupported conversion '{}'", conv as char)),
        }
        let fill = width.unwrap_or(0).saturating_sub(prefix.len() + body.len());
        if left {
            out.extend(prefix.iter().chain(&body).chain(std::iter::repeat(&b' ').take(fill)));
        } else if zero && conv != b's' {
            out.extend(prefix.iter().chain(std::iter::repeat(&b'0').take(fill)).chain(&body));
        } else {
            out.extend(std::iter::repeat(&b' ').take(fill).chain(&prefix).chain(&body));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(fmt: &str, words: &[u32], strings: &[&str]) -> String {
        let mut next = words.iter().copied();
        let mut word = || next.next().unwrap();
        let string = |p: u32| strings[p as usize].as_bytes().to_vec();
        String::from_utf8(format(fmt.as_bytes(), &mut Args { word: &mut word, string: &string })).unwrap()
    }

    #[test]
    fn strings_and_literals() {
        assert_eq!(run("a%sあ", &[1], &["x", "yz"]), "ayzあ");
        assert_eq!(run("[%5s][%-4s][%.1s]", &[0, 0, 1], &["ab", "yz"]), "[   ab][ab  ][y]");
    }

    #[test]
    fn integers() {
        assert_eq!(run("%d %5d|%-5d|%05d %+d % d", &[(-7i32) as u32, 42, 42, 42, 5, 5], &[]), "-7    42|42   |00042 +5  5");
        assert_eq!(run("%u %x %X %#x %o %#o", &[u32::MAX, 255, 255, 255, 8, 8], &[]), "4294967295 ff FF 0xff 10 010");
        assert_eq!(run("%.3d|%.0d|%-6.3x|", &[5, 0, 10], &[]), "005||00a   |");
        assert_eq!(run("%05d", &[(-42i32) as u32], &[]), "-0042");
    }

    #[test]
    fn percent_signs() {
        assert_eq!(run("100%% %3%", &[], &[]), "100% %%%");
        assert_eq!(run("50%", &[], &[]), "50%");
        assert_eq!(run("50%5", &[], &[]), "50%5");
    }
}

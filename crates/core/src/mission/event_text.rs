//! Texts of events that travel as numbers. F´ sends an event as its ID and its
//! arguments; the text, with places for the arguments, is in the dictionary.

use super::command::{ArgDef, ArgKind};
use super::{NumberKind, packets};

/// The value of an argument.
enum Value {
    Number(f64),
    /// With 32 bits. As text it has fewer digits: 0.1, not 0.10000000149011612.
    Short(f32),
    /// A whole number, with its bits as they are in the packet.
    Whole(i128, u8),
    Word(String),
}

/// Fills the arguments of an event into its text. Whatever cannot be read is
/// shown as a question mark, because half a text is better than none.
pub fn fill(format: &str, args: &[ArgDef], data: &[u8]) -> String {
    let mut values = read(args, data).into_iter();
    let mut text = String::new();
    let mut rest = format;
    while let Some(at) = rest.find(['{', '}']) {
        let (before, from) = rest.split_at(at);
        text += before;
        // Two braces stand for one.
        if let Some(after) = from.strip_prefix("{{").or(from.strip_prefix("}}")) {
            text += from.get(..1).unwrap_or_default();
            rest = after;
            continue;
        }
        let Some((how, after)) = from.strip_prefix('{').and_then(|inside| inside.split_once('}')) else {
            text += from;
            return text;
        };
        text += &values.next().map_or("?".into(), |value| show(&value, how));
        rest = after;
    }
    text + rest
}

/// The arguments, up to the first that is not whole.
fn read(args: &[ArgDef], mut data: &[u8]) -> Vec<Value> {
    let mut values = vec![];
    for arg in args {
        let Some((value, rest)) = read_one(arg, data) else { break };
        values.push(value);
        data = rest;
    }
    values
}

fn read_one<'a>(arg: &ArgDef, data: &'a [u8]) -> Option<(Value, &'a [u8])> {
    if let ArgKind::Text { is_sized: true, .. } = arg.kind {
        let (text, rest) = packets().text(data)?;
        return Some((Value::Word(String::from_utf8_lossy(text).into_owned()), rest));
    }
    let number = arg.encoding.read(data, 0)?;
    let rest = data.get(usize::from(arg.encoding.bits / 8)..)?;
    let ArgKind::Choice { options, numbers } = arg.kind else {
        let whole = arg.encoding.read_whole(data, 0).map(|whole| Value::Whole(whole, arg.encoding.bits));
        let is_short = arg.encoding.kind == NumberKind::Float && arg.encoding.bits == 32;
        let plain = if is_short { Value::Short(number as f32) } else { Value::Number(number) };
        return Some((whole.unwrap_or(plain), rest));
    };
    let position = numbers
        .iter()
        .position(|n| *n as f64 == number)
        .or((numbers.is_empty() && number >= 0.0).then_some(number as usize));
    let word = position.and_then(|position| options.get(position));
    Some((word.map_or(Value::Number(number), |word| Value::Word((*word).into())), rest))
}

/// Shows a value the way that stands between the braces: `x`, `.3f` and so on.
fn show(value: &Value, how: &str) -> String {
    let (number, whole) = match value {
        Value::Word(word) => return word.clone(),
        Value::Short(number) if how.is_empty() => return number.to_string(),
        Value::Short(number) => (f64::from(*number), None),
        Value::Number(number) => (*number, None),
        Value::Whole(whole, bits) => (*whole as f64, Some((*whole, *bits))),
    };
    let (digits, kind) = match how.strip_prefix('.').and_then(|how| Some((how, how.chars().next_back()?))) {
        Some((how, kind)) => (how.trim_end_matches(char::is_alphabetic).parse().ok(), Some(kind)),
        None => (None, how.chars().next_back()),
    };
    // Far below the digits a computer has, whatever a dictionary says.
    let digits = digits.map(|digits: usize| digits.min(20));
    match (kind, digits) {
        (Some('x' | 'X' | 'o' | 'c'), _) => {
            let (whole, bits) = whole.unwrap_or((number as i128, 64));
            // Negative numbers as they stand in the packet, not wider.
            let raw = whole & ((1 << bits) - 1);
            match kind {
                Some('x') => format!("{raw:x}"),
                Some('X') => format!("{raw:X}"),
                Some('o') => format!("{raw:o}"),
                _ => u32::try_from(raw).ok().and_then(char::from_u32).map_or("?".into(), String::from),
            }
        }
        (Some('g'), _) => shortest(number, digits.unwrap_or(6).max(1)),
        (Some('e'), Some(digits)) => format!("{number:.digits$e}"),
        (Some('e'), None) => format!("{number:e}"),
        (_, Some(digits)) => format!("{number:.digits$}"),
        _ => whole.map_or_else(|| number.to_string(), |(whole, _)| whole.to_string()),
    }
}

/// Like `%g` in C: so many digits that count, without zeros at the end, and with an
/// exponent where that is shorter.
fn shortest(number: f64, digits: usize) -> String {
    if number == 0.0 || !number.is_finite() {
        return number.to_string();
    }
    let trim = |text: &str| match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_string(),
        false => text.to_string(),
    };
    let text = format!("{number:.*e}", digits - 1);
    let Some((front, exponent)) = text.split_once('e') else { return text };
    let power: i32 = exponent.parse().unwrap_or(0);
    if power < -4 || power >= digits as i32 {
        let sign = if power < 0 { '-' } else { '+' };
        return format!("{}e{sign}{:02}", trim(front), power.abs());
    }
    trim(&format!("{number:.*}", (digits as i32 - 1 - power).max(0) as usize))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::Encoding;

    fn arg(name: &str, kind: ArgKind) -> ArgDef {
        ArgDef { name: "x", kind, encoding: Encoding::named(name).unwrap(), default: "", help: "" }
    }

    #[test]
    fn arguments_are_put_where_they_belong() {
        const FREE: ArgKind = ArgKind::Whole { low: i128::MIN, high: i128::MAX };
        let state = ArgKind::Choice { options: &["OFF", "ON"], numbers: &[0, 255] };
        let args = [arg("i16", FREE), arg("f32", FREE), arg("u8", state), arg("u16", FREE)];
        let mut data = vec![0xFF, 0xFE];
        data.extend(1.5f32.to_be_bytes());
        data.extend([255, 0, 0xAB]);
        assert_eq!(fill("{} is {.3f}, {} {{x}} 0x{x}", &args, &data), "-2 is 1.500, ON {x} 0xab");
        assert_eq!(fill("{}", &[arg("f32", FREE)], &0.1f32.to_be_bytes()), "0.1");
        // A number that has no name is shown as it is.
        data[6] = 7;
        assert_eq!(fill("{}{}{}", &args, &data), "-21.57");
    }

    #[test]
    fn short_numbers_look_as_in_c() {
        for (number, digits, text) in [
            (1e10, 6, "1e+10"),
            (1234.5, 3, "1.23e+03"),
            (0.1, 6, "0.1"),
            (0.00001234, 6, "1.234e-05"),
            (100.0, 6, "100"),
        ] {
            assert_eq!(shortest(number, digits), text);
        }
    }

    #[test]
    fn a_text_that_makes_no_sense_is_shown_as_far_as_possible() {
        let args = [arg("u16", ArgKind::Whole { low: 0, high: 9 })];
        for (format, expected) in [
            ("{} {}", "5 ?"),
            ("no end {", "no end {"),
            ("} alone", "} alone"),
            ("{.999999999f}", "5.00000000000000000000"),
            ("{odd}", "5"),
            ("{g}", "5"),
        ] {
            assert_eq!(fill(format, &args, &[0, 5]), expected, "{format}");
        }
        assert_eq!(fill("{}", &args, &[0]), "?");
    }
}

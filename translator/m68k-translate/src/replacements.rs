//! `src/game/replacements.txt`, the hand-written functions that replace
//! translated ones (`Replacement`, `_parse_sync`, `read_replacements`,
//! `sync_points_of` in `tools/translate.py`).

use m68k_analysis::IndexMap;
use m68k_analysis::python::{hex06, parse_int, repr_str, split_whitespace, splitlines, strip};
use m68k_core::Image;

use crate::error::TranslateError;

/// One line of the replacements file (`Replacement`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replacement {
    /// The replaced entry, masked.
    pub addr: i64,
    /// The C symbol of the hand-written function.
    pub symbol: String,
    /// The declared sync points, masked, in file order; `None` without a
    /// `sync=` field.
    pub sync: Option<Vec<i64>>,
}

/// The replacements by entry, in file order (a Python dict).
pub type Replacements = IndexMap<i64, Replacement>;

fn parse_sync(path: &str, number: usize, field: &str) -> Result<Vec<i64>, TranslateError> {
    let Some(text) = field.strip_prefix("sync=") else {
        return Err(TranslateError::value(format!(
            "{path}:{number}: expected sync= as the third field"
        )));
    };
    let mut points = Vec::new();
    if !text.is_empty() {
        for item in text.split(',') {
            if item.is_empty() {
                return Err(TranslateError::value(format!(
                    "{path}:{number}: empty sync address"
                )));
            }
            let point = parse_int(item, 16).map_err(|_| {
                TranslateError::value(format!(
                    "{path}:{number}: invalid sync address {}",
                    repr_str(item)
                ))
            })?;
            points.push(point.mask());
        }
    }
    let mut unique = points.clone();
    unique.sort_unstable();
    unique.dedup();
    if unique.len() != points.len() {
        return Err(TranslateError::value(format!(
            "{path}:{number}: duplicate sync address"
        )));
    }
    Ok(points)
}

/// Parses the replacements file (`read_replacements`).
///
/// `text` is the file's text, `None` when there is no path or no file (both
/// give no replacements); `path` names the file in messages. With `no_hand`,
/// lines with a `sync=` field (the hand-written functions) are skipped.
///
/// # Errors
///
/// A `ValueError` with the Python's message for a line that is not
/// `ADDRESS SYMBOL [sync=A,B,...]`, an invalid or repeated address, a
/// malformed sync list, an entry inside `image` without `sync=` or one
/// outside it with `sync=`.
///
/// ```
/// use m68k_core::Image;
/// use m68k_translate::read_replacements;
///
/// let image = Image::from_rom(&[0; 0x400])?;
/// let table = read_replacements("r.txt", Some("0200 hand_0200 sync=\n"), &image, false)?;
/// assert_eq!(table.get(&0x200).map(|item| item.symbol.as_str()), Some("hand_0200"));
/// let error = read_replacements("r.txt", Some("0200 x sync=,\n"), &image, false).unwrap_err();
/// assert_eq!(error.message(), "r.txt:1: empty sync address");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn read_replacements(
    path: &str,
    text: Option<&str>,
    image: &Image,
    no_hand: bool,
) -> Result<Replacements, TranslateError> {
    let mut table = Replacements::new();
    let Some(text) = text else {
        return Ok(table);
    };
    for (index, line) in splitlines(text).into_iter().enumerate() {
        let number = index + 1;
        let line = strip(line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields = split_whitespace(line);
        if !matches!(fields.len(), 2 | 3) {
            return Err(TranslateError::value(format!(
                "{path}:{number}: expected ADDRESS SYMBOL [sync=A,B,...]"
            )));
        }
        if no_hand && fields.len() == 3 {
            continue;
        }
        let addr = parse_int(fields[0], 16)
            .map_err(|_| TranslateError::value(format!("{path}:{number}: invalid address")))?
            .mask();
        if table.contains_key(&addr) {
            return Err(TranslateError::value(format!(
                "{path}:{number}: {} is listed twice",
                hex06(addr)
            )));
        }
        let sync = match fields.get(2) {
            Some(field) => Some(parse_sync(path, number, field)?),
            None => None,
        };
        let inside = image.contains(addr);
        if inside && sync.is_none() {
            return Err(TranslateError::value(format!(
                "{path}:{number}: {} is inside the image, so it needs an explicit sync= field \
                 (write sync= when the entry is the only sync point)",
                hex06(addr)
            )));
        }
        if !inside && sync.is_some() {
            return Err(TranslateError::value(format!(
                "{path}:{number}: {} is outside the image and has no translated body, so it \
                 cannot have a sync= field",
                hex06(addr)
            )));
        }
        table.insert(
            addr,
            Replacement {
                addr,
                symbol: fields[1].to_string(),
                sync,
            },
        );
    }
    Ok(table)
}

/// Every declared sync point with its replacement's entry
/// (`sync_points_of`), in file order.
pub fn sync_points_of(replacements: &Replacements) -> Vec<(i64, i64)> {
    replacements
        .iter()
        .flat_map(|(&addr, item)| item.sync.iter().flatten().map(move |&point| (point, addr)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image() -> Image {
        Image::from_rom(&[0; 0x1000]).expect("4 KiB fits")
    }

    fn error_of(text: &str) -> String {
        read_replacements("r.txt", Some(text), &image(), false)
            .expect_err("a malformed file")
            .message()
            .to_string()
    }

    #[test]
    fn reads_symbols_and_sync_lists() {
        let text = "# comment\n\nFF0000 ram_FF0000\n0200 hand sync=0204,20A\n";

        let table = read_replacements("r.txt", Some(text), &image(), false).expect("valid");

        assert_eq!(table.len(), 2);
        assert_eq!(table.get(&0xFF_0000).expect("listed").sync, None);
        assert_eq!(
            table.get(&0x200).expect("listed").sync,
            Some(vec![0x204, 0x20A])
        );
        assert_eq!(sync_points_of(&table), [(0x204, 0x200), (0x20A, 0x200)]);
    }

    #[test]
    fn no_hand_skips_sync_lines_before_parsing_them() {
        let text = "zz hand sync=,,\nFF0000 ram\n";

        let table = read_replacements("r.txt", Some(text), &image(), true).expect("valid");

        assert_eq!(table.keys().copied().collect::<Vec<_>>(), [0xFF_0000]);
    }

    #[test]
    fn missing_text_is_no_replacements() {
        let table = read_replacements("r.txt", None, &image(), false).expect("valid");

        assert!(table.is_empty());
    }

    #[test]
    fn malformed_lines_give_python_messages() {
        assert_eq!(
            error_of("0200\n"),
            "r.txt:1: expected ADDRESS SYMBOL [sync=A,B,...]"
        );
        assert_eq!(error_of("02G0 x sync=\n"), "r.txt:1: invalid address");
        assert_eq!(
            error_of("0200 x sync=\n200 y sync=\n"),
            "r.txt:2: 000200 is listed twice"
        );
        assert_eq!(
            error_of("0200 x async=\n"),
            "r.txt:1: expected sync= as the third field"
        );
        assert_eq!(
            error_of("0200 x sync=0204,zz\n"),
            "r.txt:1: invalid sync address 'zz'"
        );
        assert_eq!(
            error_of("0200 x sync=204,0204\n"),
            "r.txt:1: duplicate sync address"
        );
        assert!(error_of("0200 x\n").contains("is inside the image"));
        assert!(error_of("FF0000 x sync=\n").contains("is outside the image"));
    }
}

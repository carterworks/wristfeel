use std::collections::BTreeMap;

use crate::m68k_core::Image;
use crate::text::{Error, content_lines, hex06, parse_hex};

pub struct Replacement {
    pub symbol: String,
    /// Where the hand-written function lets an interrupt in, besides its entry; `None` for a
    /// function the ROM does not hold.
    pub sync: Option<Vec<i64>>,
}

pub type Replacements = BTreeMap<i64, Replacement>;

pub fn read_replacements(text: &str, image: &Image, hand: bool) -> Result<Replacements, Error> {
    let mut table = Replacements::new();
    for (number, line) in content_lines(text) {
        let error = |message: &str| Error::new(format!("replacements.txt:{number}: {message}"));
        let fields: Vec<&str> = line.split_whitespace().collect();
        let (address, symbol, sync) = match fields[..] {
            [address, symbol] => (address, symbol, None),
            [address, symbol, sync] => (address, symbol, Some(sync)),
            _ => return Err(error("expected ADDRESS SYMBOL [sync=A,B,...]")),
        };
        if sync.is_some() && !hand {
            continue;
        }
        let address = parse_hex(address)?;
        let sync = match sync {
            None => None,
            Some(field) => Some(
                field
                    .strip_prefix("sync=")
                    .ok_or_else(|| error("the third field is sync=A,B,..."))?
                    .split(',')
                    .filter(|item| !item.is_empty())
                    .map(parse_hex)
                    .collect::<Result<Vec<_>, _>>()?,
            ),
        };
        if image.contains(address) != sync.is_some() {
            return Err(error(
                "a function in the ROM needs a sync= field, and one outside it must not have one",
            ));
        }
        let replacement = Replacement {
            symbol: symbol.to_string(),
            sync,
        };
        if table.insert(address, replacement).is_some() {
            return Err(error(&format!("{} is listed twice", hex06(address))));
        }
    }
    Ok(table)
}

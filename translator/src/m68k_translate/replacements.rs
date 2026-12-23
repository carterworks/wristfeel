use std::collections::BTreeMap;

use crate::text::{Error, content_lines, hex06, parse_hex};

/// Where each hand-written function lets an interrupt in, besides its entry, as replacements.txt lists it.
pub type SyncLists = BTreeMap<i64, Vec<i64>>;

pub fn sync_lists(replacements: &str) -> Result<SyncLists, Error> {
    let mut lists = SyncLists::new();
    for (number, line) in content_lines(replacements) {
        let error = |message: &str| Error::new(format!("replacements.txt:{number}: {message}"));
        let (address, points) = line
            .split_once(" sync=")
            .ok_or_else(|| error("expected ADDRESS sync=A,B,..."))?;
        let address = parse_hex(address)?;
        let points = points.split(',').filter(|point| !point.is_empty());
        let points = points.map(parse_hex).collect::<Result<_, _>>()?;
        if lists.insert(address, points).is_some() {
            return Err(error(&format!("{} is listed twice", hex06(address))));
        }
    }
    Ok(lists)
}

//! Deferral sets, a port of the library half of `tools/m68k/deferral.py`:
//! the file format, the rules a set must obey, and the C table.
//!
//! A deferral set is one six-digit uppercase hex instruction address per line,
//! LF-terminated and strictly ascending; an empty file is the empty set.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{Error, ErrorKind};
use crate::json::Json;
use crate::ordered::IndexMap;
use crate::python::{hex06, parse_int, repr_str, split_whitespace};

/// Exit kinds of `functions.json` whose sites are never deferred.
pub const REFUSED_EXIT_KINDS: [&str; 4] = ["rte", "rtr", "trap", "stop"];

fn deferral_error(message: String) -> Error {
    Error::new(ErrorKind::DeferralError, message)
}

/// Parses a deferral set; `origin` names it in error messages.
///
/// # Errors
///
/// A `DeferralError` when the text does not end in LF, a line is not six
/// uppercase hex digits, or the addresses do not strictly ascend.
pub fn parse_set(text: &str, origin: &str) -> Result<Vec<i64>, Error> {
    let mut addresses: Vec<i64> = Vec::new();
    if !text.is_empty() && !text.ends_with('\n') {
        return Err(deferral_error(format!("{origin}: the last line has no LF")));
    }
    let lines: Vec<&str> = text.split('\n').collect();
    for (index, line) in lines[..lines.len() - 1].iter().enumerate() {
        let number = index + 1;
        let well_formed = line.len() == 6
            && line
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'A'..=b'F'));
        if !well_formed {
            return Err(deferral_error(format!(
                "{origin}:{number}: want six uppercase hex digits, got {}",
                repr_str(line)
            )));
        }
        let address = i64::from_str_radix(line, 16).expect("six hex digits");
        if addresses.last().is_some_and(|&last| address <= last) {
            return Err(deferral_error(format!(
                "{origin}:{number}: {} does not ascend",
                hex06(address)
            )));
        }
        addresses.push(address);
    }
    Ok(addresses)
}

/// The file text of the set of `addresses`, sorted.
pub fn format_set(addresses: &[i64]) -> String {
    let mut sorted = addresses.to_vec();
    sorted.sort_unstable();
    sorted
        .iter()
        .map(|&address| format!("{}\n", hex06(address)))
        .collect()
}

// The string fields below are copied verbatim from functions.json, which the
// program translation writes; the checks compare them with fixed spellings,
// and a spelling this crate does not know must still load as the Python does.

/// The fields of a `functions.json` instruction that the checks read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeferralInstruction {
    /// Instruction address.
    pub address: i64,
    /// Whether the instruction writes SR.
    pub writes_sr: bool,
    /// The hardware-access verdict; `yes` refuses deferral.
    pub hardware: String,
}

/// A control-flow edge of a `functions.json` function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeferralEdge {
    /// Source instruction.
    pub from: i64,
    /// Destination instruction.
    pub to: i64,
    /// Edge kind; only `fall` matters here.
    pub kind: String,
}

/// An exit of a `functions.json` function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeferralExit {
    /// The exiting instruction.
    pub site: i64,
    /// Exit kind, compared with [`REFUSED_EXIT_KINDS`].
    pub kind: String,
}

/// The parts of a `functions.json` function the deferral checks read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeferralFunction {
    /// Entry address.
    pub address: i64,
    /// Whether the function lives in a RAM segment.
    pub ram: bool,
    /// Every instruction.
    pub instructions: Vec<DeferralInstruction>,
    /// Every control-flow edge.
    pub edges: Vec<DeferralEdge>,
    /// Every exit.
    pub exits: Vec<DeferralExit>,
}

fn key<'a>(item: &'a Json, name: &str) -> Result<&'a Json, Error> {
    item.get(name)
        .ok_or_else(|| Error::new(ErrorKind::KeyError, repr_str(name)))
}

fn int_key(item: &Json, name: &str) -> Result<i64, Error> {
    key(item, name)?
        .as_i64()
        .ok_or_else(|| Error::type_error(format!("{name} is not an integer")))
}

fn str_key(item: &Json, name: &str) -> Result<String, Error> {
    Ok(key(item, name)?.as_str().unwrap_or_default().to_string())
}

fn list_key<'a>(item: &'a Json, name: &str) -> Result<&'a [Json], Error> {
    key(item, name)?
        .as_array()
        .ok_or_else(|| Error::type_error(format!("{name} is not a list")))
}

/// Reads the `functions` list of a parsed `functions.json`.
///
/// # Errors
///
/// A `KeyError` whose message is the repr of a missing key, as Python's
/// subscript raises, or a `TypeError` when a list or integer field has
/// another type.
pub fn functions_from_json(functions: &Json) -> Result<Vec<DeferralFunction>, Error> {
    let items = functions
        .as_array()
        .ok_or_else(|| Error::type_error("functions is not a list"))?;
    items
        .iter()
        .map(|function| {
            let instructions = list_key(function, "instructions")?
                .iter()
                .map(|insn| {
                    Ok(DeferralInstruction {
                        address: int_key(insn, "address")?,
                        writes_sr: key(insn, "writes_sr")?.truthy(),
                        hardware: str_key(insn, "hardware")?,
                    })
                })
                .collect::<Result<_, Error>>()?;
            let edges = list_key(function, "edges")?
                .iter()
                .map(|edge| {
                    Ok(DeferralEdge {
                        kind: str_key(edge, "kind")?,
                        from: int_key(edge, "from")?,
                        to: int_key(edge, "to")?,
                    })
                })
                .collect::<Result<_, Error>>()?;
            let exits = list_key(function, "exits")?
                .iter()
                .map(|exit| {
                    Ok(DeferralExit {
                        kind: str_key(exit, "kind")?,
                        site: int_key(exit, "site")?,
                    })
                })
                .collect::<Result<_, Error>>()?;
            Ok(DeferralFunction {
                address: int_key(function, "address")?,
                ram: key(function, "ram")?.truthy(),
                instructions,
                edges,
                exits,
            })
        })
        .collect()
}

/// Checks every address of a deferral set against the translation's
/// functions and the declared sync points (`(point, replacement)` pairs).
///
/// # Errors
///
/// A `DeferralError` with the Python's message for the first address that
/// is not the start of exactly one ROM function's non-entry instruction, is a
/// sync point, accesses hardware, writes SR, is a refused exit, or follows an
/// SR write.
pub fn check(
    functions: &[DeferralFunction],
    addresses: &[i64],
    sync_points: &[(i64, i64)],
) -> Result<(), Error> {
    let mut owners: BTreeMap<i64, Vec<&DeferralFunction>> = BTreeMap::new();
    let mut instructions: BTreeMap<i64, &DeferralInstruction> = BTreeMap::new();
    let mut entries = BTreeSet::new();
    let mut after_sr_write: BTreeMap<i64, i64> = BTreeMap::new();
    for function in functions {
        entries.insert(function.address);
        let mut writers = BTreeSet::new();
        for insn in &function.instructions {
            owners.entry(insn.address).or_default().push(function);
            instructions.insert(insn.address, insn);
            if insn.writes_sr {
                writers.insert(insn.address);
            }
        }
        for edge in &function.edges {
            if edge.kind == "fall" && writers.contains(&edge.from) {
                after_sr_write.insert(edge.to, edge.from);
            }
        }
    }
    let mut refused_sites: BTreeMap<i64, &str> = BTreeMap::new();
    for function in functions {
        for exit in &function.exits {
            if REFUSED_EXIT_KINDS.contains(&exit.kind.as_str()) {
                refused_sites.insert(exit.site, &exit.kind);
            }
        }
    }
    let sync_points: BTreeMap<i64, i64> = sync_points.iter().copied().collect();
    for &address in addresses {
        let hex = hex06(address);
        let found = owners.get(&address).map_or(&[][..], Vec::as_slice);
        if found.is_empty() {
            return Err(deferral_error(format!(
                "{hex} is not an instruction start of any translated function"
            )));
        }
        if found.len() > 1 {
            let names: Vec<String> = found.iter().map(|item| hex06(item.address)).collect();
            return Err(deferral_error(format!(
                "{hex} is shared by functions {}; a deferred address needs one owner",
                names.join(", ")
            )));
        }
        let owner = found[0];
        if entries.contains(&address) {
            return Err(deferral_error(format!(
                "{hex} is a function table entry (a resume target); an entry is never deferred"
            )));
        }
        if owner.ram {
            return Err(deferral_error(format!(
                "{hex} is in the RAM-segment function {}; deferral there is not supported",
                hex06(owner.address)
            )));
        }
        if let Some(&replacement) = sync_points.get(&address) {
            return Err(deferral_error(format!(
                "{hex} is a declared sync point of replacement {}",
                hex06(replacement)
            )));
        }
        let insn = instructions[&address];
        if insn.hardware == "yes" {
            return Err(deferral_error(format!(
                "{hex} accesses hardware; a hardware access is a sync point"
            )));
        }
        if insn.writes_sr {
            return Err(deferral_error(format!(
                "{hex} writes SR; an SR write is a sync point"
            )));
        }
        if let Some(kind) = refused_sites.get(&address) {
            return Err(deferral_error(format!(
                "{hex} is {}; it is never deferred",
                kind.to_uppercase()
            )));
        }
        if let Some(&writer) = after_sr_write.get(&address) {
            return Err(deferral_error(format!(
                "{hex} follows the SR write at {}, so an interrupt accepted inside that write \
                 returns there; it is never deferred",
                hex06(writer)
            )));
        }
    }
    Ok(())
}

fn universal_lines(text: &str) -> Vec<String> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    normalized
        .split_inclusive('\n')
        .map(str::to_string)
        .collect()
}

/// Reads the sync points of `src/game/replacements.txt` (`None` when the file
/// is missing), mapping each point to its replacement's entry.
///
/// # Errors
///
/// A plain `ValueError` from `int()` when an entry or point is not hex.
pub fn read_sync_points(text: Option<&str>) -> Result<IndexMap<i64, i64>, Error> {
    let mut points = IndexMap::new();
    let Some(text) = text else {
        return Ok(points);
    };
    for line in universal_lines(text) {
        let fields = split_whitespace(&line);
        if fields.len() != 3 || fields[0].starts_with('#') {
            continue;
        }
        let entry = parse_int(fields[0], 16)
            .map_err(|error| Error::value(error.message))?
            .mask();
        let list: String = fields[2].chars().skip("sync=".len()).collect();
        for item in list.split(',').filter(|item| !item.is_empty()) {
            let point = parse_int(item, 16)
                .map_err(|error| Error::value(error.message))?
                .mask();
            points.insert(point, entry);
        }
    }
    Ok(points)
}

/// The C source of the deferral table for `addresses`, in the given order.
pub fn table_source(addresses: &[i64]) -> String {
    let mut lines = vec![
        "#include <stdint.h>".to_string(),
        String::new(),
        format!("const unsigned m68k_defer_len = {}u;", addresses.len()),
    ];
    if addresses.is_empty() {
        lines.push("const uint32_t m68k_defer_set[1] = {0};".to_string());
    } else {
        lines.push("const uint32_t m68k_defer_set[] = {".to_string());
        lines.extend(
            addresses
                .iter()
                .map(|&address| format!("  0x{}u,", hex06(address))),
        );
        lines.push("};".to_string());
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::loads;

    fn functions() -> Vec<DeferralFunction> {
        let text = r#"[
            {"address": 512, "ram": false,
             "instructions": [
                {"address": 512, "writes_sr": false, "hardware": "no"},
                {"address": 514, "writes_sr": true, "hardware": "no"},
                {"address": 516, "writes_sr": false, "hardware": "no"},
                {"address": 518, "writes_sr": false, "hardware": "yes"},
                {"address": 520, "writes_sr": false, "hardware": "no"},
                {"address": 522, "writes_sr": false, "hardware": "no"}],
             "edges": [{"from": 514, "to": 516, "kind": "fall"}],
             "exits": [{"site": 520, "kind": "rte"}]},
            {"address": 768, "ram": false,
             "instructions": [
                {"address": 768, "writes_sr": false, "hardware": "no"},
                {"address": 522, "writes_sr": false, "hardware": "no"}],
             "edges": [], "exits": []},
            {"address": 16748544, "ram": true,
             "instructions": [
                {"address": 16748544, "writes_sr": false, "hardware": "no"},
                {"address": 16748546, "writes_sr": false, "hardware": "no"}],
             "edges": [], "exits": []}
        ]"#;
        functions_from_json(&loads(text).expect("valid JSON")).expect("valid functions")
    }

    fn refusal(address: i64) -> String {
        check(&functions(), &[address], &[(0x300, 0x900)])
            .map_or_else(|error| error.message, |()| "OK".to_string())
    }

    #[test]
    fn parse_set_accepts_ascending_hex_lines() {
        // Arrange
        let text = "000200\n00A000\n";

        // Act
        let parsed = parse_set(text, "set");
        let empty = parse_set("", "set");

        // Assert
        assert_eq!(parsed, Ok(vec![0x200, 0xA000]));
        assert_eq!(empty, Ok(vec![]));
    }

    #[test]
    fn parse_set_reports_the_python_messages() {
        // Arrange
        let cases = [
            ("000200", "set: the last line has no LF"),
            (
                "00a000\n",
                "set:1: want six uppercase hex digits, got '00a000'",
            ),
            ("000200\n000200\n", "set:2: 000200 does not ascend"),
        ];

        // Act
        let errors: Vec<Error> = cases
            .iter()
            .map(|(text, _)| parse_set(text, "set").expect_err("an invalid set"))
            .collect();

        // Assert
        for ((_, expected), error) in cases.iter().zip(&errors) {
            assert_eq!(
                (error.kind, error.message.as_str()),
                (ErrorKind::DeferralError, *expected)
            );
        }
    }

    #[test]
    fn format_set_sorts() {
        // Arrange
        let addresses = [0xA000, 0x200];

        // Act
        let text = format_set(&addresses);

        // Assert
        assert_eq!(text, "000200\n00A000\n");
    }

    #[test]
    fn functions_from_json_reads_every_field() {
        // Arrange
        let loaded = functions();

        // Act
        let first = &loaded[0];

        // Assert
        assert_eq!(first.address, 0x200);
        assert!(!first.ram && loaded[2].ram);
        assert_eq!(
            first.instructions[1],
            DeferralInstruction {
                address: 514,
                writes_sr: true,
                hardware: "no".into()
            }
        );
        assert_eq!(
            first.edges,
            [DeferralEdge {
                from: 514,
                to: 516,
                kind: "fall".into()
            }]
        );
        assert_eq!(
            first.exits,
            [DeferralExit {
                site: 520,
                kind: "rte".into()
            }]
        );
    }

    #[test]
    fn functions_from_json_missing_key_is_a_key_error() {
        // Arrange
        let data = loads(r#"[{"address": 1, "ram": false, "edges": [], "exits": []}]"#)
            .expect("valid JSON");

        // Act
        let error = functions_from_json(&data).expect_err("no instructions");

        // Assert
        assert_eq!(
            (error.kind, error.message.as_str()),
            (ErrorKind::KeyError, "'instructions'")
        );
    }

    #[test]
    fn check_refuses_with_the_python_messages() {
        // Arrange
        let addresses = [0x100, 0x20A, 0x200, 0xFF9002, 0x206, 0x202, 0x208, 0x204];

        // Act
        let messages: Vec<String> = addresses.iter().map(|&address| refusal(address)).collect();

        // Assert
        assert_eq!(
            messages,
            [
                "000100 is not an instruction start of any translated function",
                "00020A is shared by functions 000200, 000300; a deferred address needs one owner",
                "000200 is a function table entry (a resume target); an entry is never deferred",
                "FF9002 is in the RAM-segment function FF9000; deferral there is not supported",
                "000206 accesses hardware; a hardware access is a sync point",
                "000202 writes SR; an SR write is a sync point",
                "000208 is RTE; it is never deferred",
                "000204 follows the SR write at 000202, so an interrupt accepted inside that write \
                 returns there; it is never deferred",
            ]
        );
    }

    #[test]
    fn check_refuses_sync_points_and_accepts_the_rest() {
        // Arrange
        let loaded = functions();

        // Act
        let sync = check(&loaded, &[0x206], &[(0x206, 0x900)]);
        let accepted = check(&loaded, &[], &[]);

        // Assert
        assert_eq!(
            sync.map_err(|error| error.message),
            Err("000206 is a declared sync point of replacement 000900".to_string())
        );
        assert_eq!(accepted, Ok(()));
    }

    #[test]
    fn read_sync_points_maps_points_to_entries() {
        // Arrange
        let text = "# entry name sync=...\r\n001000 fn sync=1004,1008\nbad line\n002000 g sync=\n";

        // Act
        let points = read_sync_points(Some(text)).expect("valid sync points");
        let missing = read_sync_points(None).expect("a missing file");

        // Assert
        let pairs: Vec<(i64, i64)> = points
            .iter()
            .map(|(&point, &entry)| (point, entry))
            .collect();
        assert_eq!(pairs, [(0x1004, 0x1000), (0x1008, 0x1000)]);
        assert!(missing.is_empty());
    }

    #[test]
    fn read_sync_points_bad_hex_is_a_value_error() {
        // Arrange
        let text = "00Z000 fn sync=1\n";

        // Act
        let error = read_sync_points(Some(text)).expect_err("bad hex");

        // Assert
        assert_eq!(error.kind, ErrorKind::ValueError);
        assert_eq!(
            error.message,
            "invalid literal for int() with base 16: '00Z000'"
        );
    }

    #[test]
    fn universal_lines_split_every_newline_kind() {
        // Arrange
        let text = "a\r\nb\rc\nd";

        // Act
        let lines = universal_lines(text);

        // Assert
        assert_eq!(lines, ["a\n", "b\n", "c\n", "d"]);
    }

    #[test]
    fn table_source_writes_the_c_array() {
        // Arrange
        let addresses = [0x200, 0xA000];

        // Act
        let full = table_source(&addresses);
        let empty = table_source(&[]);

        // Assert
        assert_eq!(
            full,
            "#include <stdint.h>\n\nconst unsigned m68k_defer_len = 2u;\n\
             const uint32_t m68k_defer_set[] = {\n  0x000200u,\n  0x00A000u,\n};\n"
        );
        assert_eq!(
            empty,
            "#include <stdint.h>\n\nconst unsigned m68k_defer_len = 0u;\n\
             const uint32_t m68k_defer_set[1] = {0};\n"
        );
    }
}

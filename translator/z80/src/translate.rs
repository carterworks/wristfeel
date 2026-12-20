//! The pure parts of tools/z80/translate.py: reading the db files' text,
//! checking the image, and generating the driver, coverage and one-instruction
//! sources.  The binary does the file system work in the Python order.

use std::collections::{BTreeMap, BTreeSet};

use crate::analysis::{AccessClass, Analysis, AnalysisError, InsnMap};
use crate::decode::{DecodeError, Insn, decode};
use crate::emit::{EmitError, operand_byte_offsets};
use crate::program::{one_lines, program_lines};
use crate::pycompat::{
    Uncaught, hex, parse_int, repr_bytes, repr_str, split, split_max, splitlines, strip,
};
use crate::sha1::sha1_hex;

/// How tools/z80/translate.py ends when it does not succeed: a `FAIL:` line
/// on stdout for the errors it catches, a traceback for the ones it does not.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TranslateError {
    /// An error translate.py catches; the message follows `FAIL: z80-translate `.
    #[error("{0}")]
    Fail(String),
    /// An exception translate.py does not catch.
    #[error(transparent)]
    Uncaught(#[from] Uncaught),
}

impl From<EmitError> for TranslateError {
    fn from(error: EmitError) -> TranslateError {
        TranslateError::Fail(error.message().to_string())
    }
}

impl From<AnalysisError> for TranslateError {
    fn from(error: AnalysisError) -> TranslateError {
        match error {
            AnalysisError::Error(message) => TranslateError::Fail(message),
            AnalysisError::Uncaught(uncaught) => TranslateError::Uncaught(uncaught),
        }
    }
}

/// The result of a translate step.
pub type TranslateResult<T> = Result<T, TranslateError>;

/// One line of db/z80/selfmod.txt: start, end (exclusive) and reason.
pub type SelfmodRange = (i128, i128, String);

/// The image line of db/z80/image.txt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageLine {
    source: i128,
    base: i128,
    size: i128,
    expected: String,
    name: String,
}

impl ImageLine {
    /// The ROM offset of the image.
    pub fn source(&self) -> i128 {
        self.source
    }

    /// The Z80 address the image is loaded at.
    pub fn base(&self) -> i128 {
        self.base
    }

    /// The image size in bytes.
    pub fn size(&self) -> i128 {
        self.size
    }

    /// The expected SHA-1, lower case.
    pub fn expected(&self) -> &str {
        &self.expected
    }

    /// The image's name.
    pub fn name(&self) -> &str {
        &self.name
    }
}

fn content_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    splitlines(text)
        .into_iter()
        .enumerate()
        .map(|(index, line)| (index + 1, strip(line)))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
}

/// The first content line of image.txt; `path` is how messages name it.
///
/// # Errors
///
/// [`TranslateError::Fail`] for a missing or malformed line; an uncaught
/// `ValueError` for a field that is not hex.
pub fn parse_image_txt(text: &str, path: &str) -> TranslateResult<ImageLine> {
    if let Some((number, line)) = content_lines(text).next() {
        let fields = split(line);
        if fields.len() != 5 {
            return Err(TranslateError::Fail(format!(
                "{path}:{number}: expected SOURCE BASE SIZE SHA1 NAME"
            )));
        }
        return Ok(ImageLine {
            source: parse_int(fields[0], 16)?,
            base: parse_int(fields[1], 16)?,
            size: parse_int(fields[2], 16)?,
            expected: fields[3].to_lowercase(),
            name: fields[4].to_string(),
        });
    }
    Err(TranslateError::Fail(format!("{path}: no image line")))
}

/// Python's `sequence[start:stop]`: negative indexes count from the end and
/// both ends are clamped.
pub fn py_slice(data: &[u8], start: i128, stop: i128) -> &[u8] {
    let length = data.len() as i128;
    let clamp = |index: i128| {
        if index < 0 {
            (index + length).max(0)
        } else {
            index.min(length)
        }
    };
    let (start, stop) = (clamp(start), clamp(stop));
    if start >= stop {
        &[]
    } else {
        &data[start as usize..stop as usize]
    }
}

/// The image bytes of `rom`, checked against the line's size and SHA-1.
///
/// # Errors
///
/// [`TranslateError::Fail`] when the range is past the end of the ROM or the
/// SHA-1 differs.
pub fn extract_image(rom: &[u8], line: &ImageLine) -> TranslateResult<Vec<u8>> {
    if line.source + line.size > rom.len() as i128 {
        return Err(TranslateError::Fail(format!(
            "image range {}+{} is past the end of the ROM",
            hex(line.source, 6),
            hex(line.size, 0)
        )));
    }
    let image = py_slice(rom, line.source, line.source + line.size).to_vec();
    let actual = sha1_hex(&image);
    if actual != line.expected {
        return Err(TranslateError::Fail(format!(
            "image SHA-1 is {actual}, db/z80/image.txt says {}",
            line.expected
        )));
    }
    Ok(image)
}

/// The entry addresses of entries.txt; `path` is how messages name it.
///
/// # Errors
///
/// [`TranslateError::Fail`] for a malformed line or an empty list; an
/// uncaught `ValueError` for an address that is not hex.
pub fn parse_entries(text: &str, path: &str) -> TranslateResult<Vec<i128>> {
    let mut entries = Vec::new();
    for (number, line) in content_lines(text) {
        let fields = split_max(line, 1);
        if fields.len() != 2 {
            return Err(TranslateError::Fail(format!(
                "{path}:{number}: expected ADDRESS NAME"
            )));
        }
        entries.push(parse_int(fields[0], 16)?);
    }
    if entries.is_empty() {
        return Err(TranslateError::Fail(format!("{path}: no entries")));
    }
    Ok(entries)
}

/// The ranges of selfmod.txt; `path` is how messages name it.
///
/// # Errors
///
/// [`TranslateError::Fail`] for a malformed line or an empty range; an
/// uncaught `ValueError` for a bound that is not hex.
pub fn parse_selfmod(text: &str, path: &str) -> TranslateResult<Vec<SelfmodRange>> {
    let mut ranges = Vec::new();
    for (number, line) in content_lines(text) {
        let fields = split_max(line, 2);
        if fields.len() < 2 {
            return Err(TranslateError::Fail(format!(
                "{path}:{number}: expected START END [reason]"
            )));
        }
        let start = parse_int(fields[0], 16)?;
        let end = parse_int(fields[1], 16)?;
        if start >= end {
            return Err(TranslateError::Fail(format!(
                "{path}:{number}: empty range"
            )));
        }
        let reason = fields.get(2).copied().unwrap_or("").to_string();
        ranges.push((start, end, reason));
    }
    Ok(ranges)
}

/// translate.py's `_operand_map`: every operand byte address of the reached
/// instructions, mapped to (instruction address, offset, "imm" or "disp").
pub fn operand_map(insns: &InsnMap) -> BTreeMap<i64, (i64, i64, &'static str)> {
    let mut table = BTreeMap::new();
    for (addr, insn) in insns.iter() {
        for (offset, kind) in operand_byte_offsets(insn) {
            table.insert((addr + offset) & 0xFFFF, (addr, offset, kind));
        }
    }
    table
}

/// The union of half-open intervals, kept as disjoint intervals keyed by
/// their start.
#[derive(Debug, Default)]
struct IntervalUnion {
    by_start: BTreeMap<i128, i128>,
}

impl IntervalUnion {
    /// The lowest address of `start..end` inside the union.
    fn first_common(&self, start: i128, end: i128) -> Option<i128> {
        if start >= end {
            return None;
        }
        if let Some((_, &covered_end)) = self.by_start.range(..=start).next_back()
            && covered_end > start
        {
            return Some(start);
        }
        self.by_start
            .range(start..end)
            .next()
            .map(|(&covered_start, _)| covered_start)
    }

    fn contains(&self, addr: i128) -> bool {
        self.first_common(addr, addr + 1).is_some()
    }

    fn insert(&mut self, start: i128, end: i128) {
        if start >= end {
            return;
        }
        let (mut start, mut end) = (start, end);
        if let Some((&covered_start, &covered_end)) = self.by_start.range(..=start).next_back()
            && covered_end >= start
        {
            start = covered_start;
            end = end.max(covered_end);
        }
        let absorbed: Vec<i128> = self
            .by_start
            .range(start..=end)
            .map(|(&covered_start, _)| covered_start)
            .collect();
        for covered_start in absorbed {
            if let Some(covered_end) = self.by_start.remove(&covered_start) {
                end = end.max(covered_end);
            }
        }
        self.by_start.insert(start, end);
    }
}

/// The checks of translate.py's `validate_selfmod`, made on the ranges as
/// intervals so a wide range costs no more than a narrow one; the first
/// address each check reports is the one the Python set walk reports.
/// Returns [`operand_map`] of the analysis.
///
/// # Errors
///
/// [`TranslateError::Fail`] for a range that overlaps an earlier one, a code
/// write outside every range, a listed address the driver never writes, or a
/// written address that is not an operand byte.
pub fn validate_selfmod(
    analysis: &Analysis,
    ranges: &[SelfmodRange],
) -> TranslateResult<BTreeMap<i64, (i64, i64, &'static str)>> {
    let operands = operand_map(&analysis.insns);
    let written: BTreeSet<i128> = analysis
        .code_writes
        .iter()
        .map(|(_, addr, _)| *addr as i128)
        .collect();
    let mut declared = IntervalUnion::default();
    for (start, end, _) in ranges {
        if let Some(addr) = declared.first_common(*start, *end) {
            return Err(TranslateError::Fail(format!(
                "selfmod range covers {} twice",
                hex(addr, 4)
            )));
        }
        declared.insert(*start, *end);
    }
    if let Some(addr) = written.iter().find(|addr| !declared.contains(**addr)) {
        return Err(TranslateError::Fail(format!(
            "{} is written by the driver but is not in db/z80/selfmod.txt",
            hex(*addr, 4)
        )));
    }
    let mut starts: Vec<(i128, i128)> = ranges
        .iter()
        .map(|(start, end, _)| (*start, *end))
        .collect();
    starts.sort_unstable();
    for (start, end) in starts {
        let mut addr = start;
        while addr < end && written.contains(&addr) {
            addr += 1;
        }
        if addr < end {
            return Err(TranslateError::Fail(format!(
                "db/z80/selfmod.txt lists {} but the driver never writes it",
                hex(addr, 4)
            )));
        }
    }
    for addr in &written {
        if !operands.contains_key(&(*addr as i64)) {
            return Err(TranslateError::Fail(format!(
                "{} is written but is not an operand byte of a translated instruction",
                hex(*addr, 4)
            )));
        }
    }
    Ok(operands)
}

fn byte_array(lines: &mut Vec<String>, name: &str, data: &[u8], size: usize) {
    lines.push(format!("static const uint8_t {name}[{size}] = {{"));
    for chunk in data.chunks(16) {
        let row: String = chunk.iter().map(|byte| format!("0x{byte:02X}, ")).collect();
        lines.push(format!("  {}", row.trim_end()));
    }
    lines.push("};".to_string());
}

/// Every address the ranges cover, as the set the emitters read operands at
/// run time from.
pub fn mutable_addresses(ranges: &[SelfmodRange]) -> BTreeSet<i64> {
    let mut mutable = BTreeSet::new();
    for (start, end, _) in ranges {
        for addr in *start..*end {
            mutable.insert(addr as i64);
        }
    }
    mutable
}

/// The text of build/gen/z80/z80_driver.c: the image bytes, the mutable
/// ranges, the image descriptor with load address `base`, and the translated
/// program.
///
/// # Errors
///
/// [`TranslateError::Fail`] for an instruction that cannot be translated.
pub fn generate_driver(
    analysis: &Analysis,
    ranges: &[SelfmodRange],
    base: i128,
) -> TranslateResult<String> {
    let mutable = mutable_addresses(ranges);
    let mut lines = vec![
        "/* generated by tools/z80/translate.py; do not edit */".to_string(),
        "#include \"z80.h\"".to_string(),
        String::new(),
    ];
    byte_array(
        &mut lines,
        "z80_image_bytes",
        &analysis.image,
        analysis.image.len(),
    );
    lines.push(String::new());
    lines.push("static const struct z80_mutable_range z80_image_mutable[] = {".to_string());
    if ranges.is_empty() {
        lines.push("  { 0, 0 },".to_string());
    }
    for (start, end, _) in ranges {
        lines.push(format!("  {{ 0x{}, 0x{} }},", hex(*start, 4), hex(*end, 4)));
    }
    lines.push("};".to_string());
    lines.push(String::new());
    lines.push("void z80_driver_run(struct z80 *z);".to_string());
    lines.push(String::new());
    lines.push("const struct z80_image z80_driver_image = {".to_string());
    lines.push(format!("  .base = 0x{},", hex(base, 4)));
    lines.push(format!("  .size = 0x{:04X},", analysis.image.len()));
    lines.push(format!(
        "  .code_end = 0x{},",
        hex(analysis.code_end as i128, 4)
    ));
    lines.push("  .bytes = z80_image_bytes,".to_string());
    lines.push("  .mutable_ranges = z80_image_mutable,".to_string());
    lines.push(format!("  .mutable_count = {}u,", ranges.len()));
    lines.push("  .run = z80_driver_run,".to_string());
    lines.push("};".to_string());
    lines.push(String::new());
    lines.extend(program_lines(&analysis.insns, &mutable, "z80_driver_run")?);
    lines.push(String::new());
    Ok(lines.join("\n"))
}

/// The summary line translate.py prints after translating.
pub fn summary(analysis: &Analysis, image_len: usize, entry_count: usize) -> String {
    format!(
        "image={} code={} data={} instructions={} entries={} indirect={} code_writes={} ports={} ym={} bank={} psg={} mailbox={}\n",
        image_len,
        analysis.code_bytes(),
        analysis.data_bytes(),
        analysis.instructions(),
        entry_count,
        analysis.indirect.len(),
        analysis.code_writes.len(),
        analysis.ports.len(),
        analysis.accesses_of(AccessClass::Ym).len(),
        analysis.accesses_of(AccessClass::Bank).len(),
        analysis.accesses_of(AccessClass::Psg).len(),
        analysis.accesses_of(AccessClass::Mailbox).len()
    )
}

/// The `--coverage` source and its per-group instruction counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coverage {
    text: String,
    counts: BTreeMap<String, usize>,
    total: usize,
}

impl Coverage {
    /// The C source with one test function per decodable instruction.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// How many instructions each opcode group holds.
    pub fn counts(&self) -> &BTreeMap<String, usize> {
        &self.counts
    }

    /// How many instructions in all.
    pub fn total(&self) -> usize {
        self.total
    }
}

/// The opcode groups in the order the coverage line prints them.
pub const COVERAGE_GROUPS: [&str; 7] = ["main", "cb", "ed", "dd", "fd", "ddcb", "fdcb"];

/// translate.py's `--coverage`: every decodable opcode of every prefix
/// group as a one-instruction test function at 0x1000.
///
/// # Errors
///
/// [`TranslateError::Fail`] for an instruction that cannot be translated.
pub fn generate_coverage() -> TranslateResult<Coverage> {
    let mut cases: Vec<(String, Insn)> = Vec::new();
    let mut try_case = |name: String, data: [u8; 4]| -> TranslateResult<()> {
        match decode(&data, 0, 0) {
            Ok(insn) => cases.push((name, insn)),
            Err(DecodeError::Unsupported { .. }) => {}
            Err(error) => {
                return Err(TranslateError::Uncaught(Uncaught::new(
                    "z80.decode.Short",
                    error.to_string(),
                )));
            }
        }
        Ok(())
    };
    for opcode in 0..=255u8 {
        if matches!(opcode, 0xCB | 0xDD | 0xED | 0xFD) {
            continue;
        }
        try_case(format!("main_{opcode:02X}"), [opcode, 0, 0, 0])?;
    }
    for (prefix, label) in [(0xCB, "cb"), (0xED, "ed"), (0xDD, "dd"), (0xFD, "fd")] {
        for opcode in 0..=255u8 {
            try_case(format!("{label}_{opcode:02X}"), [prefix, opcode, 0, 0])?;
        }
    }
    for (prefix, label) in [(0xDD, "ddcb"), (0xFD, "fdcb")] {
        for opcode in 0..=255u8 {
            try_case(
                format!("{label}_{opcode:02X}"),
                [prefix, 0xCB, 0x00, opcode],
            )?;
        }
    }
    let mut lines = vec![
        "/* generated by tools/z80/translate.py --coverage; do not edit */".to_string(),
        "#include \"z80.h\"".to_string(),
        String::new(),
    ];
    for (index, (_, insn)) in cases.iter().enumerate() {
        lines.extend(one_lines(
            insn,
            &BTreeSet::new(),
            &format!("z80_cov_{index:03}"),
            0x1000,
        )?);
        lines.push(String::new());
    }
    let mut counts = BTreeMap::new();
    for (name, _) in &cases {
        let group = name.split('_').next().unwrap_or("").to_string();
        *counts.entry(group).or_insert(0) += 1;
    }
    Ok(Coverage {
        text: lines.join("\n"),
        counts,
        total: cases.len(),
    })
}

/// The line `--coverage` prints: the count of each group, then the total.
pub fn coverage_line(coverage: &Coverage) -> String {
    let parts: Vec<String> = COVERAGE_GROUPS
        .iter()
        .filter_map(|key| {
            coverage
                .counts
                .get(*key)
                .map(|count| format!("{key}={count}"))
        })
        .collect();
    format!("coverage {} total={}\n", parts.join(" "), coverage.total)
}

fn is_ascii_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// `bytes.fromhex` after translate.py's `,`/`0x` clean-up.
///
/// # Errors
///
/// [`TranslateError::Fail`] for text that is not hex bytes.
pub fn parse_hex_bytes(text: &str) -> TranslateResult<Vec<u8>> {
    let cleaned = text.replace(',', " ").replace("0x", " ").replace("0X", " ");
    let invalid = || TranslateError::Fail(format!("--one needs hex bytes, got {}", repr_str(text)));
    if !cleaned.is_ascii() {
        return Err(invalid());
    }
    let bytes = cleaned.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    loop {
        while index < bytes.len() && is_ascii_space(bytes[index]) {
            index += 1;
        }
        if index == bytes.len() {
            return Ok(out);
        }
        let high = (bytes[index] as char).to_digit(16).ok_or_else(invalid)?;
        let low = bytes
            .get(index + 1)
            .and_then(|byte| (*byte as char).to_digit(16))
            .ok_or_else(invalid)?;
        out.push((high * 16 + low) as u8);
        index += 2;
    }
}

/// The source `--one` writes for the instruction in `data` at `at`, and the
/// instruction's text for its message; `name` is the C function's name.
///
/// # Errors
///
/// [`TranslateError::Fail`] for bytes that do not decode or translate; an
/// uncaught `OverflowError` for an `at` past 64 bits.
pub fn generate_one(data: &[u8], at: i128, name: &str) -> TranslateResult<(String, String)> {
    let wrapped = (at & 0xFFFF) as i64;
    let insn = decode(data, wrapped, wrapped).map_err(|error| match error {
        DecodeError::Unsupported { .. } => TranslateError::Fail(error.to_string()),
        DecodeError::Short { .. } => TranslateError::Fail(format!(
            "cannot decode {} at {}: {error}",
            repr_bytes(data),
            hex(at, 4)
        )),
    })?;
    let label_at = i64::try_from(at).map_err(|_| {
        Uncaught::new(
            "OverflowError",
            format!("--at {} does not fit in 64 bits", hex(at, 0)),
        )
    })?;
    let mut lines = vec![
        "/* generated by tools/z80/translate.py --one; do not edit */".to_string(),
        "#include \"z80.h\"".to_string(),
        String::new(),
    ];
    lines.extend(one_lines(&insn, &BTreeSet::new(), name, label_at)?);
    lines.push(String::new());
    Ok((lines.join("\n"), insn.text))
}

/// The entries as the analysis's addresses.
///
/// # Errors
///
/// An uncaught `OverflowError` for an entry past 64 bits.
pub fn entries_as_addresses(entries: &[i128]) -> TranslateResult<Vec<i64>> {
    entries
        .iter()
        .map(|entry| {
            i64::try_from(*entry).map_err(|_| {
                TranslateError::Uncaught(Uncaught::new(
                    "OverflowError",
                    format!("entry {} does not fit in 64 bits", hex(*entry, 0)),
                ))
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::analyze;

    fn analysis_of(image: &[u8]) -> Analysis {
        analyze(image, 0, &[0], Some(image.len() as i64)).unwrap()
    }

    fn fail_message<T: std::fmt::Debug>(result: TranslateResult<T>) -> String {
        match result.unwrap_err() {
            TranslateError::Fail(message) => message,
            TranslateError::Uncaught(uncaught) => panic!("uncaught {uncaught}"),
        }
    }

    fn range(start: i128, end: i128) -> SelfmodRange {
        (start, end, String::new())
    }

    #[test]
    fn parse_image_txt_reads_the_first_content_line() {
        // Arrange
        let text = "# image\n\n10 0 5 ABCDEF driver\nignored\n";

        // Act
        let line = parse_image_txt(text, "image.txt").unwrap();

        // Assert
        assert_eq!((line.source(), line.base(), line.size()), (0x10, 0, 5));
        assert_eq!(line.expected(), "abcdef");
        assert_eq!(line.name(), "driver");
    }

    #[test]
    fn parse_image_txt_errors_match_python() {
        // Arrange
        let short = "1 2 3\n";
        let empty = "# nothing\n";
        let not_hex = "zz 0 5 aa name\n";

        // Act
        let short = fail_message(parse_image_txt(short, "i"));
        let empty = fail_message(parse_image_txt(empty, "i"));
        let not_hex = parse_image_txt(not_hex, "i").unwrap_err();

        // Assert
        assert_eq!(short, "i:1: expected SOURCE BASE SIZE SHA1 NAME");
        assert_eq!(empty, "i: no image line");
        assert_eq!(
            not_hex.to_string(),
            "ValueError: invalid literal for int() with base 16: 'zz'"
        );
    }

    #[test]
    fn py_slice_clamps_and_counts_from_the_end() {
        // Arrange
        let data = [0, 1, 2, 3, 4];

        // Act
        let slices = [
            py_slice(&data, 1, 3),
            py_slice(&data, -2, 9),
            py_slice(&data, 4, 2),
            py_slice(&data, -9, 1),
        ];

        // Assert
        assert_eq!(slices, [&[1, 2][..], &[3, 4], &[], &[0]]);
    }

    #[test]
    fn extract_image_checks_range_and_digest() {
        // Arrange
        let rom = [9, 8, 7, 6];
        let digest = sha1_hex(&[8, 7]);
        let good = parse_image_txt(&format!("1 0 2 {digest} d"), "i").unwrap();
        let past = parse_image_txt(&format!("3 0 2 {digest} d"), "i").unwrap();
        let wrong = parse_image_txt("0 0 2 00 d", "i").unwrap();

        // Act
        let image = extract_image(&rom, &good).unwrap();
        let past = fail_message(extract_image(&rom, &past));
        let wrong = fail_message(extract_image(&rom, &wrong));

        // Assert
        assert_eq!(image, [8, 7]);
        assert_eq!(past, "image range 000003+2 is past the end of the ROM");
        assert_eq!(
            wrong,
            format!(
                "image SHA-1 is {}, db/z80/image.txt says 00",
                sha1_hex(&[9, 8])
            )
        );
    }

    #[test]
    fn parse_entries_reads_addresses_and_refuses_bad_lines() {
        // Arrange
        let text = "0000 reset\n0038 interrupt handler\n";

        // Act
        let entries = parse_entries(text, "e").unwrap();
        let missing_name = fail_message(parse_entries("0000\n", "e"));
        let none = fail_message(parse_entries("# none\n", "e"));

        // Assert
        assert_eq!(entries, [0, 0x38]);
        assert_eq!(missing_name, "e:1: expected ADDRESS NAME");
        assert_eq!(none, "e: no entries");
    }

    #[test]
    fn parse_selfmod_reads_ranges_with_optional_reasons() {
        // Arrange
        let text = "10 12 patched operand\n20 21\n";

        // Act
        let ranges = parse_selfmod(text, "s").unwrap();
        let empty = fail_message(parse_selfmod("5 5\n", "s"));
        let short = fail_message(parse_selfmod("5\n", "s"));

        // Assert
        assert_eq!(
            ranges,
            [
                (0x10, 0x12, "patched operand".to_string()),
                (0x20, 0x21, String::new())
            ]
        );
        assert_eq!(empty, "s:1: empty range");
        assert_eq!(short, "s:1: expected START END [reason]");
    }

    #[test]
    fn interval_union_merges_and_finds_the_first_common_address() {
        // Arrange
        let mut union = IntervalUnion::default();

        // Act
        union.insert(10, 20);
        union.insert(30, 40);
        union.insert(20, 25);

        // Assert
        assert_eq!(union.by_start, BTreeMap::from([(10, 25), (30, 40)]));
        assert_eq!(union.first_common(0, 10), None);
        assert_eq!(union.first_common(5, 12), Some(10));
        assert_eq!(union.first_common(24, 35), Some(24));
        assert_eq!(union.first_common(26, 50), Some(30));
        assert!(union.contains(39) && !union.contains(40));
    }

    #[test]
    fn validate_selfmod_accepts_declared_operand_writes() {
        // Arrange
        let analysis = analysis_of(&[0x21, 0x01, 0x00, 0x77, 0x76]);

        // Act
        let operands = validate_selfmod(&analysis, &[range(1, 2)]).unwrap();

        // Assert
        assert_eq!(operands, operand_map(&analysis.insns));
        assert_eq!(operands.get(&1), Some(&(0, 1, "imm")));
    }

    #[test]
    fn validate_selfmod_errors_match_python() {
        // Arrange
        let operand_write = analysis_of(&[0x21, 0x01, 0x00, 0x77, 0x76]);
        let opcode_write = analysis_of(&[0x21, 0x03, 0x00, 0x77, 0x76]);

        // Act
        let twice = fail_message(validate_selfmod(
            &operand_write,
            &[range(1, 2), range(0, 4), range(2, 3)],
        ));
        let undeclared = fail_message(validate_selfmod(&operand_write, &[]));
        let unwritten = fail_message(validate_selfmod(&operand_write, &[range(1, 3)]));
        let not_operand = fail_message(validate_selfmod(&opcode_write, &[range(3, 4)]));

        // Assert
        assert_eq!(twice, "selfmod range covers 0001 twice");
        assert_eq!(
            undeclared,
            "0001 is written by the driver but is not in db/z80/selfmod.txt"
        );
        assert_eq!(
            unwritten,
            "db/z80/selfmod.txt lists 0002 but the driver never writes it"
        );
        assert_eq!(
            not_operand,
            "0003 is written but is not an operand byte of a translated instruction"
        );
    }

    #[test]
    fn mutable_addresses_lists_every_covered_address() {
        // Arrange
        let ranges = [range(1, 3), range(7, 8)];

        // Act
        let mutable = mutable_addresses(&ranges);

        // Assert
        assert_eq!(mutable, BTreeSet::from([1, 2, 7]));
    }

    #[test]
    fn generate_driver_and_summary_match_python() {
        // Arrange
        let analysis = analysis_of(&[0x21, 0x00, 0x40, 0x77, 0x76]);

        // Act
        let driver = generate_driver(&analysis, &[], 0).unwrap();
        let line = summary(&analysis, 5, 1);

        // Assert
        assert!(driver.starts_with("/* generated by tools/z80/translate.py; do not edit */\n#include \"z80.h\"\n\nstatic const uint8_t z80_image_bytes[5] = {\n  0x21, 0x00, 0x40, 0x77, 0x76,\n};\n\nstatic const struct z80_mutable_range z80_image_mutable[] = {\n  { 0, 0 },\n};\n"));
        assert!(driver.contains("  .base = 0x0000,\n  .size = 0x0005,\n  .code_end = 0x0005,\n"));
        assert!(driver.ends_with("    z->pc = 0x0005;\n    return;\n  }\n}\n"));
        assert_eq!(
            line,
            "image=5 code=5 data=0 instructions=3 entries=1 indirect=0 code_writes=0 ports=0 ym=1 bank=0 psg=0 mailbox=0\n"
        );
    }

    #[test]
    fn coverage_counts_every_group() {
        // Arrange
        let groups = COVERAGE_GROUPS;

        // Act
        let coverage = generate_coverage().unwrap();

        // Assert
        assert_eq!(
            coverage_line(&coverage),
            "coverage main=252 cb=248 ed=76 dd=39 fd=39 ddcb=31 fdcb=31 total=716\n"
        );
        assert_eq!(coverage.counts().len(), groups.len());
        assert_eq!(coverage.total(), 716);
        assert!(
            coverage
                .text()
                .contains("void z80_cov_715(struct z80 *z)\n")
        );
    }

    #[test]
    fn parse_hex_bytes_follows_the_python_clean_up() {
        // Arrange
        let texts = ["0x3E,0x12", "ED B0", "", "3"];

        // Act
        let parsed: Vec<_> = texts.iter().map(|text| parse_hex_bytes(text)).collect();

        // Assert
        assert_eq!(parsed[0], Ok(vec![0x3E, 0x12]));
        assert_eq!(parsed[1], Ok(vec![0xED, 0xB0]));
        assert_eq!(parsed[2], Ok(vec![]));
        assert_eq!(
            parsed[3],
            Err(TranslateError::Fail(
                "--one needs hex bytes, got '3'".to_string()
            ))
        );
    }

    #[test]
    fn generate_one_names_the_instruction_or_the_failure() {
        // Arrange
        let nop = [0x00];
        let short = [0x21];

        // Act
        let (text, insn_text) = generate_one(&nop, 0x1000, "one").unwrap();
        let short = fail_message(generate_one(&short, 0x1000, "one"));

        // Assert
        assert_eq!(insn_text, "nop");
        assert!(text.contains("void one(struct z80 *z)\n"));
        assert_eq!(
            short,
            "cannot decode b'!' at 1000: truncated instruction at 1001"
        );
    }

    #[test]
    fn entries_past_64_bits_overflow() {
        // Arrange
        let entries = [0x38, 1i128 << 70];

        // Act
        let first = entries_as_addresses(&entries[..1]).unwrap();
        let error = entries_as_addresses(&entries).unwrap_err();

        // Assert
        assert_eq!(first, [0x38]);
        assert!(matches!(error, TranslateError::Uncaught(_)));
    }
}

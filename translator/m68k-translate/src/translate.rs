//! The whole-image translation of `tools/translate.py`: segments, the
//! prepared database, program-counter high bytes, and every file of the game
//! tree and the record-all verify tree, as text.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use m68k_analysis::deferral::{self, DeferralFunction};
use m68k_analysis::python::{hex06, parse_int, repr_str};
use m68k_analysis::{Analysis, Db, analyze};
use m68k_core::{Image, opcode_table};
use rayon::prelude::*;

use crate::error::TranslateError;
use crate::metadata::metadata_json;
use crate::program::{FunctionBody, Program, segment_array_name};
use crate::replacements::{Replacements, sync_points_of};
use crate::sync::validate_sync_lists;

/// The most instructions one `gen_NNN.c` holds before the next file starts
/// (`MAX_INSTRUCTIONS_PER_FILE`).
pub const MAX_INSTRUCTIONS_PER_FILE: usize = 2500;

/// The report file, which is always rewritten.
pub const REPORT_FILE: &str = "translate_report.txt";

const HEADER: &str = "#include \"gen.h\"\n";

const EMPTY_NAMES: &str = "{\"functions\": {}, \"ram\": {}}\n";

/// The logical program-counter high byte of RAM segments, by segment base.
pub type PcHighs = BTreeMap<i64, i64>;

/// One `--segment BASE:FILE[:NAME[:PC_HIGH]]` argument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SegmentSpec {
    base: i64,
    file: String,
    name: String,
    pc_high: Option<String>,
}

impl SegmentSpec {
    /// Parses `spec` as far as Python does before it opens the file: the
    /// field count and the base.
    ///
    /// # Errors
    ///
    /// A `ValueError` when there are not 2 to 4 fields or the base is not
    /// hexadecimal.
    pub fn parse(spec: &str) -> Result<SegmentSpec, TranslateError> {
        let fields: Vec<&str> = spec.split(':').collect();
        if !matches!(fields.len(), 2..=4) {
            return Err(TranslateError::value(format!(
                "--segment needs BASE:FILE[:NAME[:PC_HIGH]], got {}",
                repr_str(spec)
            )));
        }
        let base = parse_int(fields[0], 16)
            .map_err(|error| TranslateError::value(error.message))?
            .mask();
        let file = fields[1].to_string();
        let name = match fields.get(2) {
            Some(name) => (*name).to_string(),
            None => file.rsplit('/').next().unwrap_or_default().to_string(),
        };
        Ok(SegmentSpec {
            base,
            file,
            name,
            pc_high: fields.get(3).map(|high| (*high).to_string()),
        })
    }

    /// The file holding the segment's bytes.
    pub fn file(&self) -> &str {
        &self.file
    }

    /// Adds the segment's `data` to `image` and records an explicit high
    /// byte in `explicit_highs`.
    ///
    /// # Errors
    ///
    /// A `ValueError` when the segment does not fit or overlaps another, or
    /// when the high byte is not hexadecimal.
    pub fn add_to(
        &self,
        image: &mut Image,
        data: &[u8],
        explicit_highs: &mut PcHighs,
    ) -> Result<(), TranslateError> {
        image.add_segment(self.base, data, &self.name)?;
        if let Some(high) = &self.pc_high {
            let high = parse_int(high, 16)
                .map_err(|error| TranslateError::value(error.message))?
                .mask();
            explicit_highs.insert(self.base, high & 0xFF);
        }
        Ok(())
    }
}

/// Python's text-mode newline translation: `\r\n` and lone `\r` become
/// `\n`, as `open(path, "r")` reads a file.
pub fn universal_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// The database with every in-image replacement address added as an entry
/// (`prepare_db`), so the analysis gives each one a body.
///
/// Python copies the database to a temporary directory; this builds the copy
/// in memory and keeps `db.dir` for messages. A missing file of the copy is
/// empty, and an empty `names.json` gets empty tables, as in the Python.
pub fn prepare_db(db: &Db, image: &Image, replacements: &Replacements) -> Db {
    let extra: Vec<String> = replacements
        .sorted_iter()
        .filter(|(addr, _)| image.contains(**addr))
        .map(|(&addr, item)| format!("{} replacement {}", hex06(addr), item.symbol))
        .collect();
    if extra.is_empty() {
        return db.clone();
    }
    let text_of = |text: &Option<String>| {
        if db.dir.is_empty() {
            String::new()
        } else {
            text.clone().unwrap_or_default()
        }
    };
    let mut entries = text_of(&db.entries);
    if !entries.is_empty() && !entries.ends_with('\n') {
        entries.push('\n');
    }
    entries.push_str(&extra.join("\n"));
    entries.push('\n');
    let names = Some(text_of(&db.names))
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| EMPTY_NAMES.to_string());
    Db {
        dir: db.dir.clone(),
        entries: Some(entries),
        indirect: Some(text_of(&db.indirect)),
        indirect_sites: Some(text_of(&db.indirect_sites)),
        names: Some(names),
    }
}

/// The logical high byte of each RAM segment's program counter
/// (`infer_pc_highs`).
///
/// The 68000 keeps all 32 bits of a jump target, so a segment entered by
/// `jmp $9000.w` runs at $FFFF9000 and its PC-relative operands and pushed
/// return addresses use the high byte $FF. A static transfer from outside
/// the segment is the evidence; a segment whose transfers disagree keeps 0.
pub fn infer_pc_highs(analysis: &Analysis) -> PcHighs {
    let image = &analysis.image;
    let mut found: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
    for function in analysis.functions.values() {
        let source = image.segment_index_of(function.entry);
        for insn in function.insns.values() {
            let Some(target) = insn.target else {
                continue;
            };
            let Some(index) = image.segment_index_of(target & 0xFF_FFFF) else {
                continue;
            };
            if Some(index) == source || image.segments[index].base == 0 {
                continue;
            }
            found
                .entry(i64::from(image.segments[index].base))
                .or_default()
                .insert((target >> 24) & 0xFF);
        }
    }
    found
        .into_iter()
        .filter_map(|(base, values)| match values.first() {
            Some(&high) if values.len() == 1 => Some((base, high)),
            Some(_) | None => None,
        })
        .collect()
}

/// One entry of the function table as the files hold it (`function_units`):
/// a translated body with its game wrapper, or an external wrapper.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    entry: i64,
    instructions: usize,
    segments: Vec<usize>,
    body: Option<FunctionBody>,
    wrapper: String,
}

/// Translates every entry of `program` (`function_units`), in parallel, and
/// accounts the counters and costs in entry order.
///
/// # Errors
///
/// The first error of [`Program::function_body`] in entry order.
pub fn function_units(program: &mut Program) -> Result<Vec<Unit>, TranslateError> {
    let shared: &Program = program;
    let translated: Vec<_> = shared
        .entries()
        .par_iter()
        .map(|&entry| match shared.functions().get(&entry) {
            None => Ok((None, None)),
            Some(function) => shared
                .function_body(function)
                .map(|body| (Some(shared.segments_of(function)), Some(body))),
        })
        .collect();
    let entries = program.entries().to_vec();
    let mut units = Vec::with_capacity(entries.len());
    for (entry, result) in entries.into_iter().zip(translated) {
        let (segments, translated) = result?;
        let unit = match translated {
            Some(translated) => {
                program.account(&translated.stats, &translated.costs);
                Unit {
                    entry,
                    instructions: translated.costs.len(),
                    segments: segments.unwrap_or_default(),
                    body: Some(translated.body),
                    wrapper: program.game_wrapper_code(entry),
                }
            }
            None => {
                let symbol = program
                    .replacements()
                    .get(&entry)
                    .expect("an entry without a body is a replacement");
                Unit {
                    entry,
                    instructions: 0,
                    segments: Vec::new(),
                    body: None,
                    wrapper: program.external_wrapper_code(entry, symbol),
                }
            }
        };
        units.push(unit);
    }
    Ok(units)
}

/// A generated file: its name in the tree and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedFile {
    name: String,
    contents: String,
}

impl GeneratedFile {
    fn new(name: impl Into<String>, contents: String) -> GeneratedFile {
        GeneratedFile {
            name: name.into(),
            contents,
        }
    }

    /// The file name, without a directory.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The file's text.
    pub fn contents(&self) -> &str {
        &self.contents
    }
}

/// The files of one output tree, in the order the Python writes them: the
/// header, the function files (after which stale `gen_NNN.c` files are
/// removed), then the rest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedTree {
    /// `gen.h`.
    pub header: GeneratedFile,
    /// `gen_000.c`, `gen_001.c`, ...
    pub function_files: Vec<GeneratedFile>,
    /// `gen_functab.c`, `gen_cycles.c`, and in the game tree
    /// `functions.json` and `deferred.txt`.
    pub support: Vec<GeneratedFile>,
}

impl GeneratedTree {
    /// Every file, in write order.
    pub fn files(&self) -> impl Iterator<Item = &GeneratedFile> {
        std::iter::once(&self.header)
            .chain(&self.function_files)
            .chain(&self.support)
    }
}

/// Everything one translation writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Translation {
    /// The game tree (`--out`).
    pub game: GeneratedTree,
    /// The record-all tree for the verifier (`--verify-out`).
    pub verify: GeneratedTree,
    /// `translate_report.txt` of the game tree, also printed.
    pub report: String,
}

fn segment_arrays(program: &Program, segments: &[usize], out: &mut String) {
    for &index in segments {
        let segment = program.segment(index);
        let _ = writeln!(
            out,
            "static const uint8_t {}[{}u] = {{",
            segment_array_name(segment),
            segment.len()
        );
        for chunk in segment.data.chunks(16) {
            out.push_str("  ");
            for (position, byte) in chunk.iter().enumerate() {
                if position > 0 {
                    out.push(' ');
                }
                let _ = write!(out, "0x{byte:02X},");
            }
            out.push('\n');
        }
        out.push_str("};\n");
    }
}

fn function_file(program: &Program, units: &[Unit], record_all: bool) -> String {
    let mut out =
        String::with_capacity(units.iter().map(|unit| unit.instructions).sum::<usize>() * 200);
    out.push_str(HEADER);
    out.push('\n');
    let mut segments: Vec<usize> = Vec::new();
    for unit in units {
        for &index in &unit.segments {
            if !segments.contains(&index) {
                segments.push(index);
            }
        }
    }
    if !segments.is_empty() {
        segment_arrays(program, &segments, &mut out);
        out.push('\n');
    }
    for unit in units {
        match &unit.body {
            None => out.push_str(&unit.wrapper),
            Some(body) if record_all => {
                body.write_named(&format!("orig_{}", hex06(unit.entry)), &mut out);
                out.push_str(&program.record_wrapper_code(unit.entry));
            }
            Some(body) => {
                body.write_named(&program.name_of(unit.entry), &mut out);
                out.push_str(&unit.wrapper);
            }
        }
    }
    out
}

/// Splits `units` into files of at most [`MAX_INSTRUCTIONS_PER_FILE`]
/// instructions (a unit is never split, so one larger unit gets a file of its
/// own) and writes them (`write_function_files`).
pub fn function_files(program: &Program, units: &[Unit], record_all: bool) -> Vec<GeneratedFile> {
    let mut groups: Vec<&[Unit]> = Vec::new();
    let mut start = 0;
    let mut count = 0;
    for (index, unit) in units.iter().enumerate() {
        if index > start && count + unit.instructions > MAX_INSTRUCTIONS_PER_FILE {
            groups.push(&units[start..index]);
            start = index;
            count = 0;
        }
        count += unit.instructions;
    }
    if start < units.len() {
        groups.push(&units[start..]);
    }
    groups
        .par_iter()
        .enumerate()
        .map(|(index, group)| {
            GeneratedFile::new(
                format!("gen_{index:03}.c"),
                function_file(program, group, record_all),
            )
        })
        .collect()
}

/// `gen.h` (`write_header`).
pub fn header(program: &Program, record_all: bool) -> GeneratedFile {
    let mut lines: Vec<String> = [
        "#ifndef RISTAR_GEN_H",
        "#define RISTAR_GEN_H",
        "",
        "#include <stdint.h>",
        "#include <string.h>",
        "",
        "#include \"m68k.h\"",
        "#include \"bus.h\"",
        "",
        "extern const uint8_t m68k_opcode_cycles[65536];",
        "",
    ]
    .map(String::from)
    .to_vec();
    if record_all {
        lines.extend(
            [
                "void m68k_record_enter(uint32_t pc, struct cpu *c);",
                "void m68k_record_leave(uint32_t pc, struct cpu *c);",
                "",
            ]
            .map(String::from),
        );
    }
    lines.extend(program.prototypes(record_all));
    lines.push(String::new());
    lines.push("#endif".to_string());
    GeneratedFile::new("gen.h", lines.join("\n") + "\n")
}

/// `gen_functab.c`, the table of every entry (`write_functab`).
pub fn functab(program: &Program) -> GeneratedFile {
    let mut out = String::with_capacity(program.entries().len() * 32 + 256);
    out.push_str(HEADER);
    out.push_str("\nconst struct m68k_func m68k_functab[] = {\n");
    for &entry in program.entries() {
        let name = hex06(entry);
        let _ = writeln!(out, "  {{ 0x{name}u, fn_{name} }},");
    }
    out.push_str(
        "};\nconst unsigned m68k_functab_len = sizeof m68k_functab / sizeof m68k_functab[0];\n",
    );
    GeneratedFile::new("gen_functab.c", out)
}

/// `gen_cycles.c`, the base cycle table by opcode (`write_cycles`).
pub fn cycles() -> GeneratedFile {
    let table = opcode_table();
    let mut out = String::with_capacity(table.len() * 5 + 128);
    out.push_str("#include <stdint.h>\n\nconst uint8_t m68k_opcode_cycles[65536] = {\n");
    for chunk in table.chunks(16) {
        out.push_str("  ");
        for (position, cycles) in chunk.iter().enumerate() {
            if position > 0 {
                out.push(' ');
            }
            let _ = write!(out, "{cycles},");
        }
        out.push('\n');
    }
    out.push_str("};\n");
    GeneratedFile::new("gen_cycles.c", out)
}

/// The text of `translate_report.txt` (`write_report`).
pub fn report(program: &Program, files: usize, deferred: usize) -> String {
    let stats = program.stats();
    let mut untranslated: Vec<(&str, u64)> = stats
        .untranslated
        .iter()
        .map(|(&op, &count)| (op, count))
        .collect();
    untranslated.sort_by_key(|&(op, count)| (std::cmp::Reverse(count), op));
    let mut out = String::new();
    let _ = writeln!(out, "functions: {}", program.entries().len());
    let _ = writeln!(out, "instructions: {}", stats.instructions);
    let _ = writeln!(
        out,
        "untranslated instructions: {}",
        untranslated.iter().map(|&(_, count)| count).sum::<u64>()
    );
    for (op, count) in untranslated {
        let _ = writeln!(out, "untranslated {op}: {count}");
    }
    let _ = writeln!(out, "tail calls: {}", stats.tail_calls);
    let _ = writeln!(out, "calls through m68k_jump: {}", stats.jump_calls);
    let _ = writeln!(out, "files: {files}");
    let _ = writeln!(out, "deferred instructions: {deferred}");
    out
}

/// Translates `image` (`translate` without the file system): analyses it
/// with `db` prepared for `replacements`, translates every function, checks
/// the sync lists and the deferral set, and returns both trees and the
/// report.
///
/// `explicit_highs` are the `PC_HIGH` fields of the segments; they override
/// the inferred high bytes.
///
/// # Errors
///
/// The analysis's errors, the errors of [`Program::function_body`], a
/// `SyncListError` from [`validate_sync_lists`], or a `SyncListError`
/// `deferral set: ...` when the deferred set breaks a deferral rule.
pub fn translate(
    image: Image,
    explicit_highs: &PcHighs,
    replacements: &Replacements,
    db: &Db,
) -> Result<Translation, TranslateError> {
    let prepared = prepare_db(db, &image, replacements);
    let analysis = analyze(image, Some(&prepared))?;
    let mut pc_highs = infer_pc_highs(&analysis);
    pc_highs.extend(explicit_highs.iter().map(|(&base, &high)| (base, high)));
    let symbols = replacements
        .iter()
        .map(|(&addr, item)| (addr, item.symbol.clone()));
    let mut program = Program::new(analysis, symbols, pc_highs);
    let units = function_units(&mut program)?;
    let deferred = validate_sync_lists(&program, replacements)?;
    let metadata = program.metadata()?;
    let deferral_view: Vec<DeferralFunction> =
        metadata.iter().map(|item| item.to_deferral()).collect();
    deferral::check(&deferral_view, &deferred, &sync_points_of(replacements))
        .map_err(|error| TranslateError::sync_list(format!("deferral set: {}", error.message)))?;
    let cycles = cycles();
    let (game_files, verify_files) = rayon::join(
        || function_files(&program, &units, false),
        || function_files(&program, &units, true),
    );
    let report = report(&program, game_files.len(), deferred.len());
    let game = GeneratedTree {
        header: header(&program, false),
        function_files: game_files,
        support: vec![
            functab(&program),
            cycles.clone(),
            GeneratedFile::new("functions.json", metadata_json(&metadata)),
            GeneratedFile::new("deferred.txt", deferral::format_set(&deferred)),
        ],
    };
    let verify = GeneratedTree {
        header: header(&program, true),
        function_files: verify_files,
        support: vec![functab(&program), cycles],
    };
    Ok(Translation {
        game,
        verify,
        report,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::tests::{program_of, rom_with};
    use crate::replacements::Replacement;

    #[test]
    fn segment_specs_parse_like_python() {
        let spec = SegmentSpec::parse("FF9000:build/gen/ram.bin").expect("valid");
        let named = SegmentSpec::parse("0x9000:a.bin:ram:ff").expect("valid");

        assert_eq!(spec.file(), "build/gen/ram.bin");
        assert_eq!(spec.name, "ram.bin");
        assert_eq!(named.base, 0x9000);
        assert_eq!(named.pc_high.as_deref(), Some("ff"));
        assert_eq!(
            SegmentSpec::parse("FF9000")
                .expect_err("one field")
                .message(),
            "--segment needs BASE:FILE[:NAME[:PC_HIGH]], got 'FF9000'"
        );
        assert_eq!(
            SegmentSpec::parse("G:a").expect_err("bad base").message(),
            "invalid literal for int() with base 16: 'G'"
        );
    }

    #[test]
    fn explicit_high_bytes_are_masked() {
        let mut image = Image::new();
        let mut highs = PcHighs::new();
        let spec = SegmentSpec::parse("FF9000:a.bin:ram:1FE").expect("valid");

        spec.add_to(&mut image, &[0x4E, 0x75], &mut highs)
            .expect("fits");

        assert_eq!(highs, PcHighs::from([(0xFF_9000, 0xFE)]));
        let bad = SegmentSpec::parse("FF8000:a.bin:x:zz").expect("valid");
        let error = bad
            .add_to(&mut image, &[0], &mut highs)
            .expect_err("bad high");
        assert_eq!(
            error.message(),
            "invalid literal for int() with base 16: 'zz'"
        );
    }

    #[test]
    fn newlines_translate_like_text_mode() {
        assert_eq!(universal_newlines("a\r\nb\rc\n"), "a\nb\nc\n");
    }

    #[test]
    fn prepared_database_adds_in_image_replacements() {
        let image = Image::from_rom(&[0; 0x400]).expect("fits");
        let mut replacements = Replacements::new();
        for (addr, sync) in [
            (0x300, Some(vec![])),
            (0xFF_0000, None),
            (0x200, Some(vec![])),
        ] {
            replacements.insert(
                addr,
                Replacement {
                    addr,
                    symbol: format!("s{addr:X}"),
                    sync,
                },
            );
        }
        let db = Db {
            dir: "db".to_string(),
            entries: Some("0100 boot".to_string()),
            ..Db::default()
        };

        let prepared = prepare_db(&db, &image, &replacements);

        assert_eq!(
            prepared.entries.as_deref(),
            Some("0100 boot\n000200 replacement s200\n000300 replacement s300\n")
        );
        assert_eq!(prepared.indirect.as_deref(), Some(""));
        assert_eq!(prepared.names.as_deref(), Some(EMPTY_NAMES));
        assert_eq!(prepare_db(&db, &image, &Replacements::new()), db);
    }

    #[test]
    fn files_split_at_the_instruction_limit() {
        let program = program_of(rom_with(&[(0x200, &[0x4E75])]), &[]);
        let unit = |entry, instructions| Unit {
            entry,
            instructions,
            segments: Vec::new(),
            body: None,
            wrapper: format!("/* {entry} */\n"),
        };
        let units = [
            unit(1, 2000),
            unit(2, 500),
            unit(3, 1),
            unit(4, 3000),
            unit(5, 0),
        ];

        let files = function_files(&program, &units, false);

        let names: Vec<&str> = files.iter().map(GeneratedFile::name).collect();
        assert_eq!(names, ["gen_000.c", "gen_001.c", "gen_002.c", "gen_003.c"]);
        assert_eq!(
            files[0].contents(),
            "#include \"gen.h\"\n\n/* 1 */\n/* 2 */\n"
        );
        assert_eq!(files[2].contents(), "#include \"gen.h\"\n\n/* 4 */\n");
        assert_eq!(files[3].contents(), "#include \"gen.h\"\n\n/* 5 */\n");
    }

    #[test]
    fn tables_and_report_have_python_layout() {
        let mut program = program_of(rom_with(&[(0x200, &[0x4E75])]), &[]);
        let mut units = function_units(&mut program).expect("valid");
        units.truncate(1);

        let table = functab(&program);
        let text = report(&program, 1, 0);
        let cycles = cycles();

        assert!(table.contents().contains("  { 0x000200u, fn_000200 },\n"));
        assert!(text.starts_with("functions: 1\ninstructions: 1\nuntranslated instructions: 0\n"));
        assert!(text.ends_with("files: 1\ndeferred instructions: 0\n"));
        assert_eq!(cycles.contents().lines().count(), 4096 + 4);
        assert!(
            header(&program, true)
                .contents()
                .contains("void orig_000200(struct cpu *c);")
        );
    }

    #[test]
    fn segment_arrays_list_sixteen_bytes_a_row() {
        let mut image = rom_with(&[(0x200, &[0x4E75])]);
        image.add_segment(0xFF_9000, &[1; 17], "ram").expect("fits");
        let program = program_of(image, &[]);
        let mut out = String::new();

        segment_arrays(&program, &[1], &mut out);

        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(
            lines[0],
            "static const uint8_t seg_FF9000_expected[17u] = {"
        );
        assert_eq!(lines[1].matches("0x01,").count(), 16);
        assert_eq!(lines[2], "  0x01,");
        assert_eq!(lines[3], "};");
    }
}

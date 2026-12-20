//! Dumps the analysis library's results for the parity check
//! `tests/translator/check_m68k_analysis.py`.
//!
//! Reads one JSON case per stdin line and writes, per case, the lines the
//! check's Python mirror writes for the same case, then `@@END`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufRead, BufWriter, Write};
use std::process::ExitCode;

use anyhow::{Context, Result, anyhow, bail};

use m68k_analysis::deferral::{self, DeferralFunction};
use m68k_analysis::indirect_db::{self, SiteDb};
use m68k_analysis::json::{self, Json};
use m68k_analysis::objscript;
use m68k_analysis::{Analysis, DB_FILES, Db, Error, analyze, join_path};
use m68k_core::{EA, Flow, Image, Insn, format_insn};

const USAGE: &str = "usage: m68k-analysis-dump < CASES.jsonl\n\
    Each input line is a JSON case; each case's output ends with a line @@END.";

fn python_bool(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

fn optional<T: ToString>(value: Option<T>) -> String {
    value.map_or_else(|| "None".to_string(), |value| value.to_string())
}

fn ints<'a>(values: impl IntoIterator<Item = &'a i64>) -> String {
    values
        .into_iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn js(text: &str) -> String {
    Json::str(text).dumps()
}

fn ea_fields(operand: &Option<EA>) -> String {
    match operand {
        None => "None".to_string(),
        Some(ea) => format!(
            "{},{},{},{},{},{},{}",
            ea.mode.name(),
            ea.reg,
            ea.disp,
            ea.xreg,
            python_bool(ea.xareg),
            python_bool(ea.xlong),
            ea.value
        ),
    }
}

fn insn_line(insn: &Insn) -> String {
    let words: Vec<String> = insn.words.iter().map(u16::to_string).collect();
    format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        insn.addr,
        insn.length,
        insn.op.name(),
        insn.size,
        ea_fields(&insn.src),
        ea_fields(&insn.dst),
        optional(insn.cond),
        optional(insn.target),
        insn.flow.name(),
        insn.extra.repr(),
        words.join(","),
        format_insn(insn)
    )
}

fn error_line(error: &Error) -> String {
    format!("ERROR {}: {}", error.kind.name(), error.message)
}

fn code_map_runs(code_map: &[u8], out: &mut Vec<String>) {
    let mut position = 0;
    while position < code_map.len() {
        if code_map[position] == 0 {
            position += 1;
            continue;
        }
        let start = position;
        let mut run = String::new();
        while position < code_map.len() && code_map[position] != 0 {
            run.push(char::from(b'0' + code_map[position]));
            position += 1;
        }
        out.push(format!("code_map {start} {run}"));
    }
}

fn site_db_dump(db: &SiteDb, image: Option<&Image>, out: &mut Vec<String>) {
    for (site, records) in db.tables.iter() {
        for record in records {
            out.push(format!(
                "sdb table {site} {} {} {} {} {} {} {} {} {} slots={}",
                record.site,
                js(record.kind.as_str()),
                record.base,
                record.stride,
                record.count,
                js(record.bound.as_str()),
                ints(&record.cited),
                optional(record.via),
                record.line,
                ints(&record.slots())
            ));
        }
    }
    for (site, field) in db.fields.iter() {
        out.push(format!(
            "sdb field {site} {} {} {}",
            js(field.state.as_str()),
            js(&field.location),
            field.line
        ));
    }
    for (site, records) in db.consts.iter() {
        for record in records {
            let writers: Vec<String> = record
                .writers
                .iter()
                .map(|(addr, disp)| format!("{addr}+{}", optional(*disp)))
                .collect();
            out.push(format!(
                "sdb const {site} {} {} {}",
                record.target,
                writers.join(";"),
                record.line
            ));
        }
    }
    for (site, records) in db.specs.iter() {
        for record in records {
            out.push(format!(
                "sdb spec {} {} {} {} {}",
                optional(*site),
                record.target,
                js(&record.rule),
                ints(&record.origin),
                record.line
            ));
        }
    }
    for (site, record) in db.open.iter() {
        out.push(format!(
            "sdb open {site} {} {}",
            js(&record.why),
            record.line
        ));
    }
    for (site, targets) in db.noise.iter() {
        let items: Vec<String> = targets
            .iter()
            .map(|(target, line)| format!("{target}:{line}"))
            .collect();
        out.push(format!("sdb noise {site} {}", items.join(",")));
    }
    for (site, records) in db.lists.iter() {
        for record in records {
            out.push(format!(
                "sdb list {site} {} {} {} {} {} {} {}",
                record.site,
                record.base,
                record.stride,
                record.count,
                ints(&record.cited),
                optional(record.via),
                record.line
            ));
        }
    }
    for (site, records) in db.walks.iter() {
        for record in records {
            let roots: Vec<String> = record
                .roots
                .iter()
                .map(|root| format!("{}:{}:{}", root.kind, root.addr, root.count))
                .collect();
            out.push(format!(
                "sdb walk {site} {} {} {} {}",
                js(&record.role),
                record.interp,
                roots.join(";"),
                record.line
            ));
        }
    }
    for (site, records) in db.ranges.iter() {
        for record in records {
            out.push(format!(
                "sdb range {site} {} {} {} {}",
                record.start, record.end, record.irq, record.line
            ));
        }
    }
    for (site, record) in db.siblings.iter() {
        out.push(format!(
            "sdb sibling {site} {} {}",
            record.other, record.line
        ));
    }
    for (site, records) in db.beyonds.iter() {
        for record in records {
            out.push(format!(
                "sdb beyond {site} {} {} {} {} {}",
                record.value,
                optional(record.target),
                js(record.source_kind.as_str()),
                ints(&record.source),
                record.line
            ));
        }
    }
    for (var, record) in db.domains.iter() {
        out.push(format!(
            "sdb domain {var} {} {}",
            ints(&record.values),
            record.line
        ));
    }
    for (number, note) in db.notes.iter() {
        out.push(format!("sdb note {number} {}", js(note)));
    }
    if !db.specs.contains_key(&None) {
        let sites: Vec<i64> = db.all_sites().into_iter().flatten().collect();
        out.push(format!("sdb all_sites {}", ints(&sites)));
    }
    out.push(format!("sdb spec_targets {}", ints(&db.spec_targets())));
    let record_sites = db.record_sites();
    out.push(format!("sdb record_sites {}", ints(&record_sites)));
    let mut queried: BTreeSet<i64> = record_sites.iter().copied().collect();
    queried.extend(db.fields.keys().copied());
    queried.extend(db.open.keys().copied());
    queried.extend(db.consts.keys().copied());
    for &site in &queried {
        let (base, kind, stride, bound) = db.describe(site);
        out.push(format!(
            "sdb site {site} open={} describe={base},{},{stride},{}",
            python_bool(db.is_open(site)),
            js(kind.as_str()),
            js(&bound)
        ));
    }
    let Some(image) = image else {
        return;
    };
    for &site in &record_sites {
        match db.reasoned_targets(site, image) {
            Ok(targets) => out.push(format!("sdb reasoned {site} {}", ints(&targets))),
            Err(error) => out.push(format!("sdb reasoned {site} {}", error_line(&error))),
        }
    }
    for (site, records) in db.walks.iter() {
        for record in records {
            match objscript::walk(image, record.interp, &record.roots) {
                Ok(result) => {
                    let mut parts: Vec<String> = result
                        .roles
                        .iter()
                        .map(|(role, targets)| format!("{}={}", js(role), ints(targets)))
                        .collect();
                    parts.push(format!("scripts={}", result.scripts));
                    parts.push(format!("ops={}", result.ops));
                    out.push(format!("sdb walk_result {site} {}", parts.join(";")));
                }
                Err(error) => out.push(format!("sdb walk_result {site} {}", error_line(&error))),
            }
        }
    }
    for (site, records) in db.ranges.iter() {
        for record in records {
            let starts = indirect_db::instruction_starts(image, record.start, record.end);
            out.push(format!(
                "sdb range_starts {site} {}",
                starts.map_or_else(|| "None".to_string(), |starts| ints(&starts))
            ));
        }
    }
}

fn analysis_dump(analysis: &Analysis, with_image: bool, out: &mut Vec<String>) {
    out.push(format!("entries {}", ints(&analysis.entries)));
    out.push(format!("entry_set {}", ints(&analysis.entry_set)));
    for (entry, function) in analysis.functions.iter() {
        out.push(format!(
            "function {entry} {} {} tail={} calls={}",
            function.entry,
            function.name.dumps(),
            ints(&function.tail_calls),
            ints(&function.calls)
        ));
        let lengths: Vec<String> = function
            .insn_lengths
            .iter()
            .map(|(addr, length)| format!("{addr}:{length}"))
            .collect();
        out.push(format!("lengths {}", lengths.join(",")));
        for (addr, insn) in function.insns.iter() {
            out.push(format!("insn {addr} {}", insn_line(insn)));
        }
    }
    for (addr, name) in analysis.names.iter() {
        out.push(format!("name {addr} {}", name.dumps()));
    }
    for (addr, note) in analysis.db_entries.iter() {
        out.push(format!("db_entry {addr} {}", js(note)));
    }
    for (addr, edges) in analysis.indirect.iter() {
        let items: Vec<String> = edges
            .iter()
            .map(|(kind, target)| format!("{}:{target}", js(kind)))
            .collect();
        out.push(format!("indirect {addr} {}", items.join(",")));
    }
    for ((addr, target), insn) in analysis.external_targets.iter() {
        out.push(format!(
            "external {addr} {target} {}",
            optional(insn.as_ref().map(|insn| insn.addr))
        ));
    }
    for (addr, (length, conflict)) in analysis.overlaps.iter() {
        out.push(format!("overlap {addr} {length} {conflict}"));
    }
    for (addr, insn) in analysis.unresolved_indirect_sites.iter() {
        out.push(format!("unresolved {addr} {}", insn.op.name()));
    }
    out.push(format!("illegal {}", ints(&analysis.illegal_reached)));
    out.push(format!("static {}", ints(&analysis.static_targets)));
    out.push(format!(
        "speculative {}",
        ints(&analysis.speculative_entries)
    ));
    let duplicated: Vec<String> = analysis
        .duplicated
        .iter()
        .map(|(addr, count)| format!("{addr}:{count}"))
        .collect();
    out.push(format!("duplicated {}", duplicated.join(",")));
    for (site, table) in analysis.jump_tables.iter() {
        out.push(format!(
            "table {site} {} {} {} {} {} {} {}",
            table.site,
            table.base,
            js(table.kind.as_str()),
            js(table.idiom.code()),
            table.stride,
            js(&table.bound),
            ints(&table.targets)
        ));
    }
    let classes: Vec<String> = analysis
        .indirect_classes
        .iter()
        .map(|(site, idiom)| format!("{site}:{}", idiom.code()))
        .collect();
    out.push(format!("classes {}", classes.join(",")));
    let sites: BTreeSet<i64> = analysis
        .functions
        .values()
        .flat_map(|function| function.insns.iter())
        .filter(|(_, insn)| matches!(insn.flow, Flow::Jumpind | Flow::Callind))
        .map(|(&addr, _)| addr)
        .collect();
    for site in sites {
        out.push(format!(
            "indirect_targets {site} j={} c={}",
            ints(&analysis.indirect_targets(site, "j")),
            ints(&analysis.indirect_targets(site, "c"))
        ));
    }
    out.push(format!(
        "instruction_starts {}",
        ints(&analysis.instruction_starts)
    ));
    code_map_runs(&analysis.code_map, out);
    site_db_dump(
        &analysis.site_db,
        with_image.then_some(&analysis.image),
        out,
    );
    out.push(format!(
        "stats {} {} {}",
        analysis.functions.len(),
        analysis.instruction_starts.len(),
        analysis.duplicated_instruction_count()
    ));
}

fn read_optional(path: &str) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("reading {path}")),
    }
}

fn read_text(path: &str) -> Result<String> {
    fs::read_to_string(path).with_context(|| format!("reading {path}"))
}

fn read_bytes(path: &str) -> Result<Vec<u8>> {
    fs::read(path).with_context(|| format!("reading {path}"))
}

fn read_db(directory: &str) -> Result<Db> {
    let [entries, indirect, indirect_sites, names] =
        DB_FILES.map(|name| read_optional(&join_path(directory, name)));
    Ok(Db {
        dir: directory.to_string(),
        entries: entries?,
        indirect: indirect?,
        indirect_sites: indirect_sites?,
        names: names?,
    })
}

fn field<'a>(case: &'a Json, name: &str) -> Result<&'a Json> {
    case.get(name)
        .with_context(|| format!("case has no {name}"))
}

fn text_field<'a>(case: &'a Json, name: &str) -> Result<&'a str> {
    field(case, name)?
        .as_str()
        .with_context(|| format!("{name} is not a string"))
}

fn int_items(items: &Json, what: &str) -> Result<Vec<i64>> {
    items
        .as_array()
        .with_context(|| format!("{what} is not a list"))?
        .iter()
        .map(|item| {
            item.as_i64()
                .with_context(|| format!("{what} holds a non-integer"))
        })
        .collect()
}

fn sync_pairs(case: &Json) -> Result<Vec<(i64, i64)>> {
    field(case, "sync_pairs")?
        .as_array()
        .context("sync_pairs is not a list")?
        .iter()
        .map(|pair| match int_items(pair, "a sync pair")?[..] {
            [point, entry] => Ok((point, entry)),
            _ => bail!("a sync pair is not [POINT, ENTRY]"),
        })
        .collect()
}

fn build_image(case: &Json) -> Result<Option<Image>> {
    let segments = case
        .get("segments")
        .and_then(Json::as_array)
        .unwrap_or_default();
    let mut image = match case.get("rom").and_then(Json::as_str) {
        Some(rom) => {
            Image::from_rom(&read_bytes(rom)?).with_context(|| format!("loading {rom}"))?
        }
        None if segments.is_empty() => return Ok(None),
        None => Image::new(),
    };
    for segment in segments {
        let parts = segment.as_array().context("a segment is not a list")?;
        let [base, path, name] = parts else {
            bail!("a segment is not [BASE, PATH, NAME]");
        };
        let base = base.as_i64().context("segment base is not an integer")?;
        let path = path.as_str().context("segment path is not a string")?;
        let name = name.as_str().context("segment name is not a string")?;
        image
            .add_segment(base, &read_bytes(path)?, name)
            .with_context(|| format!("adding segment {path}"))?;
    }
    Ok(Some(image))
}

struct Runner {
    functions: BTreeMap<String, Result<Vec<DeferralFunction>, Error>>,
}

impl Runner {
    fn deferral_functions(&mut self, path: &str) -> Result<&Result<Vec<DeferralFunction>, Error>> {
        if !self.functions.contains_key(path) {
            let text = read_text(path)?;
            let loaded = json::loads(&text).and_then(|data| {
                let functions = data
                    .get("functions")
                    .ok_or_else(|| Error::new(m68k_analysis::ErrorKind::KeyError, "'functions'"))?;
                deferral::functions_from_json(functions)
            });
            self.functions.insert(path.to_string(), loaded);
        }
        self.functions
            .get(path)
            .context("the functions were just loaded")
    }

    fn run(&mut self, case: &Json, out: &mut Vec<String>) -> Result<()> {
        let op = text_field(case, "op")?;
        match op {
            "analyze" => {
                let image = build_image(case)?.context("analyze needs a rom or segments")?;
                let db = match case.get("db").and_then(Json::as_str) {
                    Some(directory) => Some(read_db(directory)?),
                    None => None,
                };
                match analyze(image, db.as_ref()) {
                    Ok(analysis) => {
                        out.push(analysis.save_text().trim_end_matches('\n').to_string());
                        out.push("@@DUMP".to_string());
                        analysis_dump(&analysis, true, out);
                    }
                    Err(error) => out.push(error_line(&error)),
                }
            }
            "load" => {
                let path = text_field(case, "path")?;
                let text = read_text(path)?;
                let image = build_image(case)?;
                let with_image = image.is_some();
                match Analysis::load(&text, image) {
                    Ok(analysis) => {
                        out.push(analysis.save_text().trim_end_matches('\n').to_string());
                        out.push("@@DUMP".to_string());
                        analysis_dump(&analysis, with_image, out);
                    }
                    Err(error) => out.push(error_line(&error)),
                }
            }
            "sites" => {
                let text = text_field(case, "text")?;
                let path = text_field(case, "path")?;
                match indirect_db::parse(text, path) {
                    Ok(db) => site_db_dump(&db, None, out),
                    Err(error) => out.push(error_line(&error)),
                }
            }
            "json" => match json::loads(text_field(case, "text")?) {
                Ok(value) => out.push(value.dumps()),
                Err(error) => out.push(error_line(&error)),
            },
            "deferral_parse" => {
                let text = text_field(case, "text")?;
                let origin = text_field(case, "origin")?;
                match deferral::parse_set(text, origin) {
                    Ok(addresses) => {
                        out.push(format!("set {}", ints(&addresses)));
                        out.push(js(&deferral::format_set(&addresses)));
                        out.push(js(&deferral::table_source(&addresses)));
                    }
                    Err(error) => out.push(error_line(&error)),
                }
            }
            "deferral_format" => {
                let addresses = int_items(field(case, "addresses")?, "addresses")?;
                out.push(js(&deferral::format_set(&addresses)));
                out.push(js(&deferral::table_source(&addresses)));
            }
            "sync_points" => {
                let text = case.get("text").and_then(Json::as_str);
                match deferral::read_sync_points(text) {
                    Ok(points) => {
                        let items: Vec<String> = points
                            .iter()
                            .map(|(point, entry)| format!("{point}:{entry}"))
                            .collect();
                        out.push(format!("points {}", items.join(",")));
                    }
                    Err(error) => out.push(error_line(&error)),
                }
            }
            "deferral_check" => {
                let path = text_field(case, "functions")?.to_string();
                let sync: Vec<(i64, i64)> = match case.get("sync_text").and_then(Json::as_str) {
                    Some(text) => match deferral::read_sync_points(Some(text)) {
                        Ok(points) => points
                            .iter()
                            .map(|(&point, &entry)| (point, entry))
                            .collect(),
                        Err(error) => {
                            out.push(error_line(&error));
                            return Ok(());
                        }
                    },
                    None => sync_pairs(case)?,
                };
                let checks = field(case, "checks")?
                    .as_array()
                    .context("checks is not a list")?
                    .to_vec();
                let functions = match self.deferral_functions(&path)? {
                    Ok(functions) => functions,
                    Err(error) => {
                        out.push(error_line(error));
                        return Ok(());
                    }
                };
                for addresses in checks {
                    let addresses = int_items(&addresses, "a check")?;
                    match deferral::check(functions, &addresses, &sync) {
                        Ok(()) => out.push("OK".to_string()),
                        Err(error) => out.push(error_line(&error)),
                    }
                }
            }
            _ => bail!("unknown op {op:?}"),
        }
        Ok(())
    }
}

fn run() -> Result<()> {
    let stdout = io::stdout();
    let mut writer = BufWriter::with_capacity(1 << 20, stdout.lock());
    let mut runner = Runner {
        functions: BTreeMap::new(),
    };
    for line in io::stdin().lock().lines() {
        let line = line.context("reading a case from stdin")?;
        if line.trim().is_empty() {
            continue;
        }
        let case = json::loads(&line).map_err(|error| anyhow!("bad case: {error}"))?;
        let mut out = Vec::new();
        runner.run(&case, &mut out)?;
        for item in out {
            writeln!(writer, "{item}").context("writing stdout")?;
        }
        writeln!(writer, "@@END").context("writing stdout")?;
        writer.flush().context("writing stdout")?;
    }
    Ok(())
}

fn main() -> ExitCode {
    if std::env::args().len() > 1 {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("m68k-analysis-dump: {error:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(text: &str) -> Json {
        json::loads(text).expect("a valid case")
    }

    #[test]
    fn scalars_print_as_python_does() {
        // Arrange
        let values = [1_i64, -2];

        // Act
        let printed = (
            python_bool(true),
            optional(None::<i64>),
            optional(Some(5)),
            ints(&values),
        );

        // Assert
        assert_eq!(
            printed,
            (
                "True",
                "None".to_string(),
                "5".to_string(),
                "1,-2".to_string()
            )
        );
        assert_eq!(js("a\"b"), "\"a\\\"b\"");
    }

    #[test]
    fn code_map_runs_list_marked_stretches() {
        // Arrange
        let code_map = [0, 1, 2, 0, 0, 1];
        let mut out = Vec::new();

        // Act
        code_map_runs(&code_map, &mut out);

        // Assert
        assert_eq!(out, ["code_map 1 12", "code_map 5 1"]);
    }

    #[test]
    fn error_lines_carry_kind_and_message() {
        // Arrange
        let error = Error::value("bad");

        // Act
        let line = error_line(&error);

        // Assert
        assert_eq!(line, "ERROR ValueError: bad");
    }

    #[test]
    fn instruction_lines_list_every_field() {
        // Arrange
        let insn = m68k_core::decode(&[0x4E, 0x75], 0);

        // Act
        let line = insn_line(&insn);

        // Assert
        assert!(line.starts_with("0|2|rts|"));
        assert_eq!(ea_fields(&None), "None");
    }

    #[test]
    fn case_fields_are_checked() {
        // Arrange
        let good = case(r#"{"op": "x", "addresses": [1, 2], "sync_pairs": [[3, 4]]}"#);
        let bad = case(r#"{"op": 1, "addresses": [1, "a"], "sync_pairs": [[3]]}"#);

        // Act
        let read = (
            text_field(&good, "op"),
            int_items(field(&good, "addresses").expect("present"), "a"),
            sync_pairs(&good),
        );

        // Assert
        assert_eq!(read.0.expect("a string"), "x");
        assert_eq!(read.1.expect("integers"), [1, 2]);
        assert_eq!(read.2.expect("pairs"), [(3, 4)]);
        assert!(text_field(&bad, "op").is_err());
        assert!(int_items(field(&bad, "addresses").expect("present"), "a").is_err());
        assert!(sync_pairs(&bad).is_err());
        assert!(field(&good, "missing").is_err());
    }

    #[test]
    fn build_image_without_rom_or_segments_is_none() {
        // Arrange
        let empty = case(r#"{"op": "load"}"#);
        let missing = case(r#"{"rom": "/nonexistent/rom.md"}"#);

        // Act
        let image = build_image(&empty);
        let error = build_image(&missing);

        // Assert
        assert!(image.expect("no inputs is fine").is_none());
        assert!(error.is_err());
    }

    #[test]
    fn runner_answers_library_ops() {
        // Arrange
        let mut runner = Runner {
            functions: BTreeMap::new(),
        };
        let mut out = Vec::new();

        // Act
        runner
            .run(&case(r#"{"op": "json", "text": "[1, 2]"}"#), &mut out)
            .expect("a known op");
        runner
            .run(
                &case(r#"{"op": "deferral_format", "addresses": [512]}"#),
                &mut out,
            )
            .expect("a known op");
        let unknown = runner.run(&case(r#"{"op": "nope"}"#), &mut out);

        // Assert
        assert_eq!(out[0], "[1,2]");
        assert_eq!(out[1], "\"000200\\n\"");
        assert!(unknown.is_err());
    }
}

//! Merges the translation units into one program, the way `wasm-ld -shared --gc-sections`
//! does for a side module whose objects were compiled with `-fvisibility=hidden`: one
//! definition per external name, header `static inline` functions shared, only what the
//! exported symbols reach kept, every referenced but undefined function imported from
//! `env` and every such object through `GOT.mem`, and every function whose address a data
//! object holds given a slot in the indirect function table.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::error::{Error, ErrorKind};
use crate::ir::{DataObject, Function, FunctionDecl, Signature, Symbol, Target, Unit};
use crate::types::align_up;

/// A defined function and the unit it came from.
#[derive(Debug)]
pub(crate) struct Defined {
    pub unit: usize,
    pub function: Function,
}

/// Where a data symbol lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DataPlace {
    /// Defined in the module at this offset from `__memory_base`.
    Internal(u32),
    /// Imported through the `GOT.mem` global with this index among the GOT.mem imports.
    Got(u32),
}

/// The value a pointer in the data area gets at load time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pointer {
    /// `__table_base` plus this slot.
    Slot(u32),
    /// The address of this data.
    Data(DataPlace),
}

/// The linked program: what the code generator and the module writer need.
#[derive(Debug)]
pub(crate) struct Program {
    /// Defined functions in module order.
    pub functions: Vec<Defined>,
    /// Imported functions (`env`), sorted by name.
    pub imports: Vec<FunctionDecl>,
    /// Data symbols by link name.
    pub data: HashMap<String, DataPlace>,
    /// Imported data symbols (`GOT.mem`), sorted by name.
    pub got_mem: Vec<String>,
    /// Offsets of every unit's string literals, indexed `[unit][string]`; strings that are
    /// never referenced have no offset.
    pub strings: Vec<Vec<Option<u32>>>,
    /// The initial contents of the module's data area.
    pub memory: Vec<u8>,
    /// Log2 of the strictest alignment of the data area.
    pub memory_align: u32,
    /// Exported functions by name.
    pub exported_functions: Vec<String>,
    /// Exported data objects: name and offset.
    pub exported_data: Vec<(String, u32)>,
    /// The functions of the indirect function table, by slot.
    pub table: Vec<String>,
    /// Pointers in the data area: offset and value, in offset order.
    pub pointers: Vec<(u32, Pointer)>,
    /// Whether some function needs `__stack_pointer`.
    pub uses_stack: bool,
}

fn link_error(message: String) -> Error {
    Error::general(ErrorKind::Link, message)
}

/// Links the units in order, keeping what the symbols named in `exports` reach.
///
/// Returns a link error for two definitions of one external name, for two different
/// definitions of one header `static` function, for conflicting signatures, for an export
/// that no unit defines, and for a data object that holds the address of a function the
/// module does not define.
pub(crate) fn link(units: Vec<Unit>, exports: &[String]) -> Result<Program, Error> {
    let mut signatures: HashMap<String, (Signature, String)> = HashMap::new();
    for unit in &units {
        for decl in &unit.declarations {
            check_signature(
                &mut signatures,
                &decl.name,
                &decl.signature,
                &format!("{}:{}", decl.origin.file, decl.origin.line),
            )?;
        }
        for function in &unit.functions {
            let at = format!("{}:{}", function.origin.file, function.origin.line);
            check_signature(&mut signatures, &function.name, &function.signature, &at)?;
        }
    }

    let mut defined: BTreeMap<String, usize> = BTreeMap::new();
    let mut candidates: Vec<Defined> = Vec::new();
    let mut data_defs: BTreeMap<String, (usize, DataObject)> = BTreeMap::new();
    let mut data_order: Vec<String> = Vec::new();
    let mut strings: Vec<Vec<Vec<u8>>> = Vec::with_capacity(units.len());
    for (unit_index, unit) in units.into_iter().enumerate() {
        for function in unit.functions {
            if let Some(&existing) = defined.get(&function.name) {
                let first = &candidates[existing].function;
                let shared_header_static =
                    !function.external && !first.external && first.origin == function.origin;
                if shared_header_static {
                    continue;
                }
                return Err(link_error(format!(
                    "{} is defined twice ({}:{} and {}:{})",
                    function.c_name,
                    first.origin.file,
                    first.origin.line,
                    function.origin.file,
                    function.origin.line
                )));
            }
            defined.insert(function.name.clone(), candidates.len());
            candidates.push(Defined {
                unit: unit_index,
                function,
            });
        }
        for object in unit.data {
            if let Some((_, first)) = data_defs.get(&object.name) {
                if !object.external && !first.external && first.origin == object.origin {
                    continue;
                }
                return Err(link_error(format!("{} is defined twice", object.name)));
            }
            data_order.push(object.name.clone());
            data_defs.insert(object.name.clone(), (unit_index, object));
        }
        strings.push(unit.strings);
    }

    let mut reachable = vec![false; candidates.len()];
    let mut work: Vec<usize> = Vec::new();
    let mut used_data: BTreeSet<String> = BTreeSet::new();
    let mut data_work: Vec<String> = Vec::new();
    let mut exported_functions = Vec::new();
    let mut exported_names: BTreeSet<&str> = BTreeSet::new();
    for name in exports {
        match (defined.get(name), data_defs.get(name)) {
            (Some(&index), _) if candidates[index].function.external => {
                if !reachable[index] {
                    reachable[index] = true;
                    work.push(index);
                    exported_functions.push(name.clone());
                }
            }
            (_, Some((_, object))) if object.external => {
                if used_data.insert(name.clone()) {
                    data_work.push(name.clone());
                }
                exported_names.insert(name);
            }
            _ => return Err(link_error(format!("exported symbol {name} is not defined"))),
        }
    }
    let mut used_strings: BTreeSet<(usize, u32)> = BTreeSet::new();
    let mut imported: BTreeSet<String> = BTreeSet::new();
    let mut got_mem: BTreeSet<String> = BTreeSet::new();
    let mut use_symbol =
        |unit: usize, symbol: &Symbol, used_data: &mut BTreeSet<String>| match symbol {
            Symbol::Str(id) => {
                used_strings.insert((unit, *id));
                None
            }
            Symbol::Data(name) if data_defs.contains_key(name) => {
                used_data.insert(name.clone()).then(|| name.clone())
            }
            Symbol::Data(name) => {
                got_mem.insert(name.clone());
                None
            }
        };
    loop {
        while let Some(index) = work.pop() {
            let Defined { unit, function } = &candidates[index];
            for callee in &function.callees {
                match defined.get(callee) {
                    Some(&target) if !reachable[target] => {
                        reachable[target] = true;
                        work.push(target);
                    }
                    Some(_) => {}
                    None => {
                        imported.insert(callee.clone());
                    }
                }
            }
            for symbol in &function.symbols {
                data_work.extend(use_symbol(*unit, symbol, &mut used_data));
            }
        }
        let Some(name) = data_work.pop() else {
            break;
        };
        let Some((unit, object)) = data_defs.get(&name) else {
            continue;
        };
        for relocation in &object.relocations {
            match &relocation.target {
                Target::Function(function) => match defined.get(function) {
                    Some(&target) => {
                        if !reachable[target] {
                            reachable[target] = true;
                            work.push(target);
                        }
                    }
                    None => {
                        return Err(link_error(format!(
                            "{} holds the address of {function}, which no unit defines",
                            object.name
                        )));
                    }
                },
                Target::Data(symbol) => data_work.extend(use_symbol(*unit, symbol, &mut used_data)),
            }
        }
    }

    let mut memory: Vec<u8> = Vec::new();
    let mut align = 1u32;
    let mut data = HashMap::new();
    let mut exported_data = Vec::new();
    let mut placed: Vec<(u32, usize, &Target)> = Vec::new();
    for name in &data_order {
        if !used_data.contains(name) {
            continue;
        }
        let Some((unit, object)) = data_defs.get(name) else {
            continue;
        };
        let offset = align_up(len_u32(&memory)?, object.align);
        memory.resize(offset as usize, 0);
        memory.extend_from_slice(&object.bytes);
        align = align.max(object.align);
        data.insert(name.clone(), DataPlace::Internal(offset));
        if exported_names.contains(name.as_str()) {
            exported_data.push((name.clone(), offset));
        }
        for relocation in &object.relocations {
            placed.push((offset + relocation.offset, *unit, &relocation.target));
        }
    }
    let mut string_offsets: Vec<Vec<Option<u32>>> =
        strings.iter().map(|s| vec![None; s.len()]).collect();
    let mut pooled: HashMap<&[u8], u32> = HashMap::new();
    for &(unit, id) in &used_strings {
        let bytes = strings[unit][id as usize].as_slice();
        let offset = match pooled.get(bytes) {
            Some(offset) => *offset,
            None => {
                let offset = len_u32(&memory)?;
                memory.extend_from_slice(bytes);
                memory.push(0);
                pooled.insert(bytes, offset);
                offset
            }
        };
        string_offsets[unit][id as usize] = Some(offset);
    }
    let got_mem: Vec<String> = got_mem.into_iter().collect();
    for (index, name) in got_mem.iter().enumerate() {
        data.insert(name.clone(), DataPlace::Got(index as u32));
    }

    let mut table: Vec<String> = Vec::new();
    let mut slots: HashMap<&str, u32> = HashMap::new();
    let mut pointers = Vec::with_capacity(placed.len());
    for (at, unit, target) in placed {
        let pointer = match target {
            Target::Function(name) => Pointer::Slot(match slots.get(name.as_str()) {
                Some(slot) => *slot,
                None => {
                    let slot = table.len() as u32;
                    slots.insert(name, slot);
                    table.push(name.clone());
                    slot
                }
            }),
            Target::Data(Symbol::Data(name)) => Pointer::Data(
                data.get(name)
                    .copied()
                    .ok_or_else(|| link_error(format!("{name} has no address")))?,
            ),
            Target::Data(Symbol::Str(id)) => Pointer::Data(DataPlace::Internal(
                string_offsets[unit][*id as usize]
                    .ok_or_else(|| link_error("a string literal has no address".into()))?,
            )),
        };
        pointers.push((at, pointer));
    }

    let imports = imported
        .into_iter()
        .map(|name| {
            let (signature, origin) = signatures
                .get(&name)
                .cloned()
                .ok_or_else(|| link_error(format!("{name} is called but never declared")))?;
            let (file, line) = origin
                .rsplit_once(':')
                .map_or((origin.as_str(), 0), |(f, l)| (f, l.parse().unwrap_or(0)));
            Ok(FunctionDecl {
                name,
                signature,
                origin: crate::ir::Origin {
                    file: file.to_owned(),
                    line,
                },
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let functions: Vec<Defined> = candidates
        .into_iter()
        .zip(reachable)
        .filter_map(|(d, r)| r.then_some(d))
        .collect();
    let uses_stack = functions.iter().any(|d| d.function.uses_stack);
    Ok(Program {
        functions,
        imports,
        data,
        got_mem,
        strings: string_offsets,
        memory,
        memory_align: align.trailing_zeros(),
        exported_functions,
        exported_data,
        table,
        pointers,
        uses_stack,
    })
}

fn len_u32(memory: &[u8]) -> Result<u32, Error> {
    u32::try_from(memory.len()).map_err(|_| link_error("data area larger than 4 GiB".into()))
}

fn check_signature(
    signatures: &mut HashMap<String, (Signature, String)>,
    name: &str,
    signature: &Signature,
    at: &str,
) -> Result<(), Error> {
    match signatures.get(name) {
        Some((existing, first)) if existing != signature => Err(link_error(format!(
            "{name} has conflicting signatures ({first} and {at})"
        ))),
        Some(_) => Ok(()),
        None => {
            signatures.insert(name.to_owned(), (signature.clone(), at.to_owned()));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::parse::{Bodies, parse_unit};
    use crate::preprocess::preprocess;

    fn units(sources: &[(&str, &str)], header: &str) -> Vec<Unit> {
        let headers: BTreeMap<String, String> = [("h.h".to_string(), header.to_string())].into();
        sources
            .iter()
            .enumerate()
            .map(|(index, (name, text))| {
                let pre = preprocess(&headers, name, text).unwrap();
                parse_unit(&pre, index, Bodies::Keep).unwrap()
            })
            .collect()
    }

    const HEADER: &str = "#ifndef H\n#define H\nextern unsigned char ram[16];\nvoid io(unsigned v);\n\
                          static inline unsigned rd(unsigned a) { return ram[a & 15]; }\n#endif\n";

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn shares_header_statics_and_keeps_only_what_exports_reach() {
        let sources = [
            (
                "a.c",
                "#include \"h.h\"\nvoid fa(void) { io(rd(1)); }\nvoid fx(void) { }",
            ),
            (
                "b.c",
                "#include \"h.h\"\nvoid fa(void);\nvoid fb(void) { rd(2); fa(); }\nstatic void unused(void) {}",
            ),
        ];

        let program = link(units(&sources, HEADER), &names(&["fb"])).unwrap();

        let kept: Vec<&str> = program
            .functions
            .iter()
            .map(|d| d.function.name.as_str())
            .collect();
        assert_eq!(kept, ["rd", "fa", "fb"]);
        assert_eq!(program.exported_functions, ["fb"]);
        assert_eq!(
            program
                .imports
                .iter()
                .map(|d| d.name.as_str())
                .collect::<Vec<_>>(),
            ["io"]
        );
        assert_eq!(program.got_mem, ["ram"]);
        assert_eq!(program.data.get("ram"), Some(&DataPlace::Got(0)));
        assert!(!program.uses_stack);
    }

    #[test]
    fn lays_out_data_strings_table_and_pointers() {
        let sources = [(
            "a.c",
            "typedef void fn(void); static void f(void) {}\nvoid g(void) {}\n\
             extern unsigned char ext[4];\n\
             struct e { unsigned short a; fn *p; const char *s; unsigned char *x; };\n\
             const struct e tab[] = { { 1, f, \"hi\", ext }, { 2, g, \"hi\", 0 }, { 3, f, 0, 0 } };\n\
             static const unsigned char unused[3] = { 1, 2, 3 };",
        )];

        let program = link(units(&sources, ""), &names(&["tab"])).unwrap();

        assert_eq!(program.exported_data, [("tab".to_string(), 0)]);
        assert_eq!(program.table, ["f@0", "g"]);
        assert_eq!(
            program.pointers,
            [
                (4, Pointer::Slot(0)),
                (8, Pointer::Data(DataPlace::Internal(48))),
                (12, Pointer::Data(DataPlace::Got(0))),
                (20, Pointer::Slot(1)),
                (24, Pointer::Data(DataPlace::Internal(48))),
                (36, Pointer::Slot(0)),
            ]
        );
        assert_eq!(program.got_mem, ["ext"]);
        assert_eq!(program.memory.len(), 51);
        assert_eq!(&program.memory[48..], b"hi\0");
        assert_eq!(program.memory_align, 2);
    }

    #[test]
    fn rejects_duplicates_conflicts_missing_exports_and_foreign_addresses() {
        let twice = [("a.c", "void f(void) {}"), ("b.c", "void f(void) {}")];
        let error = link(units(&twice, ""), &[]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Link);
        assert!(error.message().contains("defined twice"));

        let conflict = [
            ("a.c", "void g(int x); void f(void) { g(1); }"),
            ("b.c", "void g(long long x); void h(void) { g(1); }"),
        ];
        assert!(
            link(units(&conflict, ""), &[])
                .unwrap_err()
                .message()
                .contains("conflicting")
        );

        let one = [("a.c", "static void s(void) {}")];
        assert!(
            link(units(&one, ""), &names(&["s"]))
                .unwrap_err()
                .message()
                .contains("exported symbol s is not defined")
        );

        let foreign = [(
            "a.c",
            "void imported(void); typedef void fn(void); fn *const p[1] = { imported };",
        )];
        assert!(
            link(units(&foreign, ""), &names(&["p"]))
                .unwrap_err()
                .message()
                .contains("no unit defines")
        );
    }
}

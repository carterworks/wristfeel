use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::wasm_emit::error::{Error, ErrorKind};
use crate::wasm_emit::ir::{
    DataObject, Function, FunctionDecl, Origin, Signature, Symbol, Target, Unit,
};
use crate::wasm_emit::types::align_up;

#[derive(Debug)]
pub(crate) struct Defined {
    pub unit: usize,
    pub function: Function,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DataPlace {
    Internal(u32),
    Got(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pointer {
    Slot(u32),
    Data(DataPlace),
}

#[derive(Debug)]
pub(crate) struct Program {
    pub functions: Vec<Defined>,
    pub imports: Vec<FunctionDecl>,
    pub data: HashMap<String, DataPlace>,
    pub got_mem: Vec<String>,
    pub strings: Vec<Vec<Option<u32>>>,
    pub memory: Vec<u8>,
    pub memory_align: u32,
    pub exported_functions: Vec<String>,
    pub exported_data: Vec<(String, u32)>,
    pub table: Vec<String>,
    pub pointers: Vec<(u32, Pointer)>,
    pub uses_stack: bool,
}

fn link_error(message: String) -> Error {
    Error::general(ErrorKind::Link, message)
}

/// Every function and object the units define, one of each name.
struct Definitions {
    functions: BTreeMap<String, usize>,
    candidates: Vec<Defined>,
    data: BTreeMap<String, (usize, DataObject)>,
    data_order: Vec<String>,
    strings: Vec<Vec<Vec<u8>>>,
}

impl Definitions {
    fn collect(units: Vec<Unit>) -> Result<Self, Error> {
        let mut all = Definitions {
            functions: BTreeMap::new(),
            candidates: Vec::new(),
            data: BTreeMap::new(),
            data_order: Vec::new(),
            strings: Vec::with_capacity(units.len()),
        };
        for (index, unit) in units.into_iter().enumerate() {
            for function in unit.functions {
                all.add_function(index, function)?;
            }
            for object in unit.data {
                all.add_object(index, object)?;
            }
            all.strings.push(unit.strings);
        }
        Ok(all)
    }

    fn add_function(&mut self, unit: usize, function: Function) -> Result<(), Error> {
        if let Some(&existing) = self.functions.get(&function.name) {
            let first = &self.candidates[existing].function;
            let shared_header_static =
                !function.external && !first.external && first.origin == function.origin;
            if shared_header_static {
                return Ok(());
            }
            return Err(link_error(format!(
                "{} is defined twice ({} and {})",
                function.c_name, first.origin, function.origin
            )));
        }
        self.functions
            .insert(function.name.clone(), self.candidates.len());
        self.candidates.push(Defined { unit, function });
        Ok(())
    }

    fn add_object(&mut self, unit: usize, object: DataObject) -> Result<(), Error> {
        if let Some((_, first)) = self.data.get(&object.name) {
            if !object.external && !first.external && first.origin == object.origin {
                return Ok(());
            }
            return Err(link_error(format!("{} is defined twice", object.name)));
        }
        self.data_order.push(object.name.clone());
        self.data.insert(object.name.clone(), (unit, object));
        Ok(())
    }
}

/// What the exports need, directly or through what they need.
struct Reached<'d> {
    definitions: &'d Definitions,
    functions: Vec<bool>,
    function_work: Vec<usize>,
    data: BTreeSet<String>,
    data_work: Vec<String>,
    strings: BTreeSet<(usize, u32)>,
    imported: BTreeSet<String>,
    got_mem: BTreeSet<String>,
}

impl<'d> Reached<'d> {
    fn new(definitions: &'d Definitions) -> Self {
        Reached {
            definitions,
            functions: vec![false; definitions.candidates.len()],
            function_work: Vec::new(),
            data: BTreeSet::new(),
            data_work: Vec::new(),
            strings: BTreeSet::new(),
            imported: BTreeSet::new(),
            got_mem: BTreeSet::new(),
        }
    }

    fn reach_function(&mut self, index: usize) -> bool {
        let first_time = !std::mem::replace(&mut self.functions[index], true);
        if first_time {
            self.function_work.push(index);
        }
        first_time
    }

    fn reach_object(&mut self, name: &str) {
        if self.data.insert(name.to_owned()) {
            self.data_work.push(name.to_owned());
        }
    }

    fn reach_symbol(&mut self, unit: usize, symbol: &Symbol) {
        match symbol {
            Symbol::Str(id) => {
                self.strings.insert((unit, *id));
            }
            Symbol::Data(name) if self.definitions.data.contains_key(name) => {
                self.reach_object(name);
            }
            Symbol::Data(name) => {
                self.got_mem.insert(name.clone());
            }
        }
    }

    fn follow(&mut self) -> Result<(), Error> {
        let definitions = self.definitions;
        loop {
            if let Some(index) = self.function_work.pop() {
                let Defined { unit, function } = &definitions.candidates[index];
                for callee in &function.callees {
                    if let Some(&target) = definitions.functions.get(callee) {
                        self.reach_function(target);
                    } else {
                        self.imported.insert(callee.clone());
                    }
                }
                for symbol in &function.symbols {
                    self.reach_symbol(*unit, symbol);
                }
            } else if let Some(name) = self.data_work.pop() {
                self.follow_object(&name)?;
            } else {
                return Ok(());
            }
        }
    }

    fn follow_object(&mut self, name: &str) -> Result<(), Error> {
        let definitions = self.definitions;
        let Some((unit, object)) = definitions.data.get(name) else {
            return Ok(());
        };
        for relocation in &object.relocations {
            match &relocation.target {
                Target::Function(function) => {
                    let target = definitions.functions.get(function).ok_or_else(|| {
                        link_error(format!(
                            "{name} holds the address of {function}, which no unit defines"
                        ))
                    })?;
                    self.reach_function(*target);
                }
                Target::Data(symbol) => self.reach_symbol(*unit, symbol),
            }
        }
        Ok(())
    }
}

/// The data area, and where everything in it went.
#[derive(Default)]
struct Layout<'d> {
    memory: Vec<u8>,
    align: u32,
    data: HashMap<String, DataPlace>,
    strings: Vec<Vec<Option<u32>>>,
    relocations: Vec<(u32, usize, &'d Target)>,
}

impl<'d> Layout<'d> {
    fn new(definitions: &'d Definitions, reached: &Reached<'_>) -> Result<Self, Error> {
        let mut layout = Layout {
            align: 1,
            ..Layout::default()
        };
        for name in &definitions.data_order {
            if reached.data.contains(name)
                && let Some((unit, object)) = definitions.data.get(name)
            {
                layout.place_object(*unit, object)?;
            }
        }
        layout.place_strings(&definitions.strings, &reached.strings)?;
        for (index, name) in reached.got_mem.iter().enumerate() {
            layout
                .data
                .insert(name.clone(), DataPlace::Got(index as u32));
        }
        Ok(layout)
    }

    fn place_object(&mut self, unit: usize, object: &'d DataObject) -> Result<(), Error> {
        let offset = align_up(len_u32(&self.memory)?, object.align);
        self.memory.resize(offset as usize, 0);
        self.memory.extend_from_slice(&object.bytes);
        self.align = self.align.max(object.align);
        self.data
            .insert(object.name.clone(), DataPlace::Internal(offset));
        for relocation in &object.relocations {
            self.relocations
                .push((offset + relocation.offset, unit, &relocation.target));
        }
        Ok(())
    }

    /// Equal strings share their bytes.
    fn place_strings(
        &mut self,
        strings: &[Vec<Vec<u8>>],
        used: &BTreeSet<(usize, u32)>,
    ) -> Result<(), Error> {
        self.strings = strings.iter().map(|s| vec![None; s.len()]).collect();
        let mut pooled: HashMap<&[u8], u32> = HashMap::new();
        for &(unit, id) in used {
            let bytes = strings[unit][id as usize].as_slice();
            let offset = if let Some(offset) = pooled.get(bytes) {
                *offset
            } else {
                let offset = len_u32(&self.memory)?;
                self.memory.extend_from_slice(bytes);
                self.memory.push(0);
                pooled.insert(bytes, offset);
                offset
            };
            self.strings[unit][id as usize] = Some(offset);
        }
        Ok(())
    }

    /// The function table, and what each relocation writes.
    fn pointers(&self) -> Result<(Vec<String>, Pointers), Error> {
        let mut table: Vec<String> = Vec::new();
        let mut slots: HashMap<&str, u32> = HashMap::new();
        let mut pointers = Vec::with_capacity(self.relocations.len());
        for &(at, unit, target) in &self.relocations {
            let pointer = match target {
                Target::Function(name) => {
                    Pointer::Slot(*slots.entry(name.as_str()).or_insert_with(|| {
                        table.push(name.clone());
                        table.len() as u32 - 1
                    }))
                }
                Target::Data(Symbol::Data(name)) => Pointer::Data(
                    *self
                        .data
                        .get(name)
                        .ok_or_else(|| link_error(format!("{name} has no address")))?,
                ),
                Target::Data(Symbol::Str(id)) => Pointer::Data(DataPlace::Internal(
                    self.strings[unit][*id as usize]
                        .ok_or_else(|| link_error("a string literal has no address".into()))?,
                )),
            };
            pointers.push((at, pointer));
        }
        Ok((table, pointers))
    }
}

/// Where each relocation is, and what it writes there.
type Pointers = Vec<(u32, Pointer)>;

type Signatures = HashMap<String, (Signature, Origin)>;

pub(crate) fn link(units: Vec<Unit>, exports: &[String]) -> Result<Program, Error> {
    let mut signatures = Signatures::new();
    for unit in &units {
        for decl in &unit.declarations {
            check_signature(&mut signatures, &decl.name, &decl.signature, &decl.origin)?;
        }
        for function in &unit.functions {
            check_signature(
                &mut signatures,
                &function.name,
                &function.signature,
                &function.origin,
            )?;
        }
    }

    let definitions = Definitions::collect(units)?;
    let mut reached = Reached::new(&definitions);
    let mut exported_functions = Vec::new();
    let mut exported_names: BTreeSet<&str> = BTreeSet::new();
    for name in exports {
        match (definitions.functions.get(name), definitions.data.get(name)) {
            (Some(&index), _) if definitions.candidates[index].function.external => {
                if reached.reach_function(index) {
                    exported_functions.push(name.clone());
                }
            }
            (_, Some((_, object))) if object.external => {
                reached.reach_object(name);
                exported_names.insert(name);
            }
            _ => return Err(link_error(format!("exported symbol {name} is not defined"))),
        }
    }
    reached.follow()?;

    let layout = Layout::new(&definitions, &reached)?;
    let (table, pointers) = layout.pointers()?;
    let exported_data = definitions
        .data_order
        .iter()
        .filter(|name| exported_names.contains(name.as_str()))
        .filter_map(|name| match layout.data.get(name) {
            Some(DataPlace::Internal(offset)) => Some((name.clone(), *offset)),
            Some(DataPlace::Got(_)) | None => None,
        })
        .collect();
    let imports = reached
        .imported
        .into_iter()
        .map(|name| {
            let (signature, origin) = signatures
                .remove(&name)
                .ok_or_else(|| link_error(format!("{name} is called but never declared")))?;
            Ok(FunctionDecl {
                name,
                signature,
                origin,
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let got_mem = reached.got_mem.into_iter().collect();
    let used = reached.functions;
    let Layout {
        memory,
        align,
        data,
        strings,
        relocations: _,
    } = layout;
    let functions: Vec<Defined> = definitions
        .candidates
        .into_iter()
        .zip(used)
        .filter_map(|(defined, used)| used.then_some(defined))
        .collect();
    let uses_stack = functions.iter().any(|d| d.function.uses_stack);
    Ok(Program {
        functions,
        imports,
        data,
        got_mem,
        strings,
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
    signatures: &mut Signatures,
    name: &str,
    signature: &Signature,
    at: &Origin,
) -> Result<(), Error> {
    let Some((existing, first)) = signatures.get(name) else {
        signatures.insert(name.to_owned(), (signature.clone(), at.clone()));
        return Ok(());
    };
    if existing == signature {
        Ok(())
    } else {
        Err(link_error(format!(
            "{name} has conflicting signatures ({first} and {at})"
        )))
    }
}

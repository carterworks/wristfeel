//! Writes the linked program as an Emscripten side module.
//!
//! The layout follows what `emcc -sSIDE_MODULE=2` produces for the same C compiled with
//! `-fPIC -fvisibility=hidden`: a `dylink.0` section first; imports `env.memory`,
//! `env.__indirect_function_table` when some function has a table slot,
//! `env.__stack_pointer` when some function calls a variadic one, `env.__memory_base`,
//! `env.__table_base` with the table, one mutable `GOT.mem` global per undefined data
//! symbol, and the undefined functions from `env`; exports `__wasm_call_ctors`, the
//! requested functions, the requested data objects as `i32` globals holding their offset
//! from `__memory_base`, and `__wasm_apply_data_relocs` when the data area holds pointers;
//! one active element segment at `__table_base` and one active data segment at
//! `__memory_base`.

use std::borrow::Cow;
use std::collections::HashMap;

use wasm_encoder::{
    CodeSection, ConstExpr, CustomSection, DataCountSection, DataSection, ElementSection, Elements,
    EntityType, ExportKind, ExportSection, Function, FunctionSection, GlobalSection, GlobalType,
    ImportSection, MemArg, MemArgTarget, MemoryType, Module, RefType, TableType, TypeSection,
    ValType,
};

use crate::codegen::{Callee, Resolver};
use crate::error::{Error, ErrorKind};
use crate::ir::Signature;
use crate::link::{DataPlace, Pointer, Program};
use crate::types::VType;

const WASM_PAGE: usize = 65536;
const DYLINK_MEM_INFO: u8 = 1;

fn val_types(types: &[VType]) -> Vec<ValType> {
    types
        .iter()
        .filter_map(|ty| match ty {
            VType::Void => None,
            VType::Int(kind) if kind.is_wide() => Some(ValType::I64),
            VType::Int(_) | VType::Ptr => Some(ValType::I32),
        })
        .collect()
}

struct Types {
    section: TypeSection,
    index: HashMap<(Vec<ValType>, Vec<ValType>), u32>,
}

impl Types {
    fn of(&mut self, signature: &Signature) -> u32 {
        self.of_types(val_types(&signature.params), val_types(&[signature.ret]))
    }

    fn of_types(&mut self, params: Vec<ValType>, results: Vec<ValType>) -> u32 {
        let key = (params, results);
        if let Some(index) = self.index.get(&key) {
            return *index;
        }
        let index = self.index.len() as u32;
        self.section
            .ty()
            .function(key.0.iter().copied(), key.1.iter().copied());
        self.index.insert(key, index);
        index
    }
}

fn leb128(out: &mut Vec<u8>, mut value: u32) {
    loop {
        let byte = (value & 0x7F) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn dylink_section(memory_size: u32, memory_align: u32, table_size: u32) -> Vec<u8> {
    let mut payload = Vec::new();
    leb128(&mut payload, memory_size);
    leb128(&mut payload, memory_align);
    leb128(&mut payload, table_size);
    leb128(&mut payload, 0);
    let mut section = vec![DYLINK_MEM_INFO];
    leb128(&mut section, payload.len() as u32);
    section.extend(payload);
    section
}

fn global_type(mutable: bool) -> GlobalType {
    GlobalType {
        val_type: ValType::I32,
        mutable,
        shared: false,
    }
}

/// Encodes `program` as a side module; `generate` returns the bodies of
/// `program.functions`, in order, given the resolver of module indices.
pub(crate) fn assemble(
    program: &Program,
    generate: impl FnOnce(&Resolver<'_>) -> Result<Vec<Function>, Error>,
) -> Result<Vec<u8>, Error> {
    let too_large = |what: &str| Error::general(ErrorKind::Link, format!("{what} too large"));
    let mut types = Types {
        section: TypeSection::new(),
        index: HashMap::new(),
    };
    let mut imports = ImportSection::new();
    let memory_size = u32::try_from(program.memory.len()).map_err(|_| too_large("data area"))?;
    let table_size = u32::try_from(program.table.len()).map_err(|_| too_large("table"))?;
    let has_table = table_size > 0;
    imports.import(
        "env",
        "memory",
        MemoryType {
            minimum: program.memory.len().div_ceil(WASM_PAGE) as u64,
            maximum: None,
            memory64: false,
            shared: false,
            page_size_log2: None,
        },
    );
    if has_table {
        imports.import(
            "env",
            "__indirect_function_table",
            TableType {
                element_type: RefType::FUNCREF,
                minimum: u64::from(table_size),
                maximum: None,
                table64: false,
                shared: false,
            },
        );
    }
    let mut globals_imported = 0;
    let mut import_global = |module: &str, name: &str, mutable| {
        imports.import(module, name, EntityType::Global(global_type(mutable)));
        globals_imported += 1;
        globals_imported - 1
    };
    let stack_pointer = program
        .uses_stack
        .then(|| import_global("env", "__stack_pointer", true));
    let memory_base = import_global("env", "__memory_base", false);
    let table_base = has_table.then(|| import_global("env", "__table_base", false));
    let got_mem_base = memory_base + 1 + u32::from(has_table);
    for name in &program.got_mem {
        import_global("GOT.mem", name, true);
    }
    let defined_global_base = got_mem_base + program.got_mem.len() as u32;

    let mut functions: HashMap<&str, Callee> = HashMap::new();
    for (index, import) in program.imports.iter().enumerate() {
        let ty = types.of(&import.signature);
        imports.import("env", &import.name, EntityType::Function(ty));
        functions.insert(
            &import.name,
            Callee {
                index: index as u32,
                ret: import.signature.ret,
                imported: true,
            },
        );
    }
    let first_defined = program.imports.len() as u32;
    let mut function_section = FunctionSection::new();
    for (index, defined) in program.functions.iter().enumerate() {
        let function = &defined.function;
        function_section.function(types.of(&function.signature));
        functions.insert(
            &function.name,
            Callee {
                index: first_defined + index as u32,
                ret: function.signature.ret,
                imported: false,
            },
        );
    }
    let nothing = types.of_types(Vec::new(), Vec::new());
    let ctors_index = first_defined + program.functions.len() as u32;
    function_section.function(nothing);
    let has_relocs = !program.pointers.is_empty();
    if has_relocs {
        function_section.function(nothing);
    }

    let mut elements = Vec::with_capacity(program.table.len());
    for name in &program.table {
        let callee = functions
            .get(name.as_str())
            .ok_or_else(|| Error::general(ErrorKind::Link, format!("{name} has no index")))?;
        elements.push(callee.index);
    }
    let mut exported_functions = Vec::with_capacity(program.exported_functions.len());
    for name in &program.exported_functions {
        let callee = functions
            .get(name.as_str())
            .ok_or_else(|| Error::general(ErrorKind::Link, format!("{name} has no index")))?;
        exported_functions.push((name, callee.index));
    }

    let resolver = Resolver {
        functions,
        data: &program.data,
        memory_base,
        stack_pointer,
        got_mem_base,
        strings: &program.strings,
    };
    let bodies = generate(&resolver)?;
    if bodies.len() != program.functions.len() {
        return Err(Error::general(
            ErrorKind::Link,
            format!(
                "{} function bodies for {} functions",
                bodies.len(),
                program.functions.len()
            ),
        ));
    }
    let mut code = CodeSection::new();
    for body in &bodies {
        code.function(body);
    }
    let mut ctors = Function::new([]);
    ctors.instructions().end();
    code.function(&ctors);
    if has_relocs {
        code.function(&relocations(program, memory_base, table_base, got_mem_base));
    }

    let mut globals = GlobalSection::new();
    let mut exports = ExportSection::new();
    exports.export("__wasm_call_ctors", ExportKind::Func, ctors_index);
    for (name, index) in exported_functions {
        exports.export(name, ExportKind::Func, index);
    }
    for (index, (name, offset)) in program.exported_data.iter().enumerate() {
        globals.global(global_type(false), &ConstExpr::i32_const(*offset as i32));
        exports.export(name, ExportKind::Global, defined_global_base + index as u32);
    }
    if has_relocs {
        exports.export(
            "__wasm_apply_data_relocs",
            ExportKind::Func,
            ctors_index + 1,
        );
    }

    let mut module = Module::new();
    let dylink = dylink_section(memory_size, program.memory_align, table_size);
    module.section(&CustomSection {
        name: Cow::Borrowed("dylink.0"),
        data: Cow::Borrowed(&dylink),
    });
    module.section(&types.section);
    module.section(&imports);
    module.section(&function_section);
    if !program.exported_data.is_empty() {
        module.section(&globals);
    }
    module.section(&exports);
    if let Some(table_base) = table_base {
        let mut element_section = ElementSection::new();
        element_section.active(
            None,
            &ConstExpr::global_get(table_base),
            Elements::Functions(Cow::Borrowed(&elements)),
        );
        module.section(&element_section);
    }
    if !program.memory.is_empty() {
        module.section(&DataCountSection { count: 1 });
    }
    module.section(&code);
    if !program.memory.is_empty() {
        let mut data = DataSection::new();
        data.active(
            0,
            &ConstExpr::global_get(memory_base),
            program.memory.iter().copied(),
        );
        module.section(&data);
    }
    Ok(module.finish())
}

/// `__wasm_apply_data_relocs`: stores each pointer's load-time value into the data area.
fn relocations(
    program: &Program,
    memory_base: u32,
    table_base: Option<u32>,
    got_mem_base: u32,
) -> Function {
    let mut relocs = Function::new([]);
    let mut sink = relocs.instructions();
    for (offset, pointer) in &program.pointers {
        sink.global_get(memory_base);
        match (pointer, table_base) {
            (Pointer::Slot(slot), Some(table_base)) => {
                sink.global_get(table_base);
                if *slot != 0 {
                    sink.i32_const(*slot as i32).i32_add();
                }
            }
            (Pointer::Slot(_), None) => {
                sink.unreachable();
            }
            (Pointer::Data(DataPlace::Internal(target)), _) => {
                sink.global_get(memory_base);
                if *target != 0 {
                    sink.i32_const(*target as i32).i32_add();
                }
            }
            (Pointer::Data(DataPlace::Got(index)), _) => {
                sink.global_get(got_mem_base + index);
            }
        }
        sink.i32_store(MemArg {
            offset: u64::from(*offset),
            align: 2,
            target: MemArgTarget::Memory(0),
            ordering: None,
        });
    }
    sink.end();
    relocs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dylink_mem_info_matches_the_tool_conventions() {
        assert_eq!(
            dylink_section(114_712, 4, 0),
            [1, 6, 0x98, 0x80, 0x07, 4, 0, 0]
        );
    }

    #[test]
    fn types_are_shared() {
        let mut types = Types {
            section: TypeSection::new(),
            index: HashMap::new(),
        };
        let a = Signature {
            params: vec![VType::Ptr],
            ret: VType::Void,
        };
        let b = Signature {
            params: vec![VType::Int(crate::types::IntKind::U8)],
            ret: VType::Void,
        };

        assert_eq!(types.of(&a), 0);
        assert_eq!(types.of(&b), 0);
        assert_eq!(types.of_types(vec![], vec![]), 1);
    }
}

use std::borrow::Cow;
use std::collections::HashMap;

use wasm_encoder::{
    CodeSection, ConstExpr, CustomSection, DataCountSection, DataSection, ElementSection, Elements,
    EntityType, ExportKind, ExportSection, Function, FunctionSection, GlobalSection, GlobalType,
    ImportSection, MemArg, MemArgTarget, MemoryType, Module, RefType, TableType, TypeSection,
    ValType,
};

use crate::wasm_emit::codegen::{Callee, Resolver};
use crate::wasm_emit::error::{Error, ErrorKind};
use crate::wasm_emit::ir::Signature;
use crate::wasm_emit::link::{DataPlace, Pointer, Program};
use crate::wasm_emit::types::VType;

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

/// The indices of the imported globals, in the order they are imported.
struct Globals {
    stack_pointer: Option<u32>,
    memory_base: u32,
    table_base: Option<u32>,
    got_mem_base: u32,
    first_defined: u32,
}

fn import_globals(program: &Program, imports: &mut ImportSection) -> Globals {
    let mut count = 0;
    let mut import = |module: &str, name: &str, mutable| {
        imports.import(module, name, EntityType::Global(global_type(mutable)));
        count += 1;
        count - 1
    };
    let stack_pointer = program
        .uses_stack
        .then(|| import("env", "__stack_pointer", true));
    let memory_base = import("env", "__memory_base", false);
    let table_base = (!program.table.is_empty()).then(|| import("env", "__table_base", false));
    for name in &program.got_mem {
        import("GOT.mem", name, true);
    }
    Globals {
        stack_pointer,
        memory_base,
        table_base,
        got_mem_base: count - program.got_mem.len() as u32,
        first_defined: count,
    }
}

fn import_memory_and_table(program: &Program, imports: &mut ImportSection) {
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
    if !program.table.is_empty() {
        imports.import(
            "env",
            "__indirect_function_table",
            TableType {
                element_type: RefType::FUNCREF,
                minimum: program.table.len() as u64,
                maximum: None,
                table64: false,
                shared: false,
            },
        );
    }
}

/// Numbers the functions: the imported ones first, then the defined ones.
fn index_functions<'p>(
    program: &'p Program,
    types: &mut Types,
    imports: &mut ImportSection,
    section: &mut FunctionSection,
) -> HashMap<&'p str, Callee> {
    let mut functions = HashMap::new();
    let mut add = |name: &'p str, ret, imported| {
        let index = functions.len() as u32;
        functions.insert(
            name,
            Callee {
                index,
                ret,
                imported,
            },
        );
    };
    for import in &program.imports {
        let ty = types.of(&import.signature);
        imports.import("env", &import.name, EntityType::Function(ty));
        add(&import.name, import.signature.ret, true);
    }
    for defined in &program.functions {
        let function = &defined.function;
        section.function(types.of(&function.signature));
        add(&function.name, function.signature.ret, false);
    }
    functions
}

fn function_indices(
    functions: &HashMap<&str, Callee>,
    names: &[String],
) -> Result<Vec<u32>, Error> {
    names
        .iter()
        .map(|name| {
            functions
                .get(name.as_str())
                .map(|callee| callee.index)
                .ok_or_else(|| Error::general(ErrorKind::Link, format!("{name} has no index")))
        })
        .collect()
}

fn code_section(
    program: &Program,
    globals: &Globals,
    bodies: &[Function],
) -> Result<CodeSection, Error> {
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
    for body in bodies {
        code.function(body);
    }
    let mut ctors = Function::new([]);
    ctors.instructions().end();
    code.function(&ctors);
    if !program.pointers.is_empty() {
        code.function(&relocations(program, globals));
    }
    Ok(code)
}

fn export_section(
    program: &Program,
    globals: &Globals,
    function_indices: &[u32],
    ctors_index: u32,
) -> ExportSection {
    let mut exports = ExportSection::new();
    exports.export("__wasm_call_ctors", ExportKind::Func, ctors_index);
    for (name, index) in program.exported_functions.iter().zip(function_indices) {
        exports.export(name, ExportKind::Func, *index);
    }
    for (index, (name, _)) in program.exported_data.iter().enumerate() {
        let index = globals.first_defined + index as u32;
        exports.export(name, ExportKind::Global, index);
    }
    if !program.pointers.is_empty() {
        exports.export(
            "__wasm_apply_data_relocs",
            ExportKind::Func,
            ctors_index + 1,
        );
    }
    exports
}

pub(crate) fn assemble(
    program: &Program,
    generate: impl FnOnce(&Resolver<'_>) -> Result<Vec<Function>, Error>,
) -> Result<Vec<u8>, Error> {
    let too_large = |what: &str| Error::general(ErrorKind::Link, format!("{what} too large"));
    let memory_size = u32::try_from(program.memory.len()).map_err(|_| too_large("data area"))?;
    let table_size = u32::try_from(program.table.len()).map_err(|_| too_large("table"))?;
    let mut types = Types {
        section: TypeSection::new(),
        index: HashMap::new(),
    };
    let mut imports = ImportSection::new();
    import_memory_and_table(program, &mut imports);
    let globals = import_globals(program, &mut imports);
    let mut function_section = FunctionSection::new();
    let functions = index_functions(program, &mut types, &mut imports, &mut function_section);
    let ctors_index = functions.len() as u32;
    let nothing = types.of_types(Vec::new(), Vec::new());
    function_section.function(nothing);
    if !program.pointers.is_empty() {
        function_section.function(nothing);
    }
    let elements = function_indices(&functions, &program.table)?;
    let exported = function_indices(&functions, &program.exported_functions)?;
    let bodies = generate(&Resolver {
        functions,
        data: &program.data,
        memory_base: globals.memory_base,
        stack_pointer: globals.stack_pointer,
        got_mem_base: globals.got_mem_base,
        strings: &program.strings,
    })?;
    let code = code_section(program, &globals, &bodies)?;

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
        let mut section = GlobalSection::new();
        for (_, offset) in &program.exported_data {
            section.global(global_type(false), &ConstExpr::i32_const(*offset as i32));
        }
        module.section(&section);
    }
    module.section(&export_section(program, &globals, &exported, ctors_index));
    if let Some(table_base) = globals.table_base {
        let mut section = ElementSection::new();
        section.active(
            None,
            &ConstExpr::global_get(table_base),
            Elements::Functions(Cow::Borrowed(&elements)),
        );
        module.section(&section);
    }
    if !program.memory.is_empty() {
        module.section(&DataCountSection { count: 1 });
    }
    module.section(&code);
    if !program.memory.is_empty() {
        let mut data = DataSection::new();
        data.active(
            0,
            &ConstExpr::global_get(globals.memory_base),
            program.memory.iter().copied(),
        );
        module.section(&data);
    }
    Ok(module.finish())
}

fn relocations(program: &Program, globals: &Globals) -> Function {
    let Globals {
        memory_base,
        table_base,
        got_mem_base,
        ..
    } = *globals;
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

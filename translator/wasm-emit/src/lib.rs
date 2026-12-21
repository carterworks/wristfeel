//! Lowers the translator's generated C to an Emscripten side module.
//!
//! The input is the C generated from the ROM: what `ristar-translate` writes for the 68000
//! (`gen.h`, the `gen_*.c` files and `gen_functab.c`; `gen_cycles.c` belongs to the main
//! module) and what `ristar-z80-translate` writes for the Z80 (`z80/z80_driver.c`), with
//! the platform headers they include (`m68k.h`, `bus.h`, `z80.h`). The output is the
//! WebAssembly module `emcc -O2 -mtail-call -fPIC -fvisibility=hidden` and
//! `emcc -sSIDE_MODULE=2 -sEXPORTED_FUNCTIONS=...` would build from the same C: the same
//! imports and exports, in Emscripten's dynamic linking ABI, so the platform's main module
//! loads either one.
//!
//! The crate compiles exactly the C subset the translators emit and the headers use, and
//! refuses anything else with an [`Error`] naming the file, line and function. The header
//! functions (`rd16`, `m68k_divu_cycles`, `z80_add8`, ...) are compiled from the headers'
//! own text, so their semantics follow the headers.
//!
//! ```
//! use wasm_emit::{GeneratedC, emit_side_module, validate_side_module};
//!
//! let mut sources = GeneratedC::new();
//! sources.add_header("m.h", "struct cpu { unsigned d[8]; };\n");
//! sources.add_unit(
//!     "gen_000.c",
//!     "#include \"m.h\"\nvoid fn_000200(struct cpu *c) { c->d[0] += 1; }\n",
//! );
//! sources.add_export("fn_000200");
//! let module = emit_side_module(&sources)?;
//! validate_side_module(&module)?;
//! # Ok::<(), wasm_emit::Error>(())
//! ```

mod codegen;
mod error;
mod ir;
mod lex;
mod link;
mod module;
mod parse;
mod preprocess;
mod types;

use std::collections::{BTreeMap, HashMap};

use rayon::prelude::*;
use wasmparser::{Validator, WasmFeatures};

pub use crate::error::{Error, ErrorKind};

/// The symbols the platform's main module takes from the game's side module (the
/// `-sEXPORTED_FUNCTIONS` of its emcc link, docs/notes/wasm_output.md).
pub const PLATFORM_EXPORTS: [&str; 3] = ["m68k_functab", "m68k_functab_len", "z80_driver_image"];

/// The C sources of one translation: headers by include name, translation units in link
/// order, and the symbols the module exports.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeneratedC {
    headers: BTreeMap<String, String>,
    units: Vec<(String, String)>,
    exports: Vec<String>,
}

impl GeneratedC {
    /// Creates an empty source set that exports nothing.
    pub fn new() -> Self {
        GeneratedC::default()
    }

    /// Exports the function or data object with external linkage named `name` (a C name,
    /// without emcc's leading underscore). Everything the exports do not reach is left
    /// out of the module, and nothing else is exported: the units are treated as compiled
    /// with `-fvisibility=hidden`. Returns `self` for chaining.
    pub fn add_export(&mut self, name: impl Into<String>) -> &mut Self {
        self.exports.push(name.into());
        self
    }

    /// The exported names, in the order they were added.
    pub fn exports(&self) -> &[String] {
        &self.exports
    }

    /// Adds a header that units can include as `#include "name"`.
    ///
    /// `name` is the include name (`"m68k.h"`), `text` its contents. A header added twice
    /// keeps the last text. Returns `self` for chaining.
    pub fn add_header(&mut self, name: impl Into<String>, text: impl Into<String>) -> &mut Self {
        self.headers.insert(name.into(), text.into());
        self
    }

    /// Adds a translation unit; units are linked in the order they are added.
    ///
    /// `name` is used in error messages, `text` is the unit's C source. Returns `self` for
    /// chaining.
    pub fn add_unit(&mut self, name: impl Into<String>, text: impl Into<String>) -> &mut Self {
        self.units.push((name.into(), text.into()));
        self
    }

    /// The headers, by include name.
    pub fn headers(&self) -> &BTreeMap<String, String> {
        &self.headers
    }

    /// The translation units as `(name, text)`, in link order.
    pub fn units(&self) -> &[(String, String)] {
        &self.units
    }
}

/// Compiles `sources` into an Emscripten side module and returns its bytes.
///
/// The module exports [`GeneratedC::exports`]; every function whose address a kept data
/// object holds gets a slot in the indirect function table.
///
/// Two passes over the units, each in parallel on the current rayon pool: the first parses
/// for what linking needs and drops each function body once parsed; the second parses each
/// unit again and generates its functions' code right away, so only the units in flight
/// hold their statements. The bytes are the same for any number of threads.
///
/// # Errors
///
/// Returns the first error in unit order: a construct outside the supported C subset
/// ([`ErrorKind::Unsupported`]), invalid C ([`ErrorKind::Invalid`]), a preprocessor or
/// lexical problem, or units that do not link or an export that no unit defines
/// ([`ErrorKind::Link`]).
pub fn emit_side_module(sources: &GeneratedC) -> Result<Vec<u8>, Error> {
    let summaries = parse_units(sources, parse::Bodies::Drop)?;
    let program = link::link(summaries, &sources.exports)?;
    let position: HashMap<(usize, &str), usize> = program
        .functions
        .iter()
        .enumerate()
        .map(|(index, defined)| ((defined.unit, defined.function.name.as_str()), index))
        .collect();
    module::assemble(&program, |resolver| {
        let per_unit: Vec<Result<Vec<(usize, wasm_encoder::Function)>, Error>> = sources
            .units
            .par_iter()
            .enumerate()
            .map(|(index, (name, text))| {
                let pre = preprocess::preprocess(&sources.headers, name, text)?;
                let unit = parse::parse_unit(&pre, index, parse::Bodies::Keep)?;
                drop(pre);
                unit.functions
                    .iter()
                    .filter_map(|f| position.get(&(index, f.name.as_str())).map(|&at| (at, f)))
                    .map(|(at, f)| Ok((at, codegen::function_body(resolver, index, f)?)))
                    .collect()
            })
            .collect();
        let mut bodies: Vec<Option<wasm_encoder::Function>> = vec![None; program.functions.len()];
        for unit in per_unit {
            for (at, body) in unit? {
                bodies[at] = Some(body);
            }
        }
        bodies
            .into_iter()
            .map(|body| {
                body.ok_or_else(|| Error::general(ErrorKind::Link, "a function has no body"))
            })
            .collect()
    })
}

/// Preprocesses and parses every unit; returns the first error in unit order.
fn parse_units(sources: &GeneratedC, bodies: parse::Bodies) -> Result<Vec<ir::Unit>, Error> {
    let parsed: Vec<Result<ir::Unit, Error>> = sources
        .units
        .par_iter()
        .enumerate()
        .map(|(index, (name, text))| {
            let pre = preprocess::preprocess(&sources.headers, name, text)?;
            parse::parse_unit(&pre, index, bodies)
        })
        .collect();
    parsed.into_iter().collect()
}

/// The WebAssembly features a side module may use: WebAssembly 2.0 plus tail calls, what
/// `emcc -mtail-call` targets.
pub fn side_module_features() -> WasmFeatures {
    WasmFeatures::WASM2 | WasmFeatures::TAIL_CALL
}

/// Validates `module` as WebAssembly with [`side_module_features`] and checks that its
/// first section is `dylink.0`.
///
/// # Errors
///
/// Returns an [`ErrorKind::Validation`] error with the validator's message and offset.
pub fn validate_side_module(module: &[u8]) -> Result<(), Error> {
    let invalid = |message: String| Error::general(ErrorKind::Validation, message);
    Validator::new_with_features(side_module_features())
        .validate_all(module)
        .map_err(|e| invalid(format!("{} (at byte {})", e.message(), e.offset())))?;
    let first = wasmparser::Parser::new(0)
        .parse_all(module)
        .find_map(|payload| match payload {
            Ok(wasmparser::Payload::Version { .. }) => None,
            other => Some(other),
        });
    match first {
        Some(Ok(wasmparser::Payload::CustomSection(section))) if section.name() == "dylink.0" => {
            Ok(())
        }
        _ => Err(invalid("the first section is not dylink.0".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "#ifndef H\n#define H\n#include <stdint.h>\n\
        struct cpu { uint32_t d[8]; uint8_t z; int64_t cycles; };\n\
        extern uint8_t ram[0x10000];\nint sync(struct cpu *c, uint32_t pc);\n\
        void jump(struct cpu *c);\n\
        static inline uint16_t rd16(uint32_t a) { return (uint16_t)((ram[a & 0xFFFF] << 8) | ram[(a + 1) & 0xFFFF]); }\n\
        #define STEP(pc_) do { if (c->cycles >= 0 && sync(c, (pc_))) return; } while (0);\n#endif\n";

    fn sources(units: &[&str], exports: &[&str]) -> GeneratedC {
        let mut sources = GeneratedC::new();
        sources.add_header("h.h", HEADER);
        for (index, text) in units.iter().enumerate() {
            sources.add_unit(
                format!("gen_{index:03}.c"),
                format!("#include \"h.h\"\n{text}"),
            );
        }
        for name in exports {
            sources.add_export(*name);
        }
        sources
    }

    fn section_names(module: &[u8]) -> Vec<String> {
        wasmparser::Parser::new(0)
            .parse_all(module)
            .filter_map(|p| match p.unwrap() {
                wasmparser::Payload::CustomSection(s) => Some(s.name().to_owned()),
                wasmparser::Payload::ImportSection(s) => Some(format!(
                    "imports:{}",
                    s.into_imports()
                        .map(|i| {
                            let i = i.unwrap();
                            format!("{}.{}", i.module, i.name)
                        })
                        .collect::<Vec<_>>()
                        .join(",")
                )),
                wasmparser::Payload::ExportSection(s) => Some(format!(
                    "exports:{}",
                    s.into_iter()
                        .map(|e| e.unwrap().name.to_owned())
                        .collect::<Vec<_>>()
                        .join(",")
                )),
                wasmparser::Payload::ElementSection(s) => Some(format!(
                    "elements:{}",
                    s.into_iter()
                        .map(|e| match e.unwrap().items {
                            wasmparser::ElementItems::Functions(f) => f.count(),
                            wasmparser::ElementItems::Expressions(_, e) => e.count(),
                        })
                        .sum::<u32>()
                )),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn emits_a_valid_side_module_with_the_emscripten_abi() {
        let unit = "void fn_000300(struct cpu *c);\n\
            void fn_000200(struct cpu *c) {\n  uint32_t slot;\n\
            L_000200: STEP(0x200) { c->d[0] = rd16(c->d[1]); if (c->z) goto L_000204; }\n\
            L_000202: STEP(0x202) { slot = c->d[2]; if (slot != 0) goto L_000200; }\n\
            L_000204: STEP(0x204) { __attribute__((musttail)) return fn_000300(c); }\n}\n\
            void fn_000300(struct cpu *c) { __attribute__((musttail)) return jump(c); }\n\
            void fn_000400(struct cpu *c) { c->z = 1; }\n";

        let module = emit_side_module(&sources(&[unit], &["fn_000200"])).unwrap();

        validate_side_module(&module).unwrap();
        assert_eq!(
            section_names(&module),
            [
                "dylink.0",
                "imports:env.memory,env.__memory_base,GOT.mem.ram,env.jump,env.sync",
                "exports:__wasm_call_ctors,fn_000200",
            ]
        );
    }

    #[test]
    fn exports_data_and_puts_function_pointers_in_the_table() {
        let table = "void fn_000200(struct cpu *c) { }\ntypedef void m68k_fn(struct cpu *c);\n\
            static void fn_000300(struct cpu *c) { }\n\
            struct m68k_func { uint32_t addr; m68k_fn *fn; };\n\
            const struct m68k_func m68k_functab[] = { { 0x000200u, fn_000200 }, { 0x300u, fn_000300 }, };\n\
            const unsigned m68k_functab_len = sizeof m68k_functab / sizeof m68k_functab[0];\n";

        let module =
            emit_side_module(&sources(&[table], &["m68k_functab", "m68k_functab_len"])).unwrap();

        validate_side_module(&module).unwrap();
        assert_eq!(
            section_names(&module)[1..],
            [
                "imports:env.memory,env.__indirect_function_table,env.__memory_base,env.__table_base",
                "exports:__wasm_call_ctors,m68k_functab,m68k_functab_len,__wasm_apply_data_relocs",
                "elements:2",
            ]
        );
    }

    #[test]
    fn variadic_calls_import_the_stack_pointer_and_switches_validate() {
        let unit = "_Noreturn void trap(struct cpu *c, const char *fmt, ...);\n\
            void fn_000200(struct cpu *c) {\n\
            switch (c->d[0]) { case 7: goto L_000204; case 9: c->z = 2; break; default: trap(c, \"%u %llu\", c->d[0], 5ull); }\n\
            switch (c->cycles) { case -1: c->z = 3; }\n\
            L_000204: c->z = 1;\n}\n";

        let module = emit_side_module(&sources(&[unit], &["fn_000200"])).unwrap();

        validate_side_module(&module).unwrap();
        assert_eq!(
            section_names(&module)[1],
            "imports:env.memory,env.__stack_pointer,env.__memory_base,env.trap"
        );
    }

    #[test]
    fn output_does_not_depend_on_thread_count() {
        let units: Vec<String> = (0..8)
            .map(|i| {
                format!(
                    "void fn_{i:06X}(struct cpu *c) {{ c->d[{}] = rd16({i}); }}",
                    i % 8
                )
            })
            .collect();
        let units: Vec<&str> = units.iter().map(String::as_str).collect();
        let names: Vec<String> = (0..8).map(|i| format!("fn_{i:06X}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let sources = sources(&units, &names);
        let run = |threads| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build()
                .unwrap()
                .install(|| emit_side_module(&sources).unwrap())
        };

        assert_eq!(run(1), run(4));
    }

    #[test]
    fn refusal_names_the_unit_function_and_line() {
        let error = emit_side_module(&sources(
            &[
                "void ok(void) { }",
                "void fn_000400(struct cpu *c) {\n  float f = 1;\n}",
            ],
            &[],
        ))
        .unwrap_err();

        assert_eq!(
            error.to_string(),
            "gen_001.c:3: in fn_000400: refused: float declarations"
        );
    }

    #[test]
    fn an_export_that_is_not_defined_is_a_link_error() {
        let error =
            emit_side_module(&sources(&["void ok(void) { }"], &["z80_driver_image"])).unwrap_err();

        assert_eq!(error.kind(), ErrorKind::Link);
        assert!(error.message().contains("z80_driver_image"));
    }

    #[test]
    fn validation_rejects_garbage_and_modules_without_dylink() {
        assert_eq!(
            validate_side_module(b"\0asm").unwrap_err().kind(),
            ErrorKind::Validation
        );
        let plain = wasm_encoder::Module::new().finish();
        assert!(
            validate_side_module(&plain)
                .unwrap_err()
                .message()
                .contains("dylink.0")
        );
    }

    #[test]
    fn sources_accessors() {
        let mut sources = GeneratedC::new();
        sources
            .add_header("a.h", "x")
            .add_unit("u.c", "y")
            .add_export("e");

        assert_eq!(sources.headers().get("a.h").map(String::as_str), Some("x"));
        assert_eq!(sources.units(), [("u.c".to_string(), "y".to_string())]);
        assert_eq!(sources.exports(), ["e"]);
    }
}

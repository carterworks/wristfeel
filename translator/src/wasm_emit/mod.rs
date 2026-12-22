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

pub use crate::wasm_emit::error::{Error, ErrorKind};

pub const PLATFORM_EXPORTS: [&str; 5] = [
    "m68k_functab",
    "m68k_functab_len",
    "m68k_defer_set",
    "m68k_defer_len",
    "z80_driver_image",
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeneratedC {
    headers: BTreeMap<String, String>,
    units: Vec<(String, String)>,
    exports: Vec<String>,
}

impl GeneratedC {
    pub fn new() -> Self {
        GeneratedC::default()
    }

    pub fn add_export(&mut self, name: impl Into<String>) -> &mut Self {
        self.exports.push(name.into());
        self
    }

    pub fn add_header(&mut self, name: impl Into<String>, text: impl Into<String>) -> &mut Self {
        self.headers.insert(name.into(), text.into());
        self
    }

    pub fn add_unit(&mut self, name: impl Into<String>, text: impl Into<String>) -> &mut Self {
        self.units.push((name.into(), text.into()));
        self
    }
}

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

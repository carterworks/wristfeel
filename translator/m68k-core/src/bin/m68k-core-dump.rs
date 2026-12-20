//! Dumps every field of decoded instructions in the canonical text that
//! `tests/translator/check_m68k_core.py` also produces from the Python, so the two can be
//! compared byte for byte.
//!
//! Commands:
//! - `sweep SEED RANDOM ADDRESSES FIXED EDGES`: every opcode word followed by fixed and
//!   pseudo-random extension words at several addresses (no ROM needed);
//! - `rom ROM [BASE:FILE ...]`: every even address of the ROM and of each extra segment;
//! - `opcode-table`: the 65536-byte cycle table, raw;
//! - `image`: runs the Image commands read from stdin, one result line per command.

use std::env;
use std::fs;
use std::io::{self, BufRead, BufWriter, Write};

use anyhow::{Context, Result, bail, ensure};
use m68k_core::{
    ADDRESS_SPACE, EA, Image, Insn, base_cost, decode, format_insn, mask, opcode_table,
};

const USAGE: &str = "usage: m68k-core-dump sweep SEED RANDOM ADDRESSES FIXED EDGES\n\
       m68k-core-dump rom ROM [BASE:FILE ...]\n\
       m68k-core-dump opcode-table\n\
       m68k-core-dump image < COMMANDS";

const EXTENSION_WORDS: usize = 4;

fn python_bool(value: bool) -> &'static str {
    if value { "True" } else { "False" }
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

fn optional<T: ToString>(value: Option<T>) -> String {
    value.map_or_else(|| "None".to_string(), |value| value.to_string())
}

fn dump_line(insn: &Insn) -> String {
    let cost = match base_cost(insn) {
        Ok(cost) => cost.to_string(),
        Err(error) => format!("E:{}:{}", error.kind.name(), error.message),
    };
    let words: Vec<String> = insn.words.iter().map(u16::to_string).collect();
    format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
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
        format_insn(insn),
        cost
    )
}

fn parse_int(text: &str) -> Result<i64> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let value = match digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        Some(hex) => i64::from_str_radix(hex, 16),
        None => digits.parse(),
    }
    .with_context(|| format!("bad number {text:?}"))?;
    Ok(if negative { -value } else { value })
}

fn parse_list(text: &str) -> Result<Vec<i64>> {
    text.split(',')
        .filter(|item| !item.is_empty())
        .map(parse_int)
        .collect()
}

/// The 32-bit linear congruential generator the Python sweep uses, so both draw the same
/// extension words.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Lcg(u32);

impl Lcg {
    fn next16(&mut self) -> u16 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) as u16
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SweepSpec {
    seed: u32,
    random_count: usize,
    addresses: Vec<usize>,
    fixed: Vec<[u16; EXTENSION_WORDS]>,
    edges: Vec<i64>,
}

fn parse_sweep(arguments: &[String]) -> Result<SweepSpec> {
    let [seed, random, addresses, fixed, edges] = arguments else {
        bail!("{USAGE}");
    };
    let addresses = parse_list(addresses)?
        .into_iter()
        .map(|address| {
            ensure!(
                (0..i64::from(ADDRESS_SPACE)).contains(&address),
                "sweep address {address} is outside the address space"
            );
            Ok(address as usize)
        })
        .collect::<Result<Vec<_>>>()?;
    let fixed = fixed
        .split(';')
        .map(|group| {
            let values: Vec<u16> = parse_list(group)?
                .into_iter()
                .map(|value| value as u16)
                .collect();
            <[u16; EXTENSION_WORDS]>::try_from(values)
                .map_err(|values| anyhow::anyhow!("pattern {values:?} is not 4 words"))
        })
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        !addresses.is_empty() && !fixed.is_empty(),
        "sweep needs at least one address and one fixed pattern"
    );
    Ok(SweepSpec {
        seed: parse_int(seed)? as u32,
        random_count: usize::try_from(parse_int(random)?).context("negative random count")?,
        addresses,
        fixed,
        edges: parse_list(edges)?,
    })
}

fn write_case(
    flat: &mut [u8],
    address: usize,
    word: u16,
    pattern: &[u16; EXTENSION_WORDS],
    out: &mut impl Write,
) -> Result<()> {
    let mut bytes = [0u8; 2 * (1 + EXTENSION_WORDS)];
    let (chunks, _) = bytes.as_chunks_mut::<2>();
    for (chunk, value) in chunks.iter_mut().zip(std::iter::once(&word).chain(pattern)) {
        *chunk = value.to_be_bytes();
    }
    let end = (address + bytes.len()).min(flat.len());
    flat[address..end].copy_from_slice(&bytes[..end - address]);
    writeln!(out, "{}", dump_line(&decode(flat, address as i64)))?;
    Ok(())
}

fn write_sweep(spec: &SweepSpec, out: &mut impl Write) -> Result<()> {
    let mut generator = Lcg(spec.seed);
    let mut flat = vec![0u8; ADDRESS_SPACE as usize];
    let mut patterns = spec.fixed.clone();
    for word in 0..=u16::MAX {
        patterns.truncate(spec.fixed.len());
        for _ in 0..spec.random_count {
            patterns.push(std::array::from_fn(|_| generator.next16()));
        }
        for (index, pattern) in patterns.iter().enumerate() {
            let address = spec.addresses[(usize::from(word) + index) % spec.addresses.len()];
            write_case(&mut flat, address, word, pattern, out)?;
        }
        for &address in &spec.addresses {
            write_case(&mut flat, address, word, &spec.fixed[0], out)?;
        }
    }
    for &address in &spec.edges {
        writeln!(out, "{}", dump_line(&decode(&flat, address)))?;
    }
    Ok(())
}

fn write_ranges(image: &Image, ranges: &[(i64, usize)], out: &mut impl Write) -> Result<()> {
    for &(base, length) in ranges {
        for addr in (base..base + length as i64).step_by(2) {
            writeln!(out, "{}", dump_line(&decode(&image.flat, addr)))?;
        }
    }
    Ok(())
}

fn dump_rom(arguments: &[String], out: &mut impl Write) -> Result<()> {
    let Some((rom_path, specs)) = arguments.split_first() else {
        bail!("{USAGE}");
    };
    let data = fs::read(rom_path).with_context(|| format!("reading {rom_path}"))?;
    let mut image = Image::from_rom(&data)?;
    let mut ranges = vec![(0, data.len())];
    for spec in specs {
        let (base, path) = spec
            .split_once(':')
            .with_context(|| format!("segment {spec:?} is not BASE:FILE"))?;
        let base =
            i64::from_str_radix(base, 16).with_context(|| format!("segment base in {spec:?}"))?;
        let bytes = fs::read(path).with_context(|| format!("reading {path}"))?;
        let segment = image.add_segment(base, &bytes, path)?;
        ranges.push((i64::from(segment.base), segment.len()));
    }
    write_ranges(&image, &ranges, out)
}

fn image_command(image: &mut Image, line: &str) -> Result<String> {
    let mut fields = line.split(' ');
    let command = fields.next().unwrap_or_default();
    let mut next_int = || parse_int(fields.next().context("missing argument")?);
    Ok(match command {
        "add" => {
            let base = next_int()?;
            let length = usize::try_from(next_int()?).context("negative segment length")?;
            let seed = next_int()?;
            let name = line.splitn(5, ' ').nth(4).unwrap_or_default();
            let data: Vec<u8> = (0..length)
                .map(|index| ((seed + 7 * index as i64) & 0xFF) as u8)
                .collect();
            match image.add_segment(base, &data, name) {
                Ok(segment) => segment.repr(),
                Err(error) => format!("{}: {error}", error.kind()),
            }
        }
        "segment_of" => match image.segment_index_of(next_int()?) {
            Some(index) => format!("{index}:{}", image.segments[index].repr()),
            None => "None".to_string(),
        },
        "contains" => python_bool(image.contains(next_int()?)).to_string(),
        "contains_range" => {
            let addr = next_int()?;
            python_bool(image.contains_range(addr, next_int()?)).to_string()
        }
        "read" => {
            let addr = next_int()?;
            let size = usize::try_from(next_int()?).context("negative read size")?;
            ensure!(size <= 8, "read of {size} bytes does not fit in a u64");
            optional(image.read(addr, size))
        }
        "read_word" => optional(image.read_word(next_int()?)),
        "read_long" => optional(image.read_long(next_int()?)),
        "rom_size" => image.rom_size().to_string(),
        "mask" => mask(next_int()?).to_string(),
        "flat" => {
            let addr = next_int()?;
            let byte = usize::try_from(addr)
                .ok()
                .and_then(|addr| image.flat.get(addr))
                .with_context(|| format!("flat address {addr} is outside the address space"))?;
            byte.to_string()
        }
        "decode" => dump_line(&decode(&image.flat, next_int()?)),
        _ => bail!("unknown image command {command:?}"),
    })
}

fn run_image_script(input: impl BufRead, out: &mut impl Write) -> Result<()> {
    let mut image = Image::new();
    for line in input.lines() {
        let line = line.context("reading image commands")?;
        writeln!(out, "{}", image_command(&mut image, &line)?)?;
    }
    Ok(())
}

fn run(arguments: &[String], out: &mut impl Write) -> Result<()> {
    match arguments.split_first() {
        Some((command, rest)) if command == "sweep" => write_sweep(&parse_sweep(rest)?, out),
        Some((command, rest)) if command == "rom" => dump_rom(rest, out),
        Some((command, _)) if command == "opcode-table" => Ok(out.write_all(&opcode_table())?),
        Some((command, _)) if command == "image" => run_image_script(io::stdin().lock(), out),
        _ => bail!("{USAGE}"),
    }
}

fn main() -> Result<()> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let mut out = BufWriter::with_capacity(1 << 20, io::stdout().lock());
    run(&arguments, &mut out)?;
    out.flush().context("writing the dump")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn python_values_render_like_python() {
        assert_eq!(python_bool(true), "True");
        assert_eq!(optional(None::<u8>), "None");
        assert_eq!(optional(Some(-3)), "-3");
        assert_eq!(ea_fields(&None), "None");
        assert_eq!(ea_fields(&Some(EA::imm(5))), "imm,0,0,0,False,False,5");
    }

    #[test]
    fn dump_line_lists_every_field() {
        let line = dump_line(&decode(&[0x4E, 0x75], 0));

        assert_eq!(line, "0|2|rts|0|None|None|None|None|ret|{}|20085|rts|16");
    }

    #[test]
    fn numbers_parse_in_decimal_and_hex() {
        assert_eq!(parse_int("-4").unwrap(), -4);
        assert_eq!(parse_int("0xFF9000").unwrap(), 0xFF_9000);
        assert!(parse_int("zz").is_err());
        assert_eq!(parse_list("1,,0x10").unwrap(), vec![1, 16]);
    }

    #[test]
    fn lcg_matches_the_python_generator() {
        let mut generator = Lcg(0);

        assert_eq!(generator.next16(), 0);
        assert_eq!(generator.next16(), 0xD3DC);
        assert_eq!(generator, Lcg(0xD3DC_167E));
    }

    #[test]
    fn sweep_arguments_are_validated() {
        let spec = parse_sweep(&strings(&["7", "1", "0,4096", "1,2,3,4;0,0,0,0", "-2"])).unwrap();

        assert_eq!(spec.addresses, vec![0, 4096]);
        assert_eq!(spec.fixed, vec![[1, 2, 3, 4], [0; 4]]);
        assert_eq!((spec.seed, spec.random_count, spec.edges), (7, 1, vec![-2]));
        assert!(parse_sweep(&strings(&["7", "1", "-1", "1,2,3,4", ""])).is_err());
        assert!(parse_sweep(&strings(&["7", "1", "0", "1,2,3", ""])).is_err());
        assert!(parse_sweep(&strings(&["7"])).is_err());
    }

    #[test]
    fn a_case_is_truncated_at_the_end_of_the_buffer() {
        let mut flat = vec![0u8; 4];
        let mut out = Vec::new();

        write_case(&mut flat, 0, 0x4EF9, &[0x0001, 0x0002, 0, 0], &mut out).unwrap();

        assert_eq!(flat, vec![0x4E, 0xF9, 0x00, 0x01]);
        assert!(String::from_utf8(out).unwrap().contains("|illegal|"));
    }

    #[test]
    fn sweep_writes_one_line_per_case() {
        let spec = SweepSpec {
            seed: 1,
            random_count: 1,
            addresses: vec![0x1000],
            fixed: vec![[0; 4]],
            edges: vec![-1],
        };
        let mut out = Vec::new();

        write_sweep(&spec, &mut out).unwrap();

        let text = String::from_utf8(out).unwrap();
        assert_eq!(text.lines().count(), 0x10000 * 3 + 1);
        assert!(text.lines().last().unwrap().starts_with("-1|2|illegal|"));
    }

    #[test]
    fn ranges_dump_every_even_address() {
        let image = Image::from_rom(&[0x4E, 0x71, 0x4E, 0x75, 0x00]).unwrap();
        let mut out = Vec::new();

        write_ranges(&image, &[(0, 5)], &mut out).unwrap();

        let text = String::from_utf8(out).unwrap();
        let ops: Vec<&str> = text
            .lines()
            .map(|line| line.split('|').nth(2).unwrap())
            .collect();
        assert_eq!(ops, vec!["nop", "rts", "ori"]);
    }

    #[test]
    fn rom_needs_a_path() {
        assert!(dump_rom(&[], &mut Vec::new()).is_err());
    }

    #[test]
    fn image_script_answers_each_command() {
        let script = "add 0x0 4 1 rom\nadd 0x2 2 0 it's\nsegment_of 1\nread_long 0\nmask -1\n";
        let mut out = Vec::new();

        run_image_script(script.as_bytes(), &mut out).unwrap();

        assert_eq!(
            String::from_utf8(out).unwrap(),
            "Segment(0x000000, 4, 'rom')\n\
             ValueError: segment \"it's\" at 0x000002 overlaps segment 'rom' at 0x000000\n\
             0:Segment(0x000000, 4, 'rom')\n\
             17305366\n\
             16777215\n"
        );
    }

    #[test]
    fn image_commands_reject_bad_input() {
        let mut image = Image::new();

        assert!(image_command(&mut image, "bogus 1").is_err());
        assert!(image_command(&mut image, "contains").is_err());
        assert!(image_command(&mut image, "flat -1").is_err());
        assert!(image_command(&mut image, "read 0 9").is_err());
        assert_eq!(
            image_command(&mut image, "contains_range 0 2").unwrap(),
            "False"
        );
        assert_eq!(image_command(&mut image, "rom_size").unwrap(), "0");
    }

    #[test]
    fn run_dispatches_and_rejects_unknown_commands() {
        let mut out = Vec::new();

        run(&strings(&["opcode-table"]), &mut out).unwrap();

        assert_eq!(out.len(), 0x10000);
        assert!(run(&strings(&["bogus"]), &mut Vec::new()).is_err());
    }
}

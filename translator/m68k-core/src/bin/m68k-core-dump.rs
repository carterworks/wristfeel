use std::env;
use std::fs;
use std::io::{self, BufRead, BufWriter, Write};
use std::process::ExitCode;

use m68k_core::{EA, Image, Insn, base_cost, decode, format_insn, mask, opcode_table};

const USAGE: &str = "usage: m68k-core-dump sweep SEED RANDOM ADDRESSES FIXED EDGES\n\
       m68k-core-dump rom ROM [BASE:FILE ...]\n\
       m68k-core-dump opcode-table\n\
       m68k-core-dump image < COMMANDS";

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

fn parse_int(text: &str) -> Result<i64, String> {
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
    .map_err(|error| format!("bad number {text:?}: {error}"))?;
    Ok(if negative { -value } else { value })
}

fn parse_list(text: &str) -> Result<Vec<i64>, String> {
    text.split(',')
        .filter(|item| !item.is_empty())
        .map(parse_int)
        .collect()
}

struct Lcg(u32);

impl Lcg {
    fn next16(&mut self) -> u16 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) as u16
    }
}

fn sweep(arguments: &[String], out: &mut impl Write) -> Result<(), String> {
    let [seed, random, addresses, fixed, edges] = arguments else {
        return Err(USAGE.to_string());
    };
    let mut generator = Lcg(parse_int(seed)? as u32);
    let random_count = parse_int(random)? as usize;
    let addresses = parse_list(addresses)?;
    let fixed: Vec<Vec<u16>> = fixed
        .split(';')
        .map(|group| {
            parse_list(group).map(|values| values.iter().map(|&value| value as u16).collect())
        })
        .collect::<Result<_, _>>()?;
    let edges = parse_list(edges)?;
    let mut flat = vec![0u8; mask(-1) as usize + 1];
    for word in 0..=u16::MAX {
        let mut patterns = fixed.clone();
        for _ in 0..random_count {
            patterns.push((0..4).map(|_| generator.next16()).collect());
        }
        let mut cases: Vec<(i64, &[u16])> = patterns
            .iter()
            .enumerate()
            .map(|(index, pattern)| {
                (
                    addresses[(word as usize + index) % addresses.len()],
                    pattern.as_slice(),
                )
            })
            .collect();
        cases.extend(
            addresses
                .iter()
                .map(|&address| (address, fixed[0].as_slice())),
        );
        for (address, pattern) in cases {
            let mut bytes = word.to_be_bytes().to_vec();
            for extension in pattern {
                bytes.extend_from_slice(&extension.to_be_bytes());
            }
            let start = address as usize;
            let end = (start + bytes.len()).min(flat.len());
            flat[start..end].copy_from_slice(&bytes[..end - start]);
            writeln!(out, "{}", dump_line(&decode(&flat, address))).map_err(|e| e.to_string())?;
        }
    }
    for address in edges {
        writeln!(out, "{}", dump_line(&decode(&flat, address))).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn add_segments(image: &mut Image, specs: &[String]) -> Result<Vec<(i64, usize)>, String> {
    let mut ranges = Vec::new();
    for spec in specs {
        let (base, path) = spec
            .split_once(':')
            .ok_or_else(|| format!("segment {spec:?} is not BASE:FILE"))?;
        let base = i64::from_str_radix(base, 16).map_err(|error| error.to_string())?;
        let data = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
        let segment = image
            .add_segment(base, &data, path)
            .map_err(|error| error.message)?;
        ranges.push((segment.base as i64, segment.len()));
    }
    Ok(ranges)
}

fn rom(arguments: &[String], out: &mut impl Write) -> Result<(), String> {
    let Some((rom_path, specs)) = arguments.split_first() else {
        return Err(USAGE.to_string());
    };
    let data = fs::read(rom_path).map_err(|error| format!("{rom_path}: {error}"))?;
    let mut image = Image::from_rom(&data).map_err(|error| error.message)?;
    let mut ranges = vec![(0i64, data.len())];
    ranges.extend(add_segments(&mut image, specs)?);
    for (base, length) in ranges {
        for addr in (base..base + length as i64).step_by(2) {
            writeln!(out, "{}", dump_line(&decode(&image.flat, addr)))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn image_command(image: &mut Image, line: &str) -> Result<String, String> {
    let mut fields = line.split(' ');
    let command = fields.next().unwrap_or_default();
    let mut next_int = || parse_int(fields.next().ok_or("missing argument")?);
    Ok(match command {
        "add" => {
            let base = next_int()?;
            let length = next_int()? as usize;
            let seed = next_int()?;
            let name = line.splitn(5, ' ').nth(4).unwrap_or_default();
            let data: Vec<u8> = (0..length)
                .map(|index| ((seed + 7 * index as i64) & 0xFF) as u8)
                .collect();
            match image.add_segment(base, &data, name) {
                Ok(segment) => segment.repr(),
                Err(error) => format!("{}: {}", error.kind(), error.message),
            }
        }
        "segment_of" => {
            let addr = next_int()?;
            match image.segment_index_of(addr) {
                Some(index) => format!("{index}:{}", image.segments[index].repr()),
                None => "None".to_string(),
            }
        }
        "contains" => python_bool(image.contains(next_int()?)).to_string(),
        "contains_range" => {
            let addr = next_int()?;
            python_bool(image.contains_range(addr, next_int()?)).to_string()
        }
        "read" => {
            let addr = next_int()?;
            optional(image.read(addr, next_int()? as usize))
        }
        "read_word" => optional(image.read_word(next_int()?)),
        "read_long" => optional(image.read_long(next_int()?)),
        "rom_size" => image.rom_size().to_string(),
        "mask" => mask(next_int()?).to_string(),
        "flat" => image.flat[next_int()? as usize].to_string(),
        "decode" => dump_line(&decode(&image.flat, next_int()?)),
        _ => return Err(format!("unknown image command {command:?}")),
    })
}

fn image_script(out: &mut impl Write) -> Result<(), String> {
    let mut image = Image::new();
    for line in io::stdin().lock().lines() {
        let line = line.map_err(|error| error.to_string())?;
        let result = image_command(&mut image, &line)?;
        writeln!(out, "{result}").map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn run(arguments: &[String]) -> Result<(), String> {
    let stdout = io::stdout();
    let mut out = BufWriter::with_capacity(1 << 20, stdout.lock());
    match arguments.split_first() {
        Some((command, rest)) if command == "sweep" => sweep(rest, &mut out)?,
        Some((command, rest)) if command == "rom" => rom(rest, &mut out)?,
        Some((command, _)) if command == "opcode-table" => {
            out.write_all(&opcode_table()).map_err(|e| e.to_string())?
        }
        Some((command, _)) if command == "image" => image_script(&mut out)?,
        _ => return Err(USAGE.to_string()),
    }
    out.flush().map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("m68k-core-dump: {message}");
            ExitCode::FAILURE
        }
    }
}

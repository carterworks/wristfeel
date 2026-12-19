//! The subset of Python's argparse (3.14) the translator tools use: long
//! options taking one value or none, unique-prefix abbreviations,
//! `-h/--help`, required options, and argparse's messages and exit codes,
//! with usage text formatted for argparse's default 80 columns.

use std::collections::BTreeMap;

use crate::pycompat::{Uncaught, repr_str};

/// Whether an option takes a value, and whether it must be given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OptKind {
    Value { required: bool },
    Flag,
}

/// One `--name` option of a [`Parser`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptSpec {
    name: &'static str,
    kind: OptKind,
}

impl OptSpec {
    /// An optional option taking one value (`--name VALUE` or `--name=VALUE`).
    pub const fn value(name: &'static str) -> OptSpec {
        OptSpec {
            name,
            kind: OptKind::Value { required: false },
        }
    }

    /// An option taking one value that must be given.
    pub const fn required(name: &'static str) -> OptSpec {
        OptSpec {
            name,
            kind: OptKind::Value { required: true },
        }
    }

    /// A `store_true` flag.
    pub const fn flag(name: &'static str) -> OptSpec {
        OptSpec {
            name,
            kind: OptKind::Flag,
        }
    }
}

/// An argparse parser: the program name, its usage and help texts as argparse
/// prints them, and its options in declaration order.
#[derive(Debug, Clone, Copy)]
pub struct Parser {
    prog: &'static str,
    usage: &'static str,
    help: &'static str,
    options: &'static [OptSpec],
}

/// How a parse ends without arguments: what to print and the exit code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exit {
    stdout: String,
    stderr: String,
    code: u8,
}

impl Exit {
    /// Text for stdout (the help).
    pub fn stdout(&self) -> &str {
        &self.stdout
    }

    /// Text for stderr (usage and error).
    pub fn stderr(&self) -> &str {
        &self.stderr
    }

    /// The process exit code: 0 after help, 2 after an error.
    pub fn code(&self) -> u8 {
        self.code
    }
}

/// The parsed options: values by option name, flags present with an empty
/// value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Args {
    values: BTreeMap<&'static str, String>,
}

impl Args {
    /// The value given for `name` (for example `"--rom"`), if any; the last
    /// one wins when the option is repeated.
    pub fn value(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    /// Whether the flag `name` was given.
    pub fn flag(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }
}

const HELP: &str = "--help";

/// What argparse makes of one command-line word before consuming any.
enum Classified<'a> {
    Positional,
    Separator,
    Unknown,
    Known {
        name: &'static str,
        explicit: Option<&'a str>,
        attached_by_equals: bool,
    },
}

fn is_negative_number(arg: &str) -> bool {
    let digits = &arg[1..];
    let all_digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    (!digits.is_empty() && all_digits(digits))
        || digits.split_once('.').is_some_and(|(whole, fraction)| {
            all_digits(whole) && !fraction.is_empty() && all_digits(fraction)
        })
}

impl Parser {
    /// A parser named `prog` printing `usage` before errors and `help` for
    /// `-h`; both texts end with a newline.
    pub const fn new(
        prog: &'static str,
        usage: &'static str,
        help: &'static str,
        options: &'static [OptSpec],
    ) -> Parser {
        Parser {
            prog,
            usage,
            help,
            options,
        }
    }

    /// `parser.error(message)`: usage and `"<prog>: error: <message>"` on
    /// stderr, exit code 2.
    pub fn error(&self, message: &str) -> Exit {
        Exit {
            stdout: String::new(),
            stderr: format!("{}{}: error: {}\n", self.usage, self.prog, message),
            code: 2,
        }
    }

    fn option_strings(&self) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
        [("-h", HELP), (HELP, HELP)]
            .into_iter()
            .chain(self.options.iter().map(|spec| (spec.name, spec.name)))
    }

    fn display_name(name: &str) -> &str {
        if name == HELP { "-h/--help" } else { name }
    }

    fn exact(&self, text: &str) -> Option<&'static str> {
        self.option_strings()
            .find(|(option, _)| *option == text)
            .map(|(_, name)| name)
    }

    fn classify<'a>(&self, arg: &'a str) -> Result<Classified<'a>, Exit> {
        if arg.is_empty() || !arg.starts_with('-') {
            return Ok(Classified::Positional);
        }
        if let Some(name) = self.exact(arg) {
            return Ok(Classified::Known {
                name,
                explicit: None,
                attached_by_equals: false,
            });
        }
        if arg.len() == 1 {
            return Ok(Classified::Positional);
        }
        let (prefix, explicit) = match arg.split_once('=') {
            Some((prefix, explicit)) => (prefix, Some(explicit)),
            None => (arg, None),
        };
        if explicit.is_some()
            && let Some(name) = self.exact(prefix)
        {
            return Ok(Classified::Known {
                name,
                explicit,
                attached_by_equals: true,
            });
        }
        let matches: Vec<(&'static str, &'static str, Option<&'a str>, bool)> =
            if arg.starts_with("--") {
                self.option_strings()
                    .filter(|(option, _)| option.starts_with(prefix))
                    .map(|(option, name)| (option, name, explicit, explicit.is_some()))
                    .collect()
            } else {
                let short_end = arg.char_indices().nth(2).map_or(arg.len(), |(i, _)| i);
                let (short_prefix, short_explicit) = arg.split_at(short_end);
                self.option_strings()
                    .filter_map(|(option, name)| {
                        if option == short_prefix {
                            Some((option, name, Some(short_explicit), false))
                        } else if option.starts_with(arg) {
                            Some((option, name, None, false))
                        } else {
                            None
                        }
                    })
                    .collect()
            };
        match matches.as_slice() {
            [] if is_negative_number(arg) || arg.contains(' ') => Ok(Classified::Positional),
            [] => Ok(Classified::Unknown),
            [(_, name, explicit, attached_by_equals)] => Ok(Classified::Known {
                name,
                explicit: *explicit,
                attached_by_equals: *attached_by_equals,
            }),
            [..] => {
                let names: Vec<&str> = matches.iter().map(|(option, ..)| *option).collect();
                Err(self.error(&format!(
                    "ambiguous option: {arg} could match {}",
                    names.join(", ")
                )))
            }
        }
    }

    fn spec(&self, name: &str) -> Option<&OptSpec> {
        self.options.iter().find(|spec| spec.name == name)
    }

    /// Parses `argv` (without the program name) as `parser.parse_args` does.
    ///
    /// # Errors
    ///
    /// Returns the [`Exit`] argparse would end with: the help text for
    /// `-h`/`--help`, or usage and an error for an ambiguous or unknown
    /// option, a missing value, an explicit value given to a flag, or a
    /// missing required option.
    pub fn parse(&self, argv: &[String]) -> Result<Args, Exit> {
        let mut classified = Vec::with_capacity(argv.len());
        let mut after_separator = false;
        for arg in argv {
            classified.push(if after_separator {
                Classified::Positional
            } else if arg == "--" {
                after_separator = true;
                Classified::Separator
            } else {
                self.classify(arg)?
            });
        }
        let mut args = Args::default();
        let mut extras: Vec<&str> = Vec::new();
        let mut index = 0;
        while index < argv.len() {
            match classified[index] {
                Classified::Positional | Classified::Separator | Classified::Unknown => {
                    extras.push(&argv[index]);
                }
                Classified::Known {
                    name,
                    explicit,
                    attached_by_equals,
                } => {
                    let takes_value = self
                        .spec(name)
                        .is_some_and(|spec| matches!(spec.kind, OptKind::Value { .. }));
                    if takes_value {
                        let value = match (explicit, classified.get(index + 1)) {
                            (Some(value), _) => value.to_string(),
                            (None, Some(Classified::Positional)) => {
                                index += 1;
                                argv[index].clone()
                            }
                            (None, _) => {
                                return Err(self.error(&format!(
                                    "argument {}: expected one argument",
                                    Self::display_name(name)
                                )));
                            }
                        };
                        args.values.insert(name, value);
                    } else {
                        // argparse reads `-hX` as `-h` followed by more short
                        // flags, and prints the help before it looks at them.
                        let attached_short_help = name == HELP && !attached_by_equals;
                        if let Some(value) = explicit
                            && !(attached_short_help && !value.is_empty())
                        {
                            return Err(self.error(&format!(
                                "argument {}: ignored explicit argument {}",
                                Self::display_name(name),
                                repr_str(value)
                            )));
                        }
                        if name == HELP {
                            return Err(Exit {
                                stdout: self.help.to_string(),
                                stderr: String::new(),
                                code: 0,
                            });
                        }
                        args.values.insert(name, String::new());
                    }
                }
            }
            index += 1;
        }
        let missing: Vec<&str> = self
            .options
            .iter()
            .filter(|spec| {
                matches!(spec.kind, OptKind::Value { required: true })
                    && !args.values.contains_key(spec.name)
            })
            .map(|spec| spec.name)
            .collect();
        if !missing.is_empty() {
            return Err(self.error(&format!(
                "the following arguments are required: {}",
                missing.join(", ")
            )));
        }
        if !extras.is_empty() {
            return Err(self.error(&format!("unrecognized arguments: {}", extras.join(" "))));
        }
        Ok(args)
    }
}

/// The exception Python's `open` or `os.makedirs` raises for an OS error on
/// `path`, such as `FileNotFoundError: [Errno 2] No such file or directory:
/// 'x'`.
pub fn os_error(error: &std::io::Error, path: &str) -> Uncaught {
    let Some(errno) = error.raw_os_error() else {
        return Uncaught::new("OSError", error.to_string());
    };
    let kind = match errno {
        1 | 13 => "PermissionError",
        2 => "FileNotFoundError",
        17 => "FileExistsError",
        20 => "NotADirectoryError",
        21 => "IsADirectoryError",
        _ => "OSError",
    };
    let description = std::io::Error::from_raw_os_error(errno).to_string();
    let suffix = format!(" (os error {errno})");
    let strerror = description.strip_suffix(&suffix).unwrap_or(&description);
    Uncaught::new(
        kind,
        format!("[Errno {errno}] {strerror}: {}", repr_str(path)),
    )
}

/// The exception Python's strict UTF-8 decoding of `data` raises for `error`.
pub fn unicode_decode_error(data: &[u8], error: &std::str::Utf8Error) -> Uncaught {
    let position = error.valid_up_to();
    let byte = data.get(position).copied().unwrap_or_default();
    let reason = match error.error_len() {
        None => "unexpected end of data",
        Some(_) if matches!(byte, 0x80..=0xC1 | 0xF5..=0xFF) => "invalid start byte",
        Some(_) => "invalid continuation byte",
    };
    Uncaught::new(
        "UnicodeDecodeError",
        format!("'utf-8' codec can't decode byte 0x{byte:02x} in position {position}: {reason}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPTIONS: &[OptSpec] = &[
        OptSpec::value("--one"),
        OptSpec::value("--out"),
        OptSpec::flag("--quiet"),
        OptSpec::required("--rom"),
    ];
    const PARSER: Parser = Parser::new("p", "usage: p\n", "help\n", OPTIONS);

    fn parse(text: &str) -> Result<Args, Exit> {
        let argv: Vec<String> = text
            .split(' ')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        PARSER.parse(&argv)
    }

    fn error_text(text: &str) -> String {
        parse(text).unwrap_err().stderr().to_string()
    }

    #[test]
    fn values_prefixes_and_flags() {
        let args = parse("--rom r --one=12 --ou -5 --q").unwrap();
        assert_eq!(args.value("--one"), Some("12"));
        assert_eq!(args.value("--out"), Some("-5"));
        assert!(args.flag("--quiet"));
        assert!(!args.flag("--one-more"));
        assert_eq!(parse("--rom a --rom b").unwrap().value("--rom"), Some("b"));
    }

    #[test]
    fn errors_match_argparse() {
        assert_eq!(
            error_text("--rom r --o 1"),
            "usage: p\np: error: ambiguous option: --o could match --one, --out\n"
        );
        assert_eq!(
            error_text("--rom r --one -- 1"),
            "usage: p\np: error: argument --one: expected one argument\n"
        );
        assert_eq!(
            error_text("--rom r --quiet=1"),
            "usage: p\np: error: argument --quiet: ignored explicit argument '1'\n"
        );
        assert_eq!(
            error_text("--rom r x -- y"),
            "usage: p\np: error: unrecognized arguments: x -- y\n"
        );
        assert_eq!(
            error_text("--one 1"),
            "usage: p\np: error: the following arguments are required: --rom\n"
        );
        assert_eq!(
            error_text("-h=1"),
            "usage: p\np: error: argument -h/--help: ignored explicit argument '1'\n"
        );
    }

    #[test]
    fn help_wins_over_later_errors() {
        let exit = parse("--he --x").unwrap_err();
        assert_eq!(
            (exit.code(), exit.stdout(), exit.stderr()),
            (0, "help\n", "")
        );
        assert_eq!(PARSER.error("bad").code(), 2);
    }

    #[test]
    fn negative_numbers_and_spaced_words_are_values() {
        assert!(is_negative_number("-5"));
        assert!(is_negative_number("-.5"));
        assert!(!is_negative_number("-a"));
        let argv = vec!["--rom".to_string(), "-a b".to_string()];
        assert_eq!(PARSER.parse(&argv).unwrap().value("--rom"), Some("-a b"));
    }

    #[test]
    fn os_errors_read_like_python() {
        let error = std::io::Error::from_raw_os_error(2);
        let uncaught = os_error(&error, "x");
        assert_eq!(uncaught.kind(), "FileNotFoundError");
        assert_eq!(
            uncaught.message(),
            "[Errno 2] No such file or directory: 'x'"
        );
        assert_eq!(
            os_error(&std::io::Error::other("odd"), "x").kind(),
            "OSError"
        );
    }

    #[test]
    fn decode_errors_read_like_python() {
        let data: Vec<u8> = vec![b'a', b'b', 0xFF, b'c'];
        let error = std::str::from_utf8(&data).unwrap_err();
        assert_eq!(
            unicode_decode_error(&data, &error).last_line(),
            "UnicodeDecodeError: 'utf-8' codec can't decode byte 0xff in position 2: \
             invalid start byte"
        );
    }
}

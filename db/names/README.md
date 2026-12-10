# db/names - the naming database
Five committed text files, edited only through `python3 tools/names.py`.
`ram.txt`: `ADDR SIZE NAME EVIDENCE`, size in bytes or `N*K`.
`functions.txt`: `ADDR NAME EVIDENCE`, where the address is an analysis entry.
`structs.txt`: `struct NAME`, then `field STRUCT 0xOFFSET SIZE FIELD EVIDENCE`.
`rom.txt`: `ADDR KIND SIZE NAME EVIDENCE`, kind `table|jump-table|script|string|data`, size `-`, `N` or `COUNT*ENTRY`; never the bytes.
`aliases.txt`: `OLD NEW EVIDENCE`, a deprecated spelling kept by `rename --keep-alias` or `add-alias`; NEW is a live name or a `<struct>_<field>` identifier.
Addresses are six upper-case hex digits; offsets are `0x` C hex.
Evidence is one line citing a six-digit address and what the code does with it.
Names are lower_snake_case and unique across variables, functions, ROM symbols, aliases and structs; a field is unique inside its struct.
Every edit takes `build/names.lock`; run `./dev ram-profile` before `add-var` and gate with `./dev check-names`.
The header `build/gen/names.h` is generated and never committed; docs/notes/naming.md documents it.

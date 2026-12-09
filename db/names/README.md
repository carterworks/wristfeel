# db/names - the naming database
Three committed text files, edited only through `python3 tools/names.py`.
`ram.txt`: `ADDR SIZE NAME EVIDENCE`, size in bytes or `N*K`.
`functions.txt`: `ADDR NAME EVIDENCE`, where the address is an analysis entry.
`structs.txt`: `struct NAME`, then `field STRUCT 0xOFFSET SIZE FIELD EVIDENCE`.
Addresses are six upper-case hex digits; offsets are `0x` C hex.
Evidence is one line citing a six-digit address and what the code does with it.
Names are lower_snake_case and unique across variables, functions and structs; a field is unique inside its struct.
Every edit takes `build/names.lock`; run `./dev ram-profile` before `add-var` and gate with `./dev check-names`.
The header `build/gen/names.h` is generated and never committed.

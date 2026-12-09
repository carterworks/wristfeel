# The 68000 sound module: songs, sound effects and PCM samples

Scope: this note documents the 68000 module that sequences Ristar's music and
sound effects, the data formats it reads, the interface it has with the Z80 PCM
driver, and what all of that means for testing, for a later hand decompilation and
for extracting the music data at build time. Everything below was measured on this
tree (2026-12-09); the reader is `tools/sound/` and the check is
`./dev check-sound-tools`.

Nothing from the ROM is reproduced here. The note gives addresses, sizes, field
layouts and prose only; the sequence bytes, voice tables and sample data stay in
`rom/ristar.md` and under `build/sound/`.

## 0. Evidence

Read for this note: `AGENTS.md`, `docs/DESIGN.md`, `docs/notes/z80_driver.md`,
`docs/hw/ym2612_spec.md`, `docs/hw/psg_spec.md`, `tools/db.py`, `tools/worklist.py`,
the translated C of the range (`build/gen/gen_041.c`, `gen_042.c`), the analysis
database (`build/gen/analysis.json`), the reference run states under
`build/ref/idle/state/`, and the ROM at run time through a read-only 68000
disassembler and `tools/sound/`. No file under `$GPGX_SRC` or third-party code
under `oracle/` was read.

Measurements quoted from `docs/notes/z80_driver.md` (the YM write counts and the
Z80 upload) were made by that note's diagnostic build from the same tree; they are
cited as such, not re-measured here.

The strongest runtime evidence is the reference emulator's idle run. At frame 300
the work RAM at `0xFFE000` holds song 34's tempo byte at `+2`, the pointer
`0x000DDB47` at `+0x20` (song 34's instrument table), and channel pointers at
`0xFFE04A + 0x34*n` equal the song 34 header's pointers plus playback progress.
Channel 2's byte `+0x25` equals the first byte of instrument 0 at `0x0DDB47`.
That ties the header/voice layout below to the running game, not just to the code.

## 1. Structure of the module

### 1.1 Address map

The module's code and its in-line tables occupy `0x0C8000-0x0CA2F5`; its data
follows. It is not confined to `0xC8000-0xC9FFF`.

| range | content | size |
|---|---|---|
| `0xC8000-0xC800F` | 16-byte ASCII signature and a few constants (not reproduced) | 16 |
| `0xC8010-0xC8013` | state base pointer, `0x00FFE000` | 4 |
| `0xC8014-0xC801F` | three public entry points (`bra.w`) | 12 |
| `0xC8020-0xC804F` | twelve 32-bit constants used by `lea`/`movea` PC-relative | 48 |
| `0xC8050-0xC8113` | 8 long pointers to pitch-envelope byte arrays, then the arrays | 196 |
| `0xC8114-0xC83E1` | 30 long pointers to PSG pitch/vibrato arrays, then the arrays | 718 |
| `0xC83E2-0xC8499` | 46 four-byte PCM note records | 184 |
| `0xC849A-0xC8529` | 36 four-byte PCM command records | 144 |
| `0xC852A-0xC85B1` | 34 long song-header pointers | 136 |
| `0xC85B2-0xC867D` | 204 command-priority bytes, one per command 1..204 | 204 |
| `0xC867E-0xCA2F5` | code and in-line tables (see 1.6) | 7288 |
| `0xCA2F6-0xCA4D9` | 121 long sound-effect record pointers | 484 |
| `0xCA4DA-0xCC0xx` | 121 sound-effect records (header, channel records, sequences, voices) | ~7000 |
| `0xCC100-0xCC4AF` | 59 sixteen-byte PCM sample descriptors | 944 |
| `0xCC4B0-0xCC598` | 233-byte alternate Z80 entry blob (loaded by command 2) | 233 |
| `0xCC599-0xCDBF3` | Z80 PCM driver image (see `docs/notes/z80_driver.md`) | 5723 |
| `0xCDBF4-0xDDB79` | 34 song headers, their sequences and instrument tables | ~68 KiB |
| `0xDDB7A-0x11A6E4` | PCM sample data | 248682 |

The code proper is 2003 distinct 68000 instructions in 6926 bytes; the analysis
database lists 112 function entries in the range, 8282 bytes if the shared tails
are counted once per entry.

### 1.2 Entry points and who calls them

| entry | role | callers outside the module |
|---|---|---|
| `0x0C8014` | command 0: load the Z80 PCM driver image and initialise the YM | `0x006350` (sound-system init), called by `bsr` at `0x0004BC` during boot |
| `0x0C8018` | command 1: one frame of the sequencer | `0x004284` (vertical interrupt, vector `$78`), and the VDP-DMA hint handlers `0x00E142`, `0x00E1D2`, `0x00E250`, `0x00E2A0`, `0x00E30E` (each calls it once while a long transfer runs, gated by `0xFFFFE5B4`) |
| `0x0C801C` | command 2: overwrite the Z80 entry with the blob at `0xCC4B0` and start a stream | no static caller; also reachable as sound command `0xC7` |

`0x004284` runs `jsr 0xC8018` at instruction `0x0042D6` after the VDP work and
before `rte`. There is no other per-frame call. The public entries are just
`bra.w` slots: `0xC8014 -> 0xC979A`, `0xC8018 -> 0xC867E`, `0xC801C -> 0xC981C`.

Requests arrive through RAM, not through the entry addresses:

- **Command queue.** Four bytes at `0xFFE00A-0xFFE00D` (state `+0xA..+0xD`), and a
  byte at `0xFFE009` (state `+9`) that the frame handler dispatches directly. The
  game fills the queue from a ring: 8 bytes at `0xFFFFEA10-0xFFFFEA17`, a word
  count at `0xFFFFEA18`. `0x006474` enqueues one byte; `0x006490` dequeues up to
  one byte per call into the first free of `0xFFE00A..0xFFE00C` (slot `+0xD` is
  never filled by the game). The sound module drains the four slots at the start
  of every frame (`0xC8ECA`).
- **Direct command.** `0x00F9C0` writes `0xC5` to `0xFFE009` on one cutscene path;
  the drain at `0xC8ECA` also writes the queue byte there (instruction `0xC8EDA`) before calling `0xC8F1C`.
- **Control writes.** Game code writes state bytes directly: `0x00F9C0` (also
  `+0x42/+0x44/+0x46`, the global volume ramp), `0x012DBC` and `0x05869C`
  (`+0x3E` mode), `0x01ECCC` and `0x03A3E0` (`+0x3F` bend value), `0x056682`
  (`+0x41` region flag), `0x056D6A` (ramp again), `0x006350` (`0xFFEA18` count).

The user of a sound (level, cutscene, menu) is game code and is not enumerated
here; the queue bytes are ordinary command numbers from section 2.

### 1.3 The frame path

`0xC867E` is the real frame body:

1. `0xC8ECA` drains the four command slots (priority table `0xC85B2`), each byte
   into state `+9` and then `0xC8F1C`.
2. `0xC8F1C` with the direct state `+9` command (if any).
3. if state `+3` has bit 7 set, return: the module is paused.
4. `0xC9A00`: apply fade-in/fade-out volume steps (state `+0x28`).
5. `0xC9608`: tempo accumulator and the global volume ramp.
6. `0xC9474`: fade-out countdown and the per-frame fade-out step.
7. `0xC8816`: the channel ticks (section 1.4).
8. `0xC8E42`: global pitch bend (state `+0x2F/+0x3F`).
9. `0xC86EE`: apply the duration bias the tempo ramp accumulated in `+0x2C`.
10. if the byte at `0x00FFFFFF` (work RAM) is non-zero, one extra channel tick
    every sixth frame, tracked by state `+0x48` (`0..5`). This is a frame-rate
    compensation path; which region flag the game puts at `0x00FFFFFF` was not
    determined.

### 1.4 The channel tick

`0xC8816` walks 18 channel structures of `0x34` bytes from `0xFFE04A`, in six
groups, and calls one handler per active channel (bit 7 of the first byte):

| structs | handler | role |
|---|---|---|
| 0,1 | `0xC88AE` | PCM/DAC stream channel (Z80 mailbox) |
| 2..6 | `0xC8A00` | FM channel (5 music FM channels) |
| 7..9 | `0xC9A9C` | PSG channel (3 music PSG channels) |
| 10..12 | `0xC8A00` | FM sound-effect channels |
| 13..15 | `0xC9A9C` | PSG sound-effect channels (13 is spare) |
| 16,17 | by channel index sign | DAC/SFX channels (`0xC8A00` if `+1 >= 0`, else `0xC9A9C`) |

The music uses structs 0..9 (2 PCM + 5 FM + 3 PSG). Sound effects use 10..15 and
16..17; the spec value in an effect record selects the chip channel *and* the music
struct that must be marked suppressed (bit 2) while the effect plays.

Each handler decrements the duration counter at `+0xE`; while it is non-zero the
channel only does gate, pan-envelope and vibrato work. When it reaches zero the
handler reads the next sequence event, starts the note, reloads `+0xE` from `+0xF`
and writes the pitch key-on.

### 1.5 RAM state

Base `0xFFE000`. The init at `0xC9754` clears 0xF6 longs = 984 bytes
(`0xFFE000-0xFFE3D7`); the 18 channel structures end at `0xFFE3F1`, so the last
struct's tail is only cleared when an SFX allocates it.

Global fields (offsets from `0xFFE000`):

| off | size | meaning | proof |
|---|---|---|---|
| `+0` | 1 | current command priority | stored/restored around a drain, `0xC8ECA` |
| `+1` | 1 | tempo fraction accumulator | `0xC9608` adds `+2`, carry is the tick accelerator; `0xEA` sets both |
| `+2` | 1 | tempo byte (song header `+5`) | `0xC8FC4`, `0xC9608`; frame 300 RAM = song 34's `0x7E` |
| `+3` | 1 | pause flag (bit 7) | `0xC9512` sets, `0xC9552` clears, `0xC867E` tests |
| `+8` | 1 | mute/silence flag for the channel tick | `0xC8816` sets 0x80 and 0, `0xC9FE2` tests bit 7 |
| `+9` | 1 | direct command byte | `0xC8EDA` writes, `0xC8F1C` reads |
| `+0xA..+0xD` | 4 | command queue (only 0xA..0xC filled by the game) | `0xC8ECA`; `0x006490` writes 0xA..0xC |
| `+0xE` | 1 | channel-group selector during the tick (0, 0x40, 0x80) | `0xC8816`, `0xC8D56`, `0xC9E9E` |
| `+0xF` | 1 | channel-3 special-mode flag (0x80) | `0xCA15E` sets; `0xC8C78` tests |
| `+0x10..+0x17` | 8 | four words: channel-3 special-mode frequency offsets (bank 0) | `0xCA150` (command `0xFE`) |
| `+0x18..+0x1F` | 8 | the same four words for the other bank | `0xCA15C` selects this when `+0xE != 0` |
| `+0x20` | 4 | music instrument-table pointer (header word 0) | `0xC8FC4`; `0xC9E14`, `0xC9EB2`, `0xC9F24` |
| `+0x24` | 4 | alternate instrument-table pointer | written only by the `0x90/0x91` path (`0xC9284`), read when a channel pointer is negative |
| `+0x28` | 1 | fade mode: 0 idle, 1 fade in, 2 done, 0x80 fade out | `0xC9A00` |
| `+0x29` | 1 | FM fade volume step | `0xC9A12`; set by `0xFF03` |
| `+0x2A` | 1 | PSG fade volume step | `0xC9A3E`; set by `0xFF03` |
| `+0x2B` | 1 | written by sequence command `0xE2`, no reader found | `0xC9DAE` only |
| `+0x2C` | 1 | fade-out length countdown | `0xC9474` |
| `+0x2D` | 1 | fade-out step interval reload | `0xC9474` |
| `+0x2E` | 1 | fade-out step countdown | `0xC9474` |
| `+0x2F` | 1 | global bend enable | `0xC9D74` (`0xFF05`) |
| `+0x30` | 1 | priority snapshot during a drain | `0xC8ECA` |
| `+0x3E` | 1 | mode; 2 changes vibrato/detune and the pitch write | `0xC8B32`, `0xC8BB6`, `0xC8C7E`; game writes it |
| `+0x3F` | 1 | global bend value 0..0x7F | `0xC8E42`; game writes it |
| `+0x40` | 1 | bend-table index 0..11 | `0xC8B32`, `0xC8B54` |
| `+0x41` | 1 | region flag, saved across a stop | `0xC977C`; command `0xFF07`; game writes |
| `+0x42..+0x47` | 6 | global volume ramp: step, accumulator, limit, counter, target, active/loop | `0xC9608`; game writes 0x42/44/46 |
| `+0x48` | 1 | extra-tick counter 0..5 | `0xC86B8` |

Channel fields (offset from `0xFFE04A + 0x34*n`):

| off | size | meaning | proof |
|---|---|---|---|
| `+0` | 1 | flags: bit7 active, bit0 paused, bit1 key-off pending, bit2 suppressed (no chip writes), bit4 hold/sustain | `0xC8A00`, `0xC8B82`, `0xC9FE2`, `0xC9DFE` |
| `+1` | 1 | YM channel 0..6 (bit 2 = port 1) or PSG latch base 0x80/0xA0/0xC0/0xE0 | `0xC9980`, `0xC9922`, `0xC9B48` |
| `+2` | 1 | note-duration multiplier | `0xC8A98`; header `+4`, command `0xFA`, `0xFF02` |
| `+3` | 1 | pitch-envelope value multiplier | `0xC8CAC`/`0xC8CF4`; cleared on a note unless hold |
| `+4` | 4 | sequence pointer | every reader |
| `+8` | 1 | transpose (signed) | `0xC8A66`, `0xC9AFC`, `0xCA13A` |
| `+9` | 1 | volume/attenuation 0..0x7F (PSG 0..0x10) | `0xC9F24`, `0xC9BC4`, fade code |
| `+0xA` | 1 | pitch-envelope active (bit7) + table index (bits 0..6) | `0xC8CAC`, `0xC9FD0` |
| `+0xB` | 1 | instrument number, or PSG vibrato/pitch table index | `0xC9E8E`, `0xC9B72` |
| `+0xC` | 1 | PSG pitch-envelope step index | `0xC9B94`, `0xC9C06` |
| `+0xD` | 1 | subroutine stack pointer, initialised to 0x34 (top of the struct) | `0xC9E0C`/`0xCA10C`; grows down 4 per call |
| `+0xE` | 1 | duration countdown | all channel ticks |
| `+0xF` | 1 | duration reload (last explicit duration) | `0xC8A98`, `0xC8AB8` |
| `+0x10` | 2 | current pitch word (FM fnum/block, PSG divider) | `0xC8A92`, `0xC9B0A` |
| `+0x12` | 1 | gate countdown | `0xC8B82` |
| `+0x13` | 1 | gate reload | `0xC8B16`, `0xC9E04` |
| `+0x14` | 4 | vibrato data pointer (inside the sequence) | `0xC9FAC`, `0xC8BBC` |
| `+0x18` | 1 | vibrato delay counter | `0xC8BC0` |
| `+0x19` | 1 | vibrato speed counter | `0xC8BCC` |
| `+0x1A` | 1 | vibrato delta (signed) | `0xC8C10` |
| `+0x1B` | 1 | vibrato step counter | `0xC8BE4` |
| `+0x1C` | 2 | vibrato accumulator | `0xC8C42` |
| `+0x1E` | 1 | detune (signed) | `0xC8D02`; command `0xE1` |
| `+0x1F` | 1 | pan-envelope type 0..3 | `0xC8D94`, `0xC8DAE`; command `0xE4` |
| `+0x20` | 1 / 4 | pan-envelope table index 1..3 on music channels; SFX instrument-table pointer (long) on SFX channels | `0xC8CBE`, `0xC8DFC`; `0xC9204` |
| `+0x21` | 1 | pan-envelope position | `0xC8DE0` |
| `+0x22` | 1 | pan-envelope end position | `0xC8DDC` |
| `+0x23` | 1 | pan-envelope speed reload for `+0x24` | `0xC8DD6`, set by `0xE4` |
| `+0x24` | 1 | pan-envelope speed countdown | `0xC8E18` |
| `+0x25` | 1 | instrument's 0xB0 byte, or PSG noise control byte | `0xC9EC6`, `0xCA0B0` |
| `+0x26` | 1 | pitch-envelope step index | `0xC8CC6` |
| `+0x27` | 1 | pan/AMS/PMS shadow written to 0xB4 | `0xC9DA0`, `0xC9062` |
| `+0x28..+0x2B` | 4 | loop counters for command `0xF7` | `0xCA0E4` |
| `+0x2D` | 1 | gate shortening (staccato) | `0xC8B22`, `0xFF06` |
| `+0x2E` | 1 | hold-this-note flag | `0xC8AB8`, `0xC8B8E` |

The channel struct is 0x34 bytes; `+0x2F`..`+0x33` are unused.

### 1.6 Functions

The analysis lists 112 function entries. 50 are ordinary routines (reached by
call, branch or tail call); 62 are labels that exist only as jump-table targets.
Both are tabled below. Sizes are the analysis's instruction bytes for that entry
(shared tails counted per entry). "Rank" is the longest call depth to a leaf, so
reading in rank order is leaf-to-root order. The suggested names are for the
decompilation; evidence is the role text.

#### Ordinary routines (50), leaf to root

| rank | address | size | suggested name | role |
|---|---|---|---|---|
| 0 | `0x0C86EE` | 50 | `sound_apply_duration_bias` | shorten each active channel's duration by its `+0x2C` bias and clear the bias |
| 0 | `0x0C8A98` | 24 | `sound_set_note_duration` | duration = byte x channel multiplier (8-bit wrap; 0 means 256) |
| 0 | `0x0C8B16` | 28 | `sound_apply_gate` | set gate countdown/reload from the note duration and staccato |
| 0 | `0x0C8B32` | 68 | `sound_fm_transpose_bias` | in mode 2, rotate the 12-byte detune table into a channel's pitch |
| 0 | `0x0C8BB6` | 154 | `sound_vibrato` | vibrato delay/speed/step/accumulator; returns the pitch delta |
| 0 | `0x0C8CAC` | 158 | `sound_fm_compute_pitch` | pitch envelope + transpose x multiplier + detune + vibrato |
| 0 | `0x0C9608` | 134 | `sound_tempo_accumulator` | add tempo, accelerate channel counters, run the global volume ramp |
| 0 | `0x0C993E` | 14 | `sound_key_off` | key off the channel unless it is suppressed or already off |
| 0 | `0x0C994A` | 10 | `sound_key_off_channel` | key off unconditionally (register 0x28 = 0xF0|channel) |
| 0 | `0x0C9980` | 22 | `sound_write_channel_reg` | add the channel's register offset and pick port 0 or port 1 |
| 0 | `0x0C998C` | 28 | `sound_ym_write_port0` | busy-wait, write address then data to `0xA04000/1` |
| 0 | `0x0C99B2` | 30 | `sound_ym_write_port1` | busy-wait, write address then data to `0xA04002/3` |
| 0 | `0x0C99D0` | 48 | `sound_z80_bus` | request the Z80 bus and wait for the driver's idle byte at `0xA01FFF` |
| 0 | `0x0C9B72` | 118 | `sound_psg_pitch_envelope` | PSG pitch/vibrato table step |
| 0 | `0x0C9BC4` | 48 | `sound_psg_write_volume` | write a PSG attenuation byte |
| 0 | `0x0C9C16` | 8 | `sound_psg_silence` | silence the channel unless suppressed |
| 0 | `0x0C9C1C` | 16 | `sound_psg_silence_channel` | write the PSG latch with maximum attenuation |
| 0 | `0x0C9C2C` | 24 | `sound_psg_all_off` | write attenuation 0xF to all four PSG registers |
| 1 | `0x0C8A60` | 64 | `sound_note_to_fnum` | note byte -> semitone/octave -> 12-entry FNUM table -> `+0x10` |
| 1 | `0x0C8AB8` | 94 | `sound_note_start` | store the sequence pointer, reload duration, reset envelopes |
| 1 | `0x0C8B82` | 52 | `sound_gate_countdown` | when the gate expires, key off (and skip the rest of the tick) |
| 1 | `0x0C8C50` | 146 | `sound_fm_write_pitch` | compute the fnum and write 0xA4/0xA0 (or 8 registers for ch3 mode) |
| 1 | `0x0C8E42` | 72 | `sound_write_bend` | write the global bend to port-B frequencies on all channels |
| 1 | `0x0C968E` | 52 | `sound_mute_operators` | write 0x7F TL and 0x1F SL/RR to the four operators |
| 1 | `0x0C96C2` | 64 | `sound_silence_channels` | key off all six YM channels and 0x2B = 0 |
| 1 | `0x0C9702` | 82 | `sound_stop_streams` | write 0x80 and zeros to both mailbox slots |
| 1 | `0x0C9956` | 24 | `sound_write_reg` | write a register with the channel's port selection |
| 1 | `0x0C996E` | 18 | `sound_write_reg0` | write a register on port 0 |
| 1 | `0x0C9B26` | 70 | `sound_psg_write_pitch` | compute and write a PSG divider |
| 1 | `0x0C9EB2` | 106 | `sound_load_instrument` | load a 25-byte voice into the YM operator registers |
| 1 | `0x0C9F24` | 112 | `sound_write_volume` | add channel volume to the carrier TLs and write 0x40/0x44/0x48/0x4C |
| 2 | `0x0C8014` | 174 | `sound_command0` | command 0: upload the Z80 image, init the YM, clear state |
| 2 | `0x0C9310` | 152 | `sound_stop_music_channels` | key off and clear the music/SFX channel groups |
| 2 | `0x0C93A8` | 106 | `sound_stop_dac_channels` | stop the two DAC/SFX channel groups |
| 2 | `0x0C9474` | 198 | `sound_fade_countdown` | count down and fade channels out, or stop the system |
| 2 | `0x0C977C` | 30 | `sound_stop_keep_priority` | clear state while preserving the queue priority |
| 2 | `0x0C9A00` | 132 | `sound_fade_tick` | apply the fade mode to FM and PSG volume |
| 2 | `0x0C9AF6` | 48 | `sound_psg_note` | PSG note -> divider table index and `+0x10` |
| 3 | `0x0C8D94` | 18 | `sound_pan_envelope_start` | dispatch on the pan-envelope type at note start |
| 3 | `0x0C8DAE` | 18 | `sound_pan_envelope_step` | dispatch on the pan-envelope type each tick |
| 4 | `0x0C8F1C` | 1336 | `sound_command` | global command dispatcher (songs, SFX, PCM, control, reinit) |
| 4 | `0x0C9CD0` | 10 | `channel_command` | `0xE0..0xFF` dispatcher (32 entries) |
| 5 | `0x0C88AE` | 338 | `sound_pcm_channel_tick` | PCM channel: sequence, sample table, Z80 mailbox |
| 5 | `0x0C8A2A` | 54 | `sound_fm_read_sequence` | FM channel: read events at duration expiry |
| 5 | `0x0C8ECA` | 82 | `sound_drain_commands` | drain the four queue bytes through the priority table |
| 5 | `0x0C9AC2` | 52 | `sound_psg_read_sequence` | PSG channel: read events at duration expiry |
| 6 | `0x0C8A00` | 212 | `sound_fm_channel_tick` | FM channel per-frame tick |
| 6 | `0x0C9A9C` | 210 | `sound_psg_channel_tick` | PSG channel per-frame tick |
| 7 | `0x0C8816` | 152 | `sound_tick_channels` | walk the 18 channel structures |
| 8 | `0x0C8018` | 116 | `sound_command1` | command 1 / frame body |

The other 62 analysis entries are the jump-table labels in the next four tables.
Fragments that should be split out when decompiling: `0xC979A`/`0xC9754` (the
tail of `0xC8014`), `0xC981C` (the tail of the `0xC7` control body `0xC8FB0`),
`0xC8FC4` (the song-start branch of `0xC8F1C`) and `0xC9922` (the key-on writer
inside `0xC8A00`). `0xC8D4E` (the 8-register channel-3 write) is a branch target
inside `0xC8C50`; `0xC8DD2` and `0xC8DC8` are the two shared pan-envelope tails.

#### Jump-table handler labels (62)

Pan-envelope type tables at `0xC8DA6` (dispatcher `0xC8D94`) and `0xC8DC0`
(dispatcher `0xC8DAE`); each entry is the first word of a short stub.

| label | size | type | body | role |
|---|---|---|---|---|
| `0xC8DA6` | 2 | 0 | — | `rts` |
| `0xC8DA8` | 92 | 1 | `0xC8DD2` | step, free running |
| `0xC8DAA` | 102 | 2 | `0xC8DC8` | one-shot with reload |
| `0xC8DAC` | 102 | 3 | `0xC8DC8` | loop with reload |
| `0xC8DC0` | 2 | 0 | — | `rts` |
| `0xC8DC2` | 2 | 1 | — | `rts` |
| `0xC8DC4` | 92 | 2 | `0xC8DD2` | step |
| `0xC8DC6` | 92 | 3 | `0xC8DD2` | step |

Global control commands, table at `0xC8F94` (index `command - 0xC0`, 4 bytes each):

| label | cmd | size | body | role |
|---|---|---|---|---|
| `0xC8F94` | `0xC0` | 56 | `0xC9418` | fade out then stop |
| `0xC8F98` | `0xC1` | 4 | `0xC9310` | stop music channels |
| `0xC8F9C` | `0xC2` | 4 | `0xC93A8` | stop the DAC/SFX channels |
| `0xC8FA0` | `0xC3` | 44 | `0xC9754` | hard stop and reinit |
| `0xC8FA4` | `0xC4` | 68 | `0xC9512` | pause |
| `0xC8FA8` | `0xC5` | 136 | `0xC9552` | resume |
| `0xC8FAC` | `0xC6` | 136 | `0xC9552` | resume (alias) |
| `0xC8FB0` | `0xC7` | 266 | `0xC981C` | load Z80 bank-B blob and start a stream |
| `0xC8FB4` | `0xC8` | 28 | `0xC95D6` | mute the special SFX group |
| `0xC8FB8` | `0xC9` | 30 | `0xC95EE` | unmute it |
| `0xC8FBC` | `0xCA` | 62 | `0xC9412` | fade out, keep the system alive |
| `0xC8FC0` | `0xCB` | 44 | `0xC944C` | short fade out |
| (code) | `0xCC` | — | `0xC8FC4` | accidentally aliases song start with an out-of-range index; see 7 |

Channel commands, table at `0xC9CDA` (index `command - 0xE0`, 4 bytes each):

| label | cmd | size | body | role |
|---|---|---|---|---|
| `0xC9CDA` | `0xE0` | 36 | `0xC9D88` | pan / AMS / PMS (0xB4) |
| `0xC9CDE` | `0xE1` | 10 | `0xC9DA8` | detune |
| `0xC9CE2` | `0xE2` | 10 | `0xC9DAE` | state `+0x2B` |
| `0xC9CE6` | `0xE3` | 212 | `0xC9DB4` | mute and stop |
| `0xC9CEA` | `0xE4` | 44 | `0xC9DBC` | pan-envelope parameters |
| `0xC9CEE` | `0xE5` | 30 | `0xC9DE4` | volume slide |
| `0xC9CF2` | `0xE6` | 14 | `0xC9DF4` | volume + TL |
| `0xC9CF6` | `0xE7` | 10 | `0xC9DFE` | hold |
| `0xC9CFA` | `0xE8` | 20 | `0xC9E04` | gate |
| `0xC9CFE` | `0xE9` | 82 | `0xC9E14` | AM/DR + LFO + pan |
| `0xC9D02` | `0xEA` | 14 | `0xC9E66` | tempo |
| `0xC9D06` | `0xEB` | 10 | `0xC9E70` | queue a command byte |
| `0xC9D0A` | `0xEC` | 12 | `0xC9E76` | volume delta |
| `0xC9D0E` | `0xED` | 12 | `0xC9E7E` | YM register write |
| `0xC9D12` | `0xEE` | 12 | `0xC9E86` | YM register write port 0 |
| `0xC9D16` | `0xEF` | 42 | `0xC9E8E` | instrument select |
| `0xC9D1A` | `0xF0` | 40 | `0xC9FAC` | vibrato |
| `0xC9D1E` | `0xF1` | 28 | `0xC9FD0` | pitch-envelope index |
| `0xC9D22` | `0xF2` | 204 | `0xC9FE2` | stop channel |
| `0xC9D26` | `0xF3` | 30 | `0xCA0AA` | PSG noise |
| `0xC9D2A` | `0xF4` | 10 | `0xCA0C4` | pitch-envelope index |
| `0xC9D2E` | `0xF5` | 10 | `0xCA0CA` | PSG pitch/vibrato table |
| `0xC9D32` | `0xF6` | 14 | `0xCA0D0` | relative jump |
| `0xC9D36` | `0xF7` | 64 | `0xCA0DA` | counted jump |
| `0xC9D3A` | `0xF8` | 32 | `0xCA10C` | call |
| `0xC9D3E` | `0xF9` | 24 | `0xCA11E` | return |
| `0xC9D42` | `0xFA` | 10 | `0xCA132` | duration multiplier |
| `0xC9D46` | `0xFB` | 12 | `0xCA138` | transpose delta |
| `0xC9D4A` | `0xFC` | 12 | `0xCA140` | pitch envelope on |
| `0xC9D4E` | `0xFD` | 12 | `0xCA148` | pitch envelope off |
| `0xC9D52` | `0xFE` | 50 | `0xCA150` | channel-3 frequency offsets |
| `0xC9D56` | `0xFF` | 10 | `0xC9D56` | subcommand dispatcher |

`0xFF` subcommands, table at `0xC9D60` (index byte, 4 bytes each):

| label | sub | size | body | role |
|---|---|---|---|---|
| `0xC9D60` | `0x00` | 32 | `0xCA186` | write SSG-EG/AR pairs (0x90/0x50/0x98/0x58/0x94/0x54/0x9C/0x5C) |
| `0xC9D64` | `0x01` | 188 | `0xCA1AA` | pause/resume every channel |
| `0xC9D68` | `0x02` | 26 | `0xCA262` | duration multiplier on all 10 music channels |
| `0xC9D6C` | `0x03` | 30 | `0xCA278` | fade-out steps |
| `0xC9D70` | `0x04` | 12 | `0xCA292` | fade in |
| `0xC9D74` | `0x05` | 10 | `0xCA29A` | global bend table |
| `0xC9D78` | `0x06` | 22 | `0xCA2A0` | staccato |
| `0xC9D7C` | `0x07` | 30 | `0xCA2B2` | conditional relative jump on state `+0x41` |
| `0xC9D80` | `0x08` | 28 | `0xCA2C2` | conditional tempo on the work-RAM flag |
| `0xC9D84` | `0x09` | 32 | `0xCA2DA` | conditional duration |

## 2. The music and effect data format

### 2.1 Song table and headers

`0xC852A` holds 34 32-bit pointers to song headers, indexed by `song - 1`.

Song header (all offsets relative to the header address):

| off | size | meaning |
|---|---|---|
| `+0` | 2 | instrument-table offset (the table address is `header + this`) |
| `+2` | 1 | group A channel count: 7 in all 34 songs (2 PCM + 5 FM) |
| `+3` | 1 | group B channel count: 3 in all 34 songs (3 PSG) |
| `+4` | 1 | note-duration multiplier (1 in all 34 songs) |
| `+5` | 1 | tempo byte, added to the fraction each frame |
| `+6` | 4 × countA | group A records: `pointer offset` (2), `transpose` (1, signed), `initial volume` (1) |
| ... | 6 × countB | group B records: `pointer offset` (2), `transpose` (1), `initial volume` (1), then two bytes |

The two extra bytes of a group B record land at channel `+0xA` and `+0xB`:
pitch-envelope index and PSG pitch/vibrato table index. Channel pointers are
relative to the header, not to the sequence data; a channel stream may sit before
or after the instrument table.

The driver's own channel-spec tables are `0xC916A` (7 group A specs: two PCM
markers 0x10/0x11, then YM channels 0,1,2,4,5) and `0xC9172` (3 PSG latch bases
0x80/0xA0/0xC0). The 0x34-byte structs are allocated in that order.

### 2.2 Channel sequence format

The stream is a byte stream read by `0xC8A2A` (FM), `0xC9AC2` (PSG) and
`0xC88AE` (PCM). It is not a fixed-record format.

- **`0x00..0x7F` — duration only.** Reload the duration without retriggering.
- **`0x80` — rest.** Key off, zero the pitch, then take a duration byte.
- **`0x81..0xFF` — note.** Note number `n = byte & 0x7F`; FM splits
  `(n + transpose) & 0x7F` into octave = `/12` and semitone = `%12` and reads a 12-entry FNUM table at `0xC9A84`; the block is the
  octave (3 bits). PSG uses `(n - 1 + transpose) & 0x7F` directly as an index into
  the 69-entry divider table at `0xC9C44`. PCM channels use `n` as an index into
  the 46-entry sample table at `0xC83E2`.
- **Duration bytes** are `0x00..0x7F` after a note or rest. If the next byte has
  bit 7 set, no duration is stored and the channel reuses the previous `+0xF`.
  A stored duration is `byte × multiplier` mod 256; a result of 0 behaves as 256
  because `+0xE` is decremented as a byte and only stops at zero after wrapping.

**Commands `0xE0..0xFF`** run before the next note and consume no duration; any
number may appear in a row.

| cmd | params | meaning |
|---|---|---|
| `0xE0` | 1 | pan / AMS / PMS: `0x27 = param | (0x27 & 0x37)`, then register 0xB4 (FM only; a PSG channel consumes the byte and ignores it) |
| `0xE1` | 1 | detune, signed byte into channel `+0x1E` |
| `0xE2` | 1 | state `+0x2B = param`; no reader found in this module |
| `0xE3` | 0 | mute and stop: 0x7F TL + 0x1F SL/RR on four operators, then the `0xF2` stop path |
| `0xE4` | 1 or 5 | pan envelope. First byte = type; if non-zero: table index 1..3, start position, end position, speed |
| `0xE5` | 2 | volume delta: PSG adds param 1 and ignores param 2; FM adds param 2 and ignores param 1 |
| `0xE6` | 1 | volume delta and refresh the carrier TLs |
| `0xE7` | 0 | hold: set flags bit 4, keep envelope/vibrato/pitch state across the next note |
| `0xE8` | 1 | gate time: `+0x12 = +0x13 = param`, staccato cleared |
| `0xE9` | 2 | AM/DR from voice 0 (bit 7 of the first param forces the AM bit), register 0x22 = param 1, 0xB4 = param 2 |
| `0xEA` | 2 | tempo change: state `+2 = param 1`, state `+1 = param 2` |
| `0xEB` | 1 | queue a global command byte (all observed uses are direct PCM sample commands 0x96..0xB5) |
| `0xEC` | 1 | volume delta without a TL refresh |
| `0xED` | 2 | YM register write: register, value (port from the channel index) |
| `0xEE` | 2 | YM register write on port 0 |
| `0xEF` | 1 | instrument: `+0xB = param` and load it into the YM |
| `0xF0` | 4 | vibrato: delay, speed, delta (signed), depth (stored as depth/2) |
| `0xF1` | 2 | pitch-envelope index: PSG uses the first byte, FM the second |
| `0xF2` | 0 | stop the channel: clear active, key off or PSG silence, mute |
| `0xF3` | 1 | PSG noise: `+1 = 0xE0`, `+0x25 = param`, write the noise latch if not suppressed |
| `0xF4` | 1 | pitch-envelope index byte `+0xA` |
| `0xF5` | 1 | PSG pitch/vibrato table index `+0xB` |
| `0xF6` | 2 | signed 16-bit relative jump |
| `0xF7` | 4 | counted jump: counter slot 0..3, count, signed 16-bit displacement |
| `0xF8` | 2 | relative call (pushes the return address on the channel stack) |
| `0xF9` | 0 | return from a `0xF8` call |
| `0xFA` | 1 | note-duration multiplier `+2` |
| `0xFB` | 1 | transpose delta |
| `0xFC` | 0 | pitch envelope on (bit 7 of `+0xA`) |
| `0xFD` | 0 | pitch envelope off |
| `0xFE` | 4 | channel-3 special mode: four 1-byte indices into the word table at `0xCA17E`, stored at state `+0x10..+0x17` (or `+0x18..+0x1F`), then register 0x27 = 0x40 |
| `0xFF` | 1+ | subcommand, below |

`0xFF` subcommands:

| sub | params | meaning |
|---|---|---|
| `0x00` | 4 | TL/AR/SSG-EG override: the four params go to 0x90/0x50, 0x98/0x58, 0x94/0x54, 0x9C/0x5C, with 0x1F as the second byte |
| `0x01` | 1 | 0 = resume all, non-zero = pause all (bit 0/7 of every channel) |
| `0x02` | 1 | duration multiplier on the 10 music channels |
| `0x03` | 2 | fade out: FM volume step, PSG volume step |
| `0x04` | 0 | fade in |
| `0x05` | 1 | global bend table index 0..11, enable state `+0x2F` |
| `0x06` | 1 | staccato: gate shortening `+0x2D` |
| `0x07` | 2 | signed 16-bit jump taken when state `+0x41` is non-zero, otherwise the two bytes are skipped |
| `0x08` | 1 | tempo set when the byte at `0x00FFFFFF` is non-zero |
| `0x09` | 1 | duration set when that byte is non-zero |

**Control commands** `0xC0..0xCC` are not channel commands; they are global
commands handled by the same dispatcher. They are listed in table 1.6 (control
table). `0xC0` fade-out, `0xC1` stop music, `0xC2` stop DAC, `0xC3` hard stop,
`0xC4` pause, `0xC5`/`0xC6` resume, `0xC7` load Z80 bank B, `0xC8`/`0xC9` mute /
unmute the special SFX group, `0xCA` fade out keeping the system, `0xCB` short
fade out. `0xCC` is an alias of song start with an invalid index; see 7.

### 2.3 Tempo and duration model

Every frame `0xC9608` does `fraction += tempo` on state `+1`; a carry is the
"accelerated tick": it adds 1 to each of the 10 active music channels' `+0xE` (cancelling one
of the frame's decrements) and later the volume ramp uses the same carry. A note with
stored duration D therefore lasts about `D × 256/(256+tempo)` frames. The tempo
is an accelerator, not a BPM: higher tempo means shorter notes. All 34 songs use
a duration multiplier of 1 and tempos from 0x00 to 0x9B.

### 2.4 Instrument (voice) format

The header's word 0 points at a table of 25-byte voices. Instrument number `n`
(1-based from command `0xEF`) is at `table + 25*(n-1)`:

| off | size | YM register | meaning |
|---|---|---|---|
| `+0` | 1 | 0xB0 | feedback / algorithm |
| `+1..+4` | 4 | 0x30, 0x38, 0x34, 0x3C | DT / MUL for OP1, OP3, OP2, OP4 |
| `+5..+8` | 4 | 0x50, 0x58, 0x54, 0x5C | KS / AR |
| `+9..+12` | 4 | 0x60, 0x68, 0x64, 0x6C | AM / DR |
| `+13..+16` | 4 | 0x70, 0x78, 0x74, 0x7C | SR |
| `+17..+20` | 4 | 0x80, 0x88, 0x84, 0x8C | SL / RR |
| `+21..+24` | 4 | 0x40, 0x48, 0x44, 0x4C | TL |

The register order is OP1, OP3, OP2, OP4, which matches
`docs/hw/ym2612_spec.md` §1.3. `0xC9F94` is the 20-byte register list, `0xC9FA8`
the four TL registers.

TL is 7 bits; the data sets bit 7 in some TL bytes, and the driver does not mask
it. The chip ignores bit 7 of 0x40-0x4F, so those bytes are just loud (TL 0..0x7F).
The driver selects which TLs receive the channel volume with the 8-entry mask
table at `0xC9F1C`, indexed by `instrument & 7`. In words, with operators in the
driver's iteration order OP1, OP3, OP2, OP4: instruments 0..3 add volume to OP4
only, instrument 4 to OP3 and OP4, instruments 5 and 6 to OP3, OP2 and OP4, and
instrument 7 to all four.

The driver does **not** write 0x90-0x9F while loading a voice. SSG-EG is only
written by `0xFF 0x00`, which no song or effect uses (section 5).

### 2.5 PCM notes, command samples and sample descriptors

Two four-byte tables select a stream for the Z80:

**Music PCM notes** (`0xC83E2`, 46 records), indexed by the note byte `& 0x7F`
(1-based). Record: `descriptor or Z80 mode` (1), `priority` (1), `1` (1),
`0` (1). A record byte `0x81..0x84` is not a descriptor: it is passed to the Z80 as
the command byte in mailbox offset 1 and the pointer/length fields are zeroed.
Records 1..4 are those modes; record 5 is descriptor 1, so note `0x85` starts the
first real sample while notes `0x81..0x84` select the four modes. A byte
1..0x3B is a 1-based index into the 59-entry sample descriptor table; the music
table uses 1..0x33 and the direct table 3..0x3B. The two music PCM
channels (structs 0 and 1) use the record's priority; channel 0 writes mailbox
slot B (`0x1FF4`), channel 1 slot A (`0x1FEA`).

**Direct sample commands** (`0xC849A`, 36 records) for global commands
`0x92..0xB5`: same four-byte record, but there is no channel sequence: the record
is used immediately and always writes slot A. `0x96..0xB5` are the values that
music sequences actually queue through command `0xEB`.

Record priority values are 0x10, 0x30, 0x40 and 0x50. A slot is only replaced
when the new priority is greater than or equal to the byte currently in slot
offset 0.

**Sample descriptors** (`0xCC100`, 59 × 16 bytes): 32-bit ROM address, 32-bit
length, then 8 zero bytes. Total 248682 bytes at `0xDDB7A..0x11A6E4`.

The 68000 converts a descriptor to the Z80 mailbox:

```
bank       = ((address >> 15) | 0x80) & 0xFF
pointer    = 0x8000 | (address & 0x7FFF)          ; bit 15 set = windowed
first      = min(length, 0x10000 - pointer)        ; bytes to the bank edge
remaining  = length - first                        ; 24-bit tail
```

The Z80 maps the pointer at `0x8000-0xFFFF`, writes the bank byte to `0x6000`,
and steps one bank (`+0x80` on the bank byte, `-0x8000` on the pointer) when the
window underflows.

### 2.6 Sound-effect table and records

`0xCA2F6` holds 121 32-bit pointers to effect records, reached by command bytes
`0x20..0x8F`, `0xCD..0xDF` and `0xE0..0xE8`:
`0x20..0x8F` → indices 0..0x6F, `0xCD..0xDF` → 0x5D..0x6F (aliases of
0x7D..0x8F), `0xE0..0xE8` → 0x70..0x78. The table has exactly 0x79 entries.
`0x90`/`0x91` take a separate, apparently broken path; `0x92..0xBF` are the
direct sample commands.

Record:

| off | size | meaning |
|---|---|---|
| `+0` | 2 | instrument-table offset (`record + this`) |
| `+2` | 1 | duration multiplier |
| `+3` | 1 | channel count (1..3 in this ROM: 100×1, 18×2, 3×3) |
| `+4` | 6 × count | per channel: flags (1), channel spec (1), sequence offset (2), transpose (1), volume (1) |

The sequence offset is relative to the record. Flags bit 7 makes the channel
active. Channel spec is the YM channel number (2, 4, 5 are used: YM2, YM4, YM5)
or a PSG latch base (0xA0, 0xC0 are used: PSG1, PSG2; 0xE0 = noise is encodable
but unused in the records). A spec selects two channel structs through the
16-bit tables at `0xC924E` (the music struct to mark suppressed) and `0xC925E`
(the SFX struct to use): spec 2→music 4 / SFX 10, 4→5 / 11, 5→6 / 12, 0xA0→8 /
14, 0xC0→9 / 15.

The effect's instrument table is a normal 25-byte voice table at `record + word0`.
The sequence uses the same command set as songs, with the channel's `+0x20`
holding the effect's own table.

### 2.7 Extents and parser rules

- Songs: 34 headers at `0xCDBF4..0xDDA1E`; sequence and instrument data up to
  `0xDDB47`; samples start at `0xDDB7A`.
- Effects: 121 records at `0xCA4DA..0xCC0xx`; the largest record header ends at
  `0xCC036`, and the sequences stay before `0xCC100`.
- To walk a channel: follow `+4` from the header/record, dispatch on the byte
  classes above, follow `0xF6/F7/F8/F9` with a 4-slot counter array and a
  channel stack, and stop at `0xF2`, a repeated `(pc, counters, stack)`, or a
  limit. That is exactly what `tools/sound/sound_data.py` does; it meets no
  unknown command in this ROM.
- A parser must not "skip" a byte it does not know. `0xFF` subcommands 0x0A..0xFF
  and any `0xE0..0xFF` byte outside the tables are errors with the byte's address.

## 3. Tool and check

`tools/sound/sound_data.py` is the reader (standard library only, no interpreter
loop over ROM at run time; it walks data structures, not code). It exposes songs,
effects, PCM note/command tables, sample descriptors and the priority table.

`python3 tools/sound/list_songs.py --rom rom/ristar.md` prints one block per song
(index, header address, tempo, multiplier, channel count, max ticks, instruments)
and one line per channel (kind, spec, sequence address, ticks, commands, notes,
rests, instruments, sample numbers, end reason), then the same for effects,
then `UNKNOWN:` lines and a final `SUMMARY: songs=34 effects=121
unknown_commands=0`. `--tables` also prints the PCM note/command/sample tables.
The walk of one full cycle of every channel finds 37681 FM/PSG note events, 11855 rests,
7648 duration-only events and no unknown commands. A cycle ends when the exact
channel state (program counter, four loop counters and call stack) repeats; every
channel terminates that way or at a stop command.

`./dev check-sound-tools` runs the unit tests in `tests/sound_tools/` (synthetic
ROMs: header/channel parsing, duration and multiplier rules, omitted durations,
calls, counted loops, region jump, every command parameter, unknown reporting,
effect records, PCM tables, sample mailbox fields, the real ROM) and then the
CLI. Its last line is:

```
PASS: check-sound-tools songs=34 effects=121 unknown_commands=0
```

`mk/sound_tools.mk` also has `sound-list`, which writes the full listing to
`build/sound/list_songs.txt`.

## 4. The interface to the Z80 driver

The Z80 program is the PCM/DAC player documented in `docs/notes/z80_driver.md`;
the 68000 never sequences music on the Z80. The 68000-side interface is:

### 4.1 Bus and reset

| address | written by | meaning |
|---|---|---|
| `0xA11100` | `0xC99D0`, `0xC979A`, `0xC981C` | `0x0100` = request the Z80 bus, `0` = release; bit 0 reads 1 while the request is pending |
| `0xA11200` | `0xC979A`, `0xC981C` | Z80 reset: `0` asserts reset, `0x100` releases it |
| `0x0063D2` / `0x0063F8` | boot helpers | request/release the bus |
| `0x006402` | boot | reset pulse |

`0xC99D0` is the only bus gate used during play: request, poll bit 0, then poll
`0xA01FFF` (the driver's busy byte) up to forever, releasing and retrying while it
is non-zero. Every register and mailbox write goes through it.

### 4.2 Z80 RAM writes

| range | writer | meaning |
|---|---|---|
| `0xA00000..0xA002DB` | `0xC979A` (732 bytes from `0xCC599`) | Z80 code |
| `0xA002DC..0xA0165A` | `0xC979A` (4991 bytes from `0xCC875`) | Z80 data |
| `0xA00000..0xA000E8` | `0xC981C` (233 bytes from `0xCC4B0`) | alternate entry blob, command 2 |
| `0xA01FEA..0xA01FF3` | `0xC88AE`, `0xC8720` | mailbox slot A |
| `0xA01FF4..0xA01FFD` | `0xC88AE`, `0xC981C` | mailbox slot B |
| `0xA01FFE` | `0xC88AE`, `0xC8720`, `0xC9702`, `0xC981C` | kick byte `0x80`, written before a record |
| `0xA01FFF` | Z80 only | driver busy byte, polled by `0xC99D0` |

The upload is byte-for-byte with read-back verification only in the boot loader at
`0x00641A`; the sound module's own copy at `0xC979A` is a plain `move.b` loop with
the Z80 held in reset.

### 4.2.1 Exact instruction addresses

Bus/reset accesses in the module (all writes are `move.w` to the 16-bit port):

| instruction | value | port |
|---|---|---|
| `0xC979A` | 0x0100 | `0xA11200` reset assert (driver upload) |
| `0xC97A6` | 0x0100 | `0xA11100` bus request |
| `0xC97AE` | read | `0xA11100` bit 0 poll |
| `0xC97E4` | 0 | `0xA11200` reset release |
| `0xC9808` | 0x0100 | `0xA11200` reset release |
| `0xC9810` | 0 | `0xA11100` bus release |
| `0xC981C` | 0x0100 | `0xA11200` reset assert (command 2) |
| `0xC9828` | 0x0100 | `0xA11100` bus request |
| `0xC9830` | read | `0xA11100` bit 0 poll |
| `0xC98EC` | 0 | `0xA11200` reset release |
| `0xC9910` | 0x0100 | `0xA11200` reset release |
| `0xC9918` | 0 | `0xA11100` bus release |
| `0xC99D0` | 0x0100 | `0xA11100` bus request (every YM/mailbox access) |
| `0xC99D8` | read | `0xA11100` bit 0 poll |
| `0xC99E2` | read | `0xA01FFF` driver busy byte |
| `0xC99EA` | 0 | `0xA11100` release while retrying |

Release writes in the write helpers: `0xC880C`, `0xC89F6`, `0xC8CA2`,
`0xC8D82`, `0xC8E80`, `0xC90A8`, `0xC9546`, `0xC95CC`, `0xC96B8`, `0xC96F8`,
`0xC9964`, `0xC9976`, `0xC9F12`, `0xC9F8A` (all `move.w #0,0xA11100`).

Mailbox writes, in the order the 68000 executes them:

| sender | kick | +1 | +0 | +2 | +4 | +3 | +6 | +5 | +9 | +8 | +7 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `0xC88AE` (PCM channel, slot A/B) | `0xC89B8` | `0xC89BE` | `0xC89C2` | `0xC89C6` | `0xC89CC` | `0xC89D2` | `0xC89D8` | `0xC89DE` | `0xC89E4` | `0xC89EA` | `0xC89F0` |
| `0xC8720` (direct sample, slot A) | `0xC87CE` | `0xC87D4` | `0xC87D8` | `0xC87DC` | `0xC87E2` | `0xC87E8` | `0xC87EE` | `0xC87F4` | `0xC87FA` | `0xC8800` | `0xC8806` |
| `0xC981C` (bank B, slot B) | `0xC98AE` | `0xC98B6` | | `0xC98BC` | `0xC98C2` | `0xC98C8` | `0xC98CE` | `0xC98D4` | `0xC98DA` | `0xC98E0` | `0xC98E6` |

`0xC9702` is the stop sender: kick at `0xC9706`, then slot B's +1/+0/+6/+5 at
`0xC9714`/`0xC971A`/`0xC9720`/`0xC9726`, then slot A's at
`0xC9732`/`0xC9738`/`0xC973E`/`0xC9744`. It writes only priority 0 and length 0;
the other fields keep their old values.

### 4.3 Mailbox record (10 bytes)

The 68000 writes the bytes in this order: kick, then offsets 1, 0, 2, 4, 3, 6, 5,
9, 8, 7.

| off | meaning |
|---|---|
| 0 | priority (the slot is only replaced when this is >= the current byte) |
| 1 | Z80 command: `0x80` = play a descriptor, `0x81..0x84` = the special modes from the note table |
| 2 | bank byte `(address >> 15) | 0x80` |
| 3,4 | 16-bit window pointer with bit 15 set |
| 5,6 | length of the first block (to the bank edge) |
| 7,8,9 | remaining length, 24-bit, high/mid/low |

`0xC9702` writes kick 0x80 and then priority 0 and length 0 to both slots, which
tells the driver to stop both streams.

### 4.4 Game-side plumbing

`0x006350` (boot) does bus request, reset pulse, 8 KiB clear, `jsr 0xC8014`,
another reset pulse, and clears `0xFFFFEA18`. `0x006474` and `0x006490` are the
producer and consumer of the 8-byte request ring at `0xFFFFEA10..0xFFFFEA17`
(count at `0xFFFFEA18`). `0x00641A`/`0x00636C` are a dead verified transfer from
`0x10C86` (coverage zero in both movies); `0x006450` writes a five-byte command at
`0xA01C04` for a different driver and is also dead.

## 5. Timing and chip features

### 5.1 Clocking

- One sequencer step per vertical interrupt (`0x004284` → `0xC8018`), plus one
  per VDP-DMA hint handler while a long transfer runs.
- No chip timer is used: 0x24/0x25/0x26 are never written and 0x27 is only ever
  written as 0 (or 0x40 on the unused `0xFE` path).
- Tempo is the 8-bit accumulator described in 2.3; it accelerates note durations
  and the global volume ramp.
- The Z80 driver is polled, not interrupt-driven (`docs/notes/z80_driver.md` §6).

### 5.2 Register writes

Measured on the reference side earlier (same tree, diagnostic build):
5402 YM writes in 632 level-1 frames (`8.5/frame`, 3372 port 0 + 2030 port 1) and
2618 in 900 idle frames (`2.9/frame`); 5236 status reads in 900 frames. The
static cost of a note is: 1 key-on (`0x28`), 2 frequency writes (`0xA0`/`0xA4`),
0..4 TL writes (`0x40..0x4C`) when the volume/instrument changes, and 1 pan write
(`0xB4`) when a pan command runs. A channel with an active pitch envelope or
vibrato also writes its 2 frequency registers every frame (the `0xC8C5C` path).
That is why a busy music frame is around 8-10 writes while an idle one is 0-3.

### 5.3 What the music uses

Counts are one full cycle of every channel of all 34 songs and 121 effects, from
`tools/sound/` (the cycle ends when the exact channel state repeats):

| feature | use |
|---|---|
| FM (6 channels) | yes: 5 music FM structs + 3 FM SFX structs; 24757 note events |
| PSG (3 tone + noise) | yes: 3 music PSG structs + 3 SFX structs; 12924 note events on 3 tone channels, plus noise (command `0xF3`, 41 times, noise rates 0xE7 (38), 0xE5 (1), 0xE4 (2)) |
| DAC / Z80 samples | yes: 2 music PCM structs + 2 DAC SFX structs; 7183 sample events, 46 music sample records and 36 direct sample records |
| LFO | effectively one effect: command `0xE9` appears once (effect 4, command 0x24) and writes 0x22 = 0x68; AMS/PMS are never set (all 4207 `0xE0` params are 0x40/0x80/0xC0, pure pan) |
| SSG-EG | not used: voices never write 0x90-0x9F and `0xFF00` (the only 0x90 writer) is unused |
| channel 3 special mode | not used: `0xFE` is unused and 0x27 is never 0x40 in practice |
| timers | not used |
| PSG at `0xC00011` | yes, for notes, volume, noise and all-off |
| pan (0xB4) | yes: 4207 `0xE0` commands, values right/left/both |

Command counts over the same cycles: `0xE0` 4207, `0xE1` 126, `0xE2` 45,
`0xE4` 45 (19 off, 22 type 1, 2 type 2, 2 type 3), `0xE6` 11176, `0xE7` 4498,
`0xE8` 2334, `0xE9` 1, `0xEA` 79, `0xEB` 53, `0xEC` 3597, `0xEF` 1884,
`0xF0` 857, `0xF2` 243, `0xF3` 41, `0xF5` 2114, `0xF6` 262, `0xF7` 10971,
`0xF8` 2931, `0xF9` 2931, `0xFB` 1485, `0xFD` 14, `0xFF` 152 (sub 0x05: 2,
0x06: 103, 0x07: 10, 0x08: 33, 0x09: 4). Unused: `0xE3`, `0xE5`, `0xED`,
`0xEE`, `0xF1`, `0xF4`, `0xFA`, `0xFC`, `0xFE`, and `0xFF00..0xFF04`.

Instruments: 1884 `0xEF` events select 23 distinct numbers (0..22).

This is the list the synthesis author should care about: a 6-channel,
4-operator FM core with pan, TL/AR/DR/SR/SL/RR, feedback/algorithm, vibrato and a pitch envelope, a
3-channel PSG plus noise, and a DAC stream fed by the Z80. LFO AMS/PMS, SSG-EG,
CSM/3-slot and the timers can be skipped for correctness of this game; only the
one LFO-enabled effect would change.

## 6. For the decompiler

Order is leaf-to-root (rank in table 1.6). Sizes are analysis instruction bytes.
Every name is a suggestion; the role column is the evidence. The 62 handler
labels in table 1.6 should become four `switch` statements in the rewritten
dispatchers, not 62 functions; the 50 ordinary routines are the real function set.

The RAM names for `db/names.json` follow table 1.5:
`0xFFE000 sound_state`, `0xFFE00A sound_command_queue`, `0xFFE020 sound_voice_table`,
`0xFFE024 sound_sfx_voice_table`, `0xFFE04A sound_channels_0`,
`0xFFE04A + 0x34*n sound_channel_n`. Each channel is `sound_channel`.

Suggested rewrite order:

1. `sound_ym_write_port0/1`, `sound_z80_bus`, `sound_write_reg*` (the only
   hardware edges; 6 functions, 170 bytes).
2. `sound_load_instrument`, `sound_write_volume`, `sound_note_to_fnum`,
   `sound_psg_note`, `sound_fm_compute_pitch`, `sound_fm_write_pitch`,
   `sound_psg_write_pitch`, `sound_key_off*`.
3. The sequencers `sound_fm_read_sequence`, `sound_psg_read_sequence`,
   `sound_pcm_channel_tick`, their per-frame ticks, and the command dispatchers
   (with the handler tables as `switch`).
4. `sound_drain_commands`, `sound_command`, the control commands, `sound_frame`,
   the three public entries.
5. The boot side (`0x006350`, `0x006474`, `0x006490`, `0x0063D2`, `0x0063F8`,
   `0x006402`) is outside this module but belongs to the same test.

Verification hooks that already exist: the reference state dumps can compare
work RAM at `0xFFE000` after each frame; the trace binaries can compare the
68000 instruction stream once the replacement has sync points at the YM writes
and the mailbox writes; `./dev check-sound-tools` proves the data reader.

## 7. Uncertainties

1. **Command `0xE2`** writes state `+0x2B`, but no instruction in the module
   reads that byte. It is either dead, or read by code outside the address range
   (none was found); 45 uses in the data.
2. **Command `0xE5`** takes two bytes but uses only one per channel type. The
   role of the unused byte is not proven.
3. **Command `0xE9`** rewrites AM/DR from voice 0 and sets LFO 0x22. It is used
   once (effect 4, command 0x24, LFO value 0x68); its exact intent (tremolo
   depth?) is not proven.
4. **`0x90`/`0x91`**: the handler at `0xC926E` uses `0xCA4DA` as a long-pointer
   table. In this ROM `0xCA4DA` is the first effect record, not a pointer, so the
   path would jump to `0x00310101`. No song or effect issues those commands; the
   path is almost certainly dead or was meant for a different data layout.
5. **`0xCC`** lands on the song-start code with index 0xCB, past the 34-entry
   song table. No data uses it. It is a latent bug, not a feature.
6. **`0xFF07`'s region flag** is in work RAM; its value at run time was not
   observed. The tool defaults to the non-zero path.
7. **The extra-tick path** at `0xC867E` (one extra channel tick every sixth frame
   when `0x00FFFFFF` is non-zero) is measured in code but its purpose (PAL 50 Hz?
   a fast mode?) was not proven. Its arithmetic is 7/6, not 60/50 = 6/5.
8. **The `+0x2C` duration bias** used by the tempo/volume ramp is reproduced as
   "subtract from the duration once", but the musical reason (keeping notes in
   time while the global volume ramps) is inferred.
9. **Which game states request which sounds** is game code; the queue command
   bytes were not enumerated. The direct sample commands were observed through
   `0xEB`, but song/SFX request bytes were not traced.
10. **Overloaded channel `+0x20`.** On a music channel it is the pan-envelope
    table index (a byte); on an SFX channel the effect handler stores a 32-bit
    instrument-table pointer there. Effect 0x83 uses pan-envelope command `0xE4`
    on an SFX channel, so that one effect may read the pointer as an index. It
    was not run; the code path is documented as it is.
11. **The actual YM register stream** was not captured here; the write counts
    are from the earlier diagnostic note. The platform still drops the writes.

## 8. What could not be determined

- The Z80 side (bank register writes, DAC rate) is not observable without a Z80
  core; see `docs/notes/z80_driver.md`.
- Why the first work-RAM divergence from the reference happens at frame 168: the
  hypothesis in `docs/notes/z80_driver.md` §6.8 is unchanged by this note.
- Whether any level uses the `0x90/0x91` or `0xCC` paths (no static caller and no
  data reference).
- Whether the PAL extra tick is exact on hardware; only the code path was read.
- The musical identity of the 34 songs and 121 effects (names are game data, not
  in this note).

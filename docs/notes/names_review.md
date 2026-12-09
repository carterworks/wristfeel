# Names review: the work-RAM and function database

Reviewer of `db/names/` after the first parallel naming wave.  The review read
`docs/notes/naming.md`, `docs/notes/program_map.md`, the `For the decompiler`
section of `docs/notes/sound_driver_68k.md`, the generated translation in
`build/gen/*.c` and the static profile in `build/analysis/ram_access.json`.
No oracle source was read.  Every database change went through
`./dev -- python3 tools/names.py`; the apply scripts are under
`build/work/names_review/`.

The database is live and other workers were still adding sound names while this
review ran.  The audit sample was drawn from the 555 entries present at
09:00 (269 variables, 226 functions, 60 fields); the final database has 267
variables, 270 functions, 10 structs and 131 fields.  The extra function
entries are the sound additions described in section 6.

## 1. Glossary

### 1.1 One prefix per subsystem

| prefix | owns | examples |
|---|---|---|
| `object_` | one object, object slot or object list | `object_slot`, `object_draw_list_add`, `object_x_fixed` |
| `scene_` | the mode/scene selector and the front-end scene state | `scene_id`, `scene_act`, `scene_phase`, `scene_flags`, `scene_prepare` |
| `level_` | the loaded level: data indices, bounds, scripts, terrain | `level_data_index`, `level_script_step`, `level_flags`, `level_bound_x_max` |
| `hint_` | the level-4 horizontal interrupt only | `hint_trampoline`, `hint_shear_scale`, `hint_cram_upload_8` |
| `vint_` | the level-6 vertical interrupt | `vint_handler`, `vint_counter`, `vint_frame_callback` |
| `dma_` | DMA queue entries and upload descriptors | `dma_queue`, `dma_upload_b_block` |
| `vdp_` | VDP ports, register shadow and command builders | `vdp_register_shadow`, `vdp_address_command` |
| `sprite_` | the sprite list, sprite records and their attributes | `sprite_list_buffer`, `sprite_records_update` |
| `sound_` | the 68000 sound driver and its state | `sound_state`, `sound_channel`, `sound_command_queue` |
| `z80_` | Z80 bus/reset/upload plumbing | `z80_bus_acquire`, `z80_ram_clear` |
| `decompressor_` | the Enigma LZSS decoder and its deferred context | `decompressor_run`, `decompressor_saved_context` |
| `hud_` | text, numbers and HUD objects | `hud_lives_to_digits`, `hud_bonus_number` |
| `pad_` / `input_` | controller ports and decoded pad state | `pad1_state`, `pad_port_state` |
| `random_` | the two LCGs | `random_seed_a`, `random_value` |
| `camera_` | camera state, bounds and follow | `camera_x`, `camera_follow_dead_zone` |
| `tilemap_` | plane maps and tile lookups | `tilemap_base`, `tilemap_tile_address` |
| `terrain_` | slope/terrain tables and probes | `terrain_slope_dispatch`, `terrain_cell_probe` |
| `text_` | text objects and the glyph renderer | `text_object_spawn`, `text_render_to_vram` |

`obj_` is gone; it was a second spelling of `object_`.  `decoder_` is gone; it
was a second spelling of `decompressor_`.

### 1.2 Naming rules the database now follows

- `object_`, never `obj_`; `decompressor_`, never `decoder_`.
- `scene_` is the selector/front-end state; `level_` is the loaded level.
  A byte that holds a scene id is `scene_id`, not `level_select_index`.
- `hint_` means horizontal interrupt, never "hint text" or "suggestion".
- A name that ends `_flags` must have its known bits enumerated in the
  evidence.  `scene_flags` stays because its evidence lists bit 0 (HUD redraw),
  bits 1-2 and bit 5; bits 3-4 and 6-7 are explicitly unknown.
- A name that ends `_state`, `_mode`, `_phase` or `_step` must name the
  subsystem it drives: `level_effect_state` is acceptable,
  `effect_state`/`gameplay_a_mode` are not.
- `init_*` is banned as a function name.  Use the thing being initialised:
  `level_object_group_init`, `object_spawn_link_init`, not `init_object_pair`.
- Letters `_a`/`_b` are allowed only for genuinely independent channels whose
  distinction is in the evidence: the two DMA upload channels, the two LCGs,
  the two pad ports and the scene-script sequence.  Everywhere else the names
  now use list indices (`sprite_list0_frame`, `sprite_list1_timer`) or a real
  direction (`object_pair_store_right/left`, `hint_shear_positive/negative`).

## 2. Decisions on the conflicts in the map

(a) **006FAC**: renamed `object_track_player` to `camera_follow_dead_zone`.
The code loads `a2 = FFC000` (the player), uses the dead-zone words
`FFEA7C`/`FFEA80` (y) and `FFEA84`/`FFEA88` (x), and writes the clamped
approach deltas to `40(a1)`/`44(a1)` (camera `+0x28`/`+0x2C`).  It is the
camera follow, not an aim-at-player routine.

(b) **FFE628**: kept `level_script_step`; rejected the map's
`level_palette_id`.  `00A1B8` quadruples the byte and jumps into the `bra.w`
handler run at `00A1CE`; the handlers wait on `FFC020`/`FFF020` and store
script values.  No palette code reads it.  The map's evidence ("cleared before
the palette load") is a side effect of the level init, not the role.

(c) **FFC000 layout**: the player object is 128 bytes (`FFC000-FFC07F`), the
six ordinary level slots are `FFC080-FFC1FF` at 0x40 bytes each, the
per-definition spawn-state table is `FFC200-FFC5EF` (252 four-byte entries,
1008 bytes), and the stream cursors start at `FFC5F0`.  The map's "11 records
of 0x40 bytes" counted the player's first two 0x40 halves as records and
stopped before `FFC200`; `015AFC` fills six slots from `FFC080` and `0425FE`
writes 126 pairs of four-byte entries, so 11 is not the real count.  The
database now has `player_object` (128), `level_object_slots` (6*64),
`level_object_spawn_state` (252*4), struct `level_object` (0x40, 12 fields),
struct `player_object_layout` (0x4F used of the 0x80 allocation, 11 fields)
and struct `object_slot` (0x50 stride, 36 named fields).  The pool stays
`object_pool` at `FFC600`, 83 slots of 0x50 bytes.

(d) Other pairs:

| item | decision | reason |
|---|---|---|
| FFE57D | `scene_id` (renamed from `level_select_index`) | it selects title/logo/demo/level scenes, not only levels |
| FFE500 | `level_data_index` (renamed from `level_id`) | it indexes the level data tables; `level_id` suggested a scene id |
| FFE5A0 | kept `scene_flags`; rejected `scene_state` | it is a bitfield of redraw/upload requests, not a state machine |
| FFEA97 | kept `random_enabled`; rejected `scene_busy` | `006580` returns 0 without advancing the seed unless it is set |
| FFEA92 | kept `hint_palette_pending`; rejected `deferred_upload_pending` | every user is an H-interrupt CRAM/palette upload; the specific name is true |
| 0076C6 | `scene_prepare` (renamed from `scene_menu`) | mode 08 prepares the next scene: VDP state, upload script, `FE02 -> FE3B`, scene id; no menu |
| 004FCA | `object_script_run` (renamed from `sprite_descriptor_build`) | it walks the eight draw buckets, calls `005050` per object and builds the descriptor list as output |
| FFE5A2 | `scene_act` (renamed from `option_index`) | `0076C6` sets 0/1 from `FFFE04` bit 6 and `0091F0` indexes the 8-byte act parameter table |
| FFE5BE | `scene_loaded_id` (renamed from `level_current_index`) | it is a latched copy of `scene_id`, used as the level index after the load |
| 0053D8 | `object_free_a1` (renamed from `object_free_alt`) | it is byte-for-byte the a1-register twin of `0053B4`; both unlink and push on the free list |

## 3. Vague names: old name, new name or removed, evidence

The object prefix family was renamed mechanically; the rest are the entries
whose name did not say what the thing is.

| old | new or removed | evidence |
|---|---|---|
| `obj_sprite_position` | `object_sprite_position` | prefix, same role |
| `obj_hotspot_update` | `object_hotspot_update` | prefix |
| `obj_hotspot_aim` | `object_hotspot_aim` | prefix |
| `obj_hotspot_x/y` | `object_hotspot_x/y` | prefix |
| `obj_position_x/y` | `object_position_x/y` | prefix |
| `obj_angle_target` | `object_angle_target` | prefix |
| `obj_angle_step` | `object_angle_step` | prefix |
| `obj_angle_hold` | `object_angle_hold` | prefix; `019674` writes 0x14, not 0x0E |
| `obj_angle_ramp_timer/angle` | `object_angle_ramp_timer/angle` | prefix |
| `obj_anim_previous` | `object_anim_previous` | prefix |
| `obj_pending_action` | `object_pending_action` | prefix |
| `obj_attach_state` | `object_attach_state` | prefix |
| `obj_next_action` | `object_next_action` | prefix |
| `obj_limit_x_min/x_max/y_min/y_max` | `object_limit_*` | prefix |
| `obj_screen_x/y` | `object_screen_x/y` | prefix |
| `obj_x_fixed/y_fixed` | `object_x_fixed/y_fixed` | prefix |
| `obj_probe_right_x/y`, `obj_probe_left_x/y` | `object_probe_*` | prefix |
| `obj_draw_enable` | `object_draw_enable` | prefix |
| `obj_caller_state` | `object_caller_save` | it is a six-byte save area for `96(a0)`, `32(a0)`, `36(a0)`; "state" hid the save |
| `obj_step_flag` | `object_remove_pending` | `036F22` sets it when state becomes 0x10; `036F4C` clears it and unlinks with `0053B4` |
| `obj_state_delay` | `object_state_timer` | it is a countdown that sets `FFEA02=6` at zero |
| `obj_state_flags` | `object_state_flags` | prefix; bits still only partly decoded |
| `store_object_a` | `object_pair_store_right` | `02D26E` stores a0 at `FFE6B4` and moves the object +0x28 in x |
| `store_object_b` | `object_pair_store_left` | `02D272` stores a0 at `FFE6B6` and moves the object -0x28 in x |
| `object_pointer_a/b` | removed | two object pointers with no established relationship; the names only repeated the type |
| `gameplay_a_mode` | `player_control_mode` | `007B44` writes 0xFF, `03583C` writes 3, `0134AE` writes 1/2; it gates the player state routines |
| `gameplay_e_phase` | `player_action_phase` | `035A60`/`0372E2` write 2/4 and `033EBA` compares 2/4 |
| `gameplay_a_state` | `player_action_state` | `00A806`/`00A80A`/`00A832` write 1/2/3 |
| `effect_state` | `level_effect_state` | `03037A` sets 1 and `00BAC2` increments it for a level effect |
| `effect_phase` | `level_effect_phase` | `03AFAE`/`03AFC8` write 4/8 and `03C7F0` compares 1 |
| `effect_y_velocity` | `level_effect_y_velocity` | `00B530` stores -128 and `00B582` integrates it |
| `effect_frame_flag` | `level_effect_toggle` | `0092EE` clears it and `011ECA` toggles bit 0 |
| `level_trigger_flag` | `level_script_trigger` | `05DB0E` clears it, `05DC28` sets 1 and `05DC74` tests it |
| `level_state_flag` | removed | `00910C` sets 1 and `010C5A` compares it, but nothing establishes what state it is |
| `level_scene_flag` | removed | a level effect sets/clears it; the name did not identify the effect |
| `level_effect_flag` | removed | five writers clear it, no reader; meaning not established |
| `view_row_delta` | `plane_b_scroll_delta` | `014D2E` adds it, `014D32` clears it and `014D38` writes `plane_b_y FFF0A4`; the old evidence wrongly said FFE592 |
| `hint_scan_target_b` | `level_script_limit` | `054C84` clears it, `055B3A` compares a script word to it, `056688` sets 0xDE; it is not an H-int scan target |
| `hint_scale` | `hint_shear_scale` | it is the H-int shear scale from `0x9000 / FFE6D4 - 0x100` |
| `hint_shear_a/b` | `hint_shear_positive/negative` | `061B14` negates the first value into the second |
| `hud_number_lo` | `lives_remaining` | `006A60` increments it to 0x63, `007944` decrements it and `006BEC` renders it as digits |
| `hud_number_hi` | `hud_bonus_number` | `006B60` renders the byte times 100 as six digits; `007944` computes it from the 0081EA table and adds it to the score |
| `sprite_anim_frame_a/b` | `sprite_list1_frame` / `sprite_list0_frame` | `00CACA` uses list FFE920, `00CA94` uses list FFE900 |
| `sprite_anim_delay_a/b` | `sprite_list1_frame_timer` / `sprite_list0_frame_timer` | timers for the same two lists |
| `sprite_anim_phase` | `sprite_list2_phase` | `00CA0A` uses list FFE940 |
| `sprite_anim_phase_b` | `sprite_list3_phase` | `00CA3E` uses list FFE960 |
| `sprite_anim_timer_c` | `sprite_list1_phase_timer` | `00C9D6` uses list FFE920 |
| `sprite_anim_timer` | `sprite_list2_phase_timer` | `00CA0A` uses list FFE940 |
| `sprite_anim_timer_b` | `sprite_list3_phase_timer` | `00CA3E` uses list FFE960 |
| `sprite_entry_state` | `sprite_entry_flags` | `047926` clears it, `047A90` writes 2 to five bytes, `00CC5A` reads the first byte |
| `init_probe_block` | `level_probe_object_init` | it clears the `FFE63C`/`FFE640` probe block and allocates a 0x3F4 object |
| `init_pointer_effect` | `object_spawn_link_init` | it stores the spawn object at FFE6AA, clears FFE6AC/AE and initialises the pointer-effect object |
| `init_sprite_block` | `level_object_group_init` | it clears the `FFE630` block and allocates three 0x3FC objects |
| `init_scroll_vars` | `level_animation_state_init` | it clears the sprite/scroll phase and timer block |
| `init_object_pair` | `level_object_triplet_init` | it allocates three 0x11C objects, not a pair |
| `init_effect_vars` | `level_camera_state_init` | it clears the camera dead zone, sets `level_script_step` and loads the palette |
| `init_sprite_list` | `level_sprite_state_init` | it clears `sprite_entry_flags` and the sprite entry count |
| `hint_palette_swap_a/b/c/d` | `hint_palette_upload_oneshot`, `hint_palette_upload_persistent`, `hint_cram_upload_8/16/24` | the old letters hid: one restores `0044B0`, one stays installed, three upload 8/16/24-long ROM palettes |
| `hint_scroll_count_a/b/b2/c/d/d2/e` | `hint_scanline_delay/vsram/down/down_step/up/down_alt/down_alt_step/down_tail` | the old letters hid the installed counter chain |
| `level_graphics_load_a/b` | `level_graphics_load_tiles` / `level_graphics_load_mappings` | `008836` loads 163726 graphics; `008854` loads 188796 and expands it into FFA400 |
| `main_loop_continuation` | `main_loop_frame_end` | it is the bottom of the main loop after the frame counter increment |
| `object_slots_clear` | `level_scene_state_init` | it also fills the plane, allocates two 0x188 objects and copies the palette |
| `hint_dma_source` | `hint_dma_block` | the DMA reads +4 and +8 of the block; the first word is not the source |
| `size_a`/`size_b` | removed | `04245C` copies two mapping words whose VDP meaning is not established |
| `object_free_alt` | `object_free_a1` | the only difference from `object_free` is the a1 input register |
| `score_flags_set` | `hud_flags_set` | it sets the HUD redraw flags FFE579/57A/57B |
| `hud_counter_increment` | `lives_increment` | it increments `lives_remaining` and plays sound 0x26 |
| `hud_number_to_digits` | `hud_lives_to_digits` | it converts the lives counter to digits |
| `hud_draw_number_hi` | `hud_bonus_draw` | it renders `hud_bonus_number * 100` at VRAM 0x4760 |

Kept as legitimate mechanism names (reviewed, not vague): `scene_flags`,
`level_flags`, `object_state_flags`, `sprite_entry_flags`,
`hint_palette_pending`, `random_enabled`, `level_script_step`, `level_pan_mode`,
`action_repeat_count`, `object_pair_position`, `object_slot`, `player_object`.

## 4. Evidence audit

### 4.1 Sample

Seed **20261209**, population 555 at draw time (269 ram, 226 functions, 60
fields; the 7 struct containers have no evidence of their own).  The sample was
drawn with `random.Random(20261209).sample(entries, 60)`; the full list is in
`build/work/names_review/audit_sample.txt`.

| result | count |
|---|---|
| correct | 43 |
| imprecise | 13 |
| wrong | 4 |
| **wrong share** | **4/60 = 6.7%** |

Per working region:

| region | entries | correct | imprecise | wrong |
|---|---:|---:|---:|---:|
| boot / start-up | 3 | 2 | 1 | 0 |
| level init (`009054`-`009B82`) | 2 | 0 | 1 | 1 |
| object and object-level gameplay | 10 | 5 | 4 | 1 |
| video and VDP | 3 | 3 | 0 | 0 |
| maths | 1 | 0 | 1 | 0 |
| level globals (`FFAE`) | 1 | 1 | 0 | 0 |
| camera | 3 | 3 | 0 | 0 |
| HUD | 1 | 1 | 0 | 0 |
| sprite and DMA | 5 | 3 | 2 | 0 |
| palette | 3 | 3 | 0 | 0 |
| plane buffers | 4 | 3 | 0 | 1 |
| hint / vint / irq | 7 | 4 | 2 | 1 |
| object/level | 2 | 2 | 0 | 0 |
| scene | 1 | 0 | 1 | 0 |
| sound | 2 | 2 | 0 | 0 |
| level state | 1 | 1 | 0 | 0 |
| struct fields | 4 | 4 | 0 | 0 |
| input | 2 | 2 | 0 | 0 |
| decompressor | 2 | 2 | 0 | 0 |
| level engine | 2 | 2 | 0 | 0 |

The four wrong entries were fixed, so the *remaining* wrong share of the sample
is 0/60:

| address | original | problem | action |
|---|---|---|---|
| 015F24 | `obj_screen_jitter` | `0065D8` is a scaled sine table, not a random source | renamed `object_sine_offset`, evidence replaced |
| FFE5A8 | `view_row_delta` | it feeds `plane_b_y FFF0A4`, not `view_row_scroll FFE592` | renamed `plane_b_scroll_delta`, evidence replaced |
| 0094F2 | `object_slots_clear` | it fills a plane, allocates two objects and copies a palette, not just object fields | renamed `level_scene_state_init`, evidence replaced |
| FFE6F4 | `hint_scan_target_b` | it is a level script limit (cleared at level end, compared to a script word, set to 0xDE), not an H-int scan target | renamed `level_script_limit`, evidence replaced |

The 13 imprecise sample entries were: `init_probe_block` (vague name),
`sine_scaled` (evidence conflated the scale byte at +0x2F with the angle in
d0), `sprite_next_link` (it is both the descriptor count and the starting link
value), `hint_scale` (vague), `hint_deferred_upload_b` (vague `_b`),
`init_pointer_effect` (vague), `dma_upload_b_request` (vague `_b`),
`sprite_anim_frame_a` (vague `_a`), `level_current_index` (synonym of
`scene_id`), `obj_angle_hold` (evidence says 0x0E but `019674` writes 0x14),
`spawn_object` (evidence confuses the 0568D4/0569BA stores),
`level_effect_timer` (00FC10 increments FFE634, not FFE636) and
`main_loop_continuation` (vague).  All were renamed or have corrected names;
the remaining evidence imprecision is recorded here rather than hidden.

### 4.2 Forced sizes

All 56 entries carrying `[size forced: ...]` were checked; 5 were removed as
unestablished (`FFE631`, `FFE633`, `FFE659`, `FFE646`, `FFE648`).  Of the
remaining 51, 32 evidence lines are correct and 19 are imprecise in the same
way, not wrong in the size:

- the forced reason cites a function entry or the instruction before the
  store: FFE644 (`035874` vs `03587E`), FFE64C (`035FE8` vs `035FEC`),
  FFE668 (`009AFE` vs `009B06`), FFE66A/FFE66B (`009AFE` vs `009B06`),
  FFE63C/FFE63A (`03FCEE` vs `03FD02`), FFE638 (`03FCF6` covers FFE636,
  not FFE63A);
- the forced reason names an address the code does not touch: FFAE04 (any
  nonzero `FFFE05`, not bit 3), FFE6A4 (`00A76E` masks FFE6A2),
  FFEA7C/FFEA80 (`00B938` writes the x band FFEA84/88, not y);
- the forced reason reverses an operation or value: FFE662 says
  `011E90` adds 0x4000 but the code subtracts; FFE687 tests nonzero, not
  bit 7; FFE62F says "masks with 7" but `04C738` clears one bit selected
  by `1 << d0`.

No forced declaration was found with a size that the profile does not
justify.  The one new large array, `level_object_spawn_state`, was corrected
from a guess of 250 entries to the real 252 (126 iterations, two four-byte
entries each, ending exactly at `FFC5F0`).

## 5. Sound queue and sound module

Added:

| entry | size | evidence |
|---|---|---|
| `FFEA10 sound_command_queue` | 8 | `006474` appends one byte per call, `006490` pops one per main-loop pass, `006350` clears it; count `FFEA18` refuses at 8 |
| `FFE000 sound_state` | 74 | `0C867E` loads `a6` from `[0C8010] = FFE000`; globals +0..+0x48 |
| `FFE04A sound_channels` | 18*52 | `0C8816` walks 18 channel structures of 0x34 bytes |
| `struct sound_state_layout` | 0x49 | 28 fields: priority, tempo fraction/tempo, pause/mute, direct command, command queue +0xA, group and channel-3 mode, instrument tables, fade mode/steps/length, bend, volume ramp |
| `struct sound_channel` | 0x34 | 36 fields: flags, register, multipliers, sequence pointer, transpose, volume, envelopes, vibrato, pan, loop counters, staccato, hold, unused tail |

`FFE00A sound_mailbox` was removed because it overlapped `sound_state`; its
role is now the field `sound_state_layout.command_queue` at +0xA.

Added ordinary driver routines (all checked at their entry against the code):
`0C8816 sound_tick_channels`, `0C8A00 sound_fm_channel_tick`,
`0C8A98 sound_set_note_duration`, `0C8AB8 sound_note_start`,
`0C8B16 sound_apply_gate`, `0C8C50 sound_fm_write_pitch`,
`0C8CAC sound_fm_compute_pitch`, `0C88AE sound_pcm_channel_tick`,
`0C9310 sound_stop_music_channels`, `0C9474 sound_fade_countdown`,
`0C968E sound_mute_operators`, `0C96C2 sound_silence_channels`,
`0C977C sound_stop_keep_priority`, `0C993E sound_key_off`,
`0C9A9C sound_psg_channel_tick`, `0C9AF6 sound_psg_note`,
`0C9CD0 channel_command`, `0C9EB2 sound_load_instrument`,
`0C9F24 sound_write_volume`.

The existing `0C8014`/`0C8018`/`0C8ECA`/`0C8F1C`/`0C9702`/`0C998C`/
`0C99B2`/`0C99D0`/`0C9A00` names were left in place; the sound worker added
more entries while this review ran, and no duplicate address was introduced.

## 6. The FFE6B6 overlap

`decompressor_saved_context` is 28 bytes at FFE6B6: a0-a2 at +0, d0-d3/d6 at
+0x0C, SR at +0x16, PC at +0x18.  `02D272` stores a word at FFE6B6 and
`02D26E` stores a word at FFE6B4 for the pointer-effect pair, while
`03CE4A`/`03D798` read/write the long at FFE6B4.  The two uses are disjoint in
time: the context exists only while `decompressor_save_flag FFE5BC` is set and
the main loop is inside the deferred decoder; the pointer pair is normal
gameplay scratch.

**What the tool would need.**  A declaration-level overlay/lifetime feature:

```
add-var FFE6B6 28 decompressor_saved_context \
  --overlay group=ff6b4 \
  --lifetime "FFE5BC bit 7 set: deferred decoder"
add-var FFE6B4 4 object_pointer_pair \
  --overlay group=ff6b4 \
  --lifetime "FFE5BC bit 7 clear: normal gameplay"
```

`check` would then (1) allow overlap only among members of one overlay group,
(2) require each member to carry a lifetime, (3) reject the group if the
static profile shows a function that accesses two members without passing
through a documented phase switch, and (4) export both names with distinct
macros/accessors.  A simpler variant is `--disjoint-with ADDR` plus a
`--phase NAME` on each declaration; the check then verifies that the access
sets of the two names are mutually exclusive per function.  Without that, the
tool cannot express two time-disjoint uses of the same bytes.

**Representation chosen until then.**  Keep `decompressor_saved_context` as
the only declaration (28 bytes, forced size) and leave FFE6B4/FFE6B6 unnamed
as gameplay pointers.  This misleads least because the context is the larger,
structured, documented use, and its forced-size evidence now names the
overlay.  Declaring the two-word pointer pair instead would hide the decoder
context, which is the more important and more fragile structure; declaring
both would require an overlap the checker would reject.

## 7. Remaining doubtful entries

- `FFFA00 hint_palette_buffer` is also the tile-span staging buffer used by
  `004916`; the buffer is shared at different times, like the FFE6B6 case.
- `sound_channel` +0x20 is a one-byte pan-envelope index on music channels and
  a 32-bit instrument pointer on SFX channels.  The database declares the
  music view (`pan_envelope_index`) and records the SFX view in its evidence;
  the tool cannot express the union.
- `object_slot` +0x28/+0x2A are word views while +0x20/+0x24 are long
  positions; a single overlapping write can make the profile look like a
  size conflict.  The current fields are the best-supported view.
- `sprite_next_link FFE702` is both the descriptor count and the starting link
  value; the name follows the consumer, the evidence names both roles.
- `dma_upload_a_*`/`dma_upload_b_*` keep letters because the two channels are
  independent but their external identity (A/B) is not decoded.
- `level_scene_script_a..g` are a sequence of scene scripts, not seven
  unrelated roles; the letters are retained until the scene data is decoded.
- `player_object_layout` covers 0x4F bytes of the 0x80 allocation; fields
  beyond 0x4E are not yet established.
- `hud_bonus_number` is the best mechanism name for FFE5B5: it is rendered
  times 100 and added to the score, but its gameplay meaning is not proven.
- `object_state_flags FFE5BF`, `level_script_pointer FFE6EC`,
  `level_scroll_flag FFE6EB`, `object_pair_position FFE6A6` and
  `sprite_entry_flags FFE69C` are retained as mechanisms with partially
  decoded bits/consumers.

## 8. Checks

```
$ ./dev -- python3 tools/names.py check
PASS: names-check vars=267 funcs=270 structs=10 fields=131

$ ./dev check-names
PASS: check-names-unit tests=11
PASS: names-check vars=267 funcs=270 structs=10 fields=131
PASS: check-names vars=267 funcs=270 structs=10
```

## 9. Proposed edits to docs/notes/naming.md

1. Replace the `obj_` entry in the prefix list with `object_` and state that
   `obj_` is not a second spelling.
2. Define `scene_` (selector/front-end state) and `level_` (loaded level data
   and gameplay) with the FFE57D/FFE500 example.
3. State that `hint_` is the level-4 horizontal interrupt only.
4. Replace `decoder_` with `decompressor_` in the prefix list.
5. Ban `init_*` function names; require the initialised object in the name.
6. Require `_flags` names to enumerate known bits in the evidence and mark the
   unknown bits explicitly.
7. Restrict `_a`/`_b` to genuinely independent channels (pad ports, DMA
   channels, the two LCGs) and require list indices or directions otherwise.
8. Require evidence for a value to cite the exact PC and the exact value; the
   audit found 0x0E vs 0x14 and "adds" vs "subtracts".
9. Require a forced-size reason to cite the exact conflicting access PC, not a
   function entry.
10. Add the overlay/lifetime declaration from section 6 to the tool contract
    before the next wave, and document that two dictionaries over one address
    are currently not expressible.
11. Add a `names.py remove` disambiguation rule: a field name shared by two
    structs cannot be removed or renamed individually today; either accept
    `STRUCT.FIELD` or forbid duplicate field names until the fix.
12. Add an audit step to the workflow: every forced-size entry must be
    re-checked by a second worker, not only the size but the cited PC.

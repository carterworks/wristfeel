#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STATE_STEP 4
#define TERRAIN_OFFSET 1
#define BOX_LAYER 4
#define STATUS_HIGH_BIT_6 0x40
#define WIDE_EXTENT 0x10
#define NARROW_EXTENT 8
#define TILE_STEP 0x4F9

void hand_05068A(struct cpu *c)
{
  SYNC(0x05068A);

  uint32_t object = c->a[0];
  uint8_t state = rd8(object + object_slot_state);
  uint8_t next_state = (uint8_t)(state + STATE_STEP);
  wr8(object + object_slot_state, next_state);
  wr8(object + object_slot_terrain_offset, TERRAIN_OFFSET);
  wr32(object + object_slot_script, routine_3d0_sprite_script);
  wr8(object + object_slot_frame, 0);
  wr8(object + object_slot_layer, BOX_LAYER);
  uint8_t old_status = rd8(object + object_slot_status);
  wr8(object + object_slot_status, old_status | STATUS_HIGH_BIT_6);
  /* X comes from the addq; the moves and the bset after it leave X alone. */
  m68k_flags_add8(c, STATE_STEP, state, next_state);
  m68k_flags_move8(c, BOX_LAYER);
  c->z = (uint8_t)((old_status & STATUS_HIGH_BIT_6) == 0);
  CHARGE(70 + 112 + 112 + 168 + 112 + 112 + 140);

  SYNC(0x050760);

  wr8(object + object_size_bytes_size_b_high, WIDE_EXTENT);
  wr8(object + object_size_bytes_size_a_high, WIDE_EXTENT);
  wr8(object + object_size_bytes_size_b_low, NARROW_EXTENT);
  wr8(object + object_size_bytes_size_a_low, NARROW_EXTENT);
  uint16_t tile_base = rd16(object + object_slot_tile_base);
  uint16_t moved_tile_base = (uint16_t)(tile_base + TILE_STEP);
  wr16(object + object_slot_tile_base, moved_tile_base);
  m68k_flags_add16(c, TILE_STEP, tile_base, moved_tile_base);
  CHARGE(112 + 112 + 112 + 112 + 140 + 112);
  m68k_rts(c);
}

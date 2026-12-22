#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TILE_BASE_STEP 0x4000
#define DRAW_SKIP_BIT 0x02u
#define SIGNALLED_LAYER 4
#define STATUS_SIGNALLED_BIT 0x40u
#define BOTH_SIGNALS 0x0101
#define SIGNALLED_SCORE_INDEX 1

void hand_043BF2(struct cpu *c)
{
  SYNC(0x043BF2);

  uint32_t object = c->a[0];
  object_slot_script_write(object, signalled_object_sprite_script);
  uint16_t tile_base = object_slot_tile_base_read(object);
  uint16_t moved_tile_base = (uint16_t)(tile_base + TILE_BASE_STEP);
  object_slot_tile_base_write(object, moved_tile_base);
  object_slot_flags_write(object, (uint8_t)(object_slot_flags_read(object) & ~DRAW_SKIP_BIT));
  object_slot_layer_write(object, SIGNALLED_LAYER);
  uint8_t frame = object_slot_frame_read(object);
  level_object_substate_write(object, frame);
  /* X stays from the addi.w on the tile base; each move sets the rest. */
  m68k_flags_add16(c, TILE_BASE_STEP, tile_base, moved_tile_base);
  m68k_flags_move8(c, frame);
  CHARGE(168 + 140 + 140 + 112 + 140);

  SYNC(0x043C12);
  object_slot_frame_write(object, 0);
  object_slot_timer_write(object, 0);
  uint8_t status = rd8(object + object_slot_status);
  wr8(object + object_slot_status, (uint8_t)(status | STATUS_SIGNALLED_BIT));
  object_slot_signal_flags_write(object, BOTH_SIGNALS);
  state_timer_object_score_index_write(object, SIGNALLED_SCORE_INDEX);
  m68k_flags_move16(c, SIGNALLED_SCORE_INDEX);
  CHARGE(112 + 112 + 140 + 112 + 112 + 84);
  m68k_jump_to(c, 0x02023E, 0x043C30);
}

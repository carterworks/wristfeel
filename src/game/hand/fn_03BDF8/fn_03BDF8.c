#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TILE_BASE 0x46C4
#define LAYER 4
#define FIRST_STEP 1
#define HIDDEN_FLAG 0x02
#define BOTH_SIGNALS 0x0101

void hand_03BDF8(struct cpu *c)
{
  SYNC(0x03BDF8);

  uint32_t object = c->a[0];
  object_slot_tile_base_write(object, TILE_BASE);
  object_slot_script_write(object, routine_5a0_sprite_script);
  wr8(object + object_slot_layer, LAYER);
  object_slot_step_offset_write(object, FIRST_STEP);
  wr8(object + object_slot_flags, rd8(object + object_slot_flags) & ~HIDDEN_FLAG);
  object_slot_signal_flags_write(object, BOTH_SIGNALS);
  wr8(object + object_slot_frame_index, 0);
  m68k_flags_move8(c, 0);

  CHARGE(112 + 168 + 112 + 112 + 140 + 112 + 112 + 112);
  m68k_rts(c);
}

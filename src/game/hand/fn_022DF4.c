#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEXT_STATE 6
#define TILE_BASE 0x64B7
#define HIDDEN_BIT 0x02
#define FIRST_STEP 0x0C
#define SIGNALS 0x0303
#define LAYER 1

void hand_022DF4(struct cpu *c)
{
  SYNC(0x022DF4);

  uint32_t object = c->a[0];
  level_object_state_write(object, NEXT_STATE);
  object_slot_script_write(object, routine_1f4_sprite_script);
  object_slot_tile_base_write(object, TILE_BASE);
  m68k_flags_move16(c, TILE_BASE);
  uint8_t flags = object_slot_flags_read(object);
  object_slot_flags_write(object, (uint8_t)(flags & ~HIDDEN_BIT));
  /* Z is the bit test of the bclr, made before the hidden bit is cleared. */
  c->z = (uint8_t)((flags & HIDDEN_BIT) == 0);
  CHARGE(70 + 112 + 168 + 112 + 140);

  SYNC(0x022EF0);
  object_slot_step_offset_write(object, FIRST_STEP);
  object_slot_signal_flags_write(object, SIGNALS);
  object_slot_animation_write(object, 0);
  object_slot_frame_index_write(object, 0);
  object_slot_layer_write(object, LAYER);
  m68k_flags_move8(c, LAYER);
  CHARGE(112 + 112 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}

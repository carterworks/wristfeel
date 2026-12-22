#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ROUTINE_1E4 0x1E4
#define TILE_BASE 0x640E
#define LAYER 5
#define FIRST_FRAME 6
#define STATUS_BIT_6 0x40
#define FLAGS_BIT_5 0x20

void hand_04AD96(struct cpu *c)
{
  SYNC(0x04AD96);

  uint32_t object = c->a[1];
  object_slot_routine_write(object, ROUTINE_1E4);
  object_slot_script_write(object, routine_1e4_sprite_script);
  object_slot_tile_base_write(object, TILE_BASE);
  object_slot_layer_write(object, LAYER);
  object_slot_frame_write(object, FIRST_FRAME);
  uint16_t facing_word = (uint16_t)c->d[5];
  wr16(object + object_slot_facing, facing_word);
  m68k_flags_move16(c, facing_word);

  uint8_t status_high = rd8(object + object_slot_status);
  wr8(object + object_slot_status, (uint8_t)(status_high | STATUS_BIT_6));
  uint8_t flags = object_slot_flags_read(object);
  object_slot_flags_write(object, (uint8_t)(flags | FLAGS_BIT_5));
  /* Z is the bit test of the last bset, made before bit 5 is set. */
  c->z = (uint8_t)((flags & FLAGS_BIT_5) == 0);

  CHARGE(84 + 168 + 112 + 112 + 112 + 84 + 140 + 140 + 112);
  m68k_rts(c);
}

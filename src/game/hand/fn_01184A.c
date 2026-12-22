#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define X_CHOICE_OFFSET_MASK 6

void hand_01184A(struct cpu *c)
{
  SYNC(0x01184A);

  uint32_t object = (uint32_t)(int32_t)(int16_t)scene_3_repositioned_object_read();
  uint16_t random_high_word = rd16(random_value);
  uint16_t choice_offset = (uint16_t)(random_high_word & X_CHOICE_OFFSET_MASK);
  uint16_t x = rd16(scene_3_object_x_table + choice_offset);
  wr16(object + object_slot_position_x, x);

  c->a[1] = object;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | choice_offset;
  m68k_flags_move16(c, x);
  CHARGE(84 + 84 + 56 + 154 + 112);
  m68k_rts(c);
}

#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0417C0(struct cpu *c)
{
  SYNC(0x0417C0);

  uint32_t object = c->a[1];
  uint16_t shift = (uint16_t)c->d[1];
  object_slot_velocity_x_write(object, 0);
  uint16_t x = rd16(object + object_slot_position_x);
  uint16_t shifted_x = (uint16_t)(x + shift);
  wr16(object + object_slot_position_x, shifted_x);
  m68k_flags_add16(c, shift, x, shifted_x);

  CHARGE(70 + 112 + 112 + 112);
  m68k_rts(c);
}

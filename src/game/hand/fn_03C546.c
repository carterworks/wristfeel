#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_03C546(struct cpu *c)
{
  SYNC(0x03C546);

  int16_t velocity = (int16_t)object_slot_velocity_x_read(c->a[0]);
  int moving_left = velocity < 0;
  uint16_t limit = moving_left ? 0x2C0 : 0x400;
  uint16_t x = (uint16_t)level_object_x_read(c->a[0]);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | limit;
  m68k_flags_cmp16(c, x, limit, (uint16_t)(limit - x));

  CHARGE(84 + 56 + 84);
  if (moving_left) {
    CHARGE(56);
  } else {
    CHARGE(70);
  }
  int past_limit = moving_left ? (int16_t)x < (int16_t)limit : (int16_t)x > (int16_t)limit;
  if (!past_limit) {
    CHARGE(56 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t reversed = (uint16_t)(0 - (uint16_t)velocity);
  object_slot_velocity_x_write(c->a[0], reversed);
  m68k_flags_sub16(c, (uint16_t)velocity, 0, reversed);
  CHARGE(70 + 112 + 112);
  m68k_rts(c);
}

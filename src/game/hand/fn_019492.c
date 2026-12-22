#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PUSH_STEP 0x0020
#define FACING_FLIPPED_BIT 0x01

void hand_019492(struct cpu *c)
{
  SYNC(0x019492);

  uint32_t object = c->a[0];
  int flipped = (rd8(object + object_slot_facing) & FACING_FLIPPED_BIT) != 0;
  uint16_t step = flipped ? (uint16_t)-PUSH_STEP : PUSH_STEP;
  uint16_t velocity = object_slot_velocity_x_read(object);
  uint16_t pushed = (uint16_t)(velocity + step);

  object_slot_velocity_x_write(object, pushed);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | step;
  m68k_flags_add16(c, step, velocity, pushed);

  if (flipped)
    CHARGE(56 + 112 + 56 + 56 + 112 + 112);
  else
    CHARGE(56 + 112 + 70 + 112 + 112);
  m68k_rts(c);
}

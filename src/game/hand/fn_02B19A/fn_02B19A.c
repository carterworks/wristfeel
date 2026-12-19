#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PARALLAX_SHIFT 3
#define PARALLAX_BASE 0x128
#define DIRECTION_OFFSET 0x20

void hand_02B19A(struct cpu *c)
{
  SYNC(0x02B19A);

  uint16_t camera = (uint16_t)rd16(camera_x);
  uint16_t slowed = (uint16_t)((uint16_t)(-(camera >> PARALLAX_SHIFT) + PARALLAX_BASE) + camera);
  int moving_left = (int16_t)object_slot_velocity_x_read(c->a[0]) < 0;
  uint16_t offset = moving_left ? DIRECTION_OFFSET : (uint16_t)-DIRECTION_OFFSET;
  uint16_t parallax = (uint16_t)(slowed + offset);

  c->d[0] = (c->d[0] & 0xFFFF0000u) | parallax;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | offset;
  m68k_flags_add16(c, offset, slowed, parallax);

  if (moving_left)
    CHARGE(84 + 28 + 42 + 42 + 28 + 56 + 28 + 56 + 84 + 70 + 28 + 112);
  else
    CHARGE(84 + 28 + 42 + 42 + 28 + 56 + 28 + 56 + 84 + 56 + 28 + 28 + 112);
  m68k_rts(c);
}

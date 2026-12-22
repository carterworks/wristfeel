#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LIMIT_BELOW_SHARED_Y 0x20
#define DOWNWARD_VELOCITY_Y 0x100

void hand_02A9F0(struct cpu *c)
{
  SYNC(0x02A9F0);

  uint32_t object = c->a[0];
  uint16_t y = rd16(object + object_slot_position_y);
  uint16_t shared_y = rd16(gameplay_shared_value);
  uint16_t limit = (uint16_t)(shared_y + LIMIT_BELOW_SHARED_Y);
  m68k_flags_add16(c, LIMIT_BELOW_SHARED_Y, shared_y, limit);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | limit;

  if ((int16_t)y > (int16_t)limit) {
    m68k_flags_cmp16(c, limit, y, (uint16_t)(y - limit));
    CHARGE(84 + 84 + 56 + 28 + 70 + 112);
    m68k_rts(c);
    return;
  }

  wr16(object + object_slot_position_y, limit);
  uint16_t velocity_y = object_slot_velocity_y_read(object);
  if ((int16_t)velocity_y >= 0) {
    m68k_flags_logic16(c, velocity_y);
    CHARGE(84 + 84 + 56 + 28 + 56 + 84 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  object_slot_velocity_y_write(object, DOWNWARD_VELOCITY_Y);
  m68k_flags_move16(c, DOWNWARD_VELOCITY_Y);
  CHARGE(84 + 84 + 56 + 28 + 56 + 84 + 84 + 56 + 112 + 112);
  m68k_rts(c);
}

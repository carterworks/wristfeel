#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

static uint32_t part_pointer(uint32_t slot)
{
  return (uint32_t)(int32_t)(int16_t)rd16(slot);
}

void hand_03FC94(struct cpu *c)
{
  SYNC(0x03FC94);

  uint8_t state = (uint8_t)c->d[0];
  level_object_state_write(part_pointer(part_object_0), state);
  level_object_state_write(part_pointer(part_object_1), state);
  uint32_t last_part = part_pointer(part_object_2);
  level_object_state_write(last_part, state);
  c->a[3] = last_part;
  m68k_flags_move8(c, state);

  CHARGE(84 + 84 + 84 + 84 + 84 + 84 + 112);
  m68k_rts(c);
}

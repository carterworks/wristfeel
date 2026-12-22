#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

static void set_part_state(struct cpu *c, uint16_t part_object)
{
  c->a[3] = (uint32_t)(int32_t)(int16_t)part_object;
  level_object_state_write(c->a[3], (uint8_t)c->d[0]);
}

void hand_03A8E4(struct cpu *c)
{
  SYNC(0x03A8E4);

  set_part_state(c, linked_part_object_2_read());
  set_part_state(c, linked_part_object_3_read());
  set_part_state(c, linked_part_object_0_read());
  set_part_state(c, linked_part_object_1_read());
  m68k_flags_move8(c, (uint8_t)c->d[0]);
  CHARGE(8 * 84 + 112);
  m68k_rts(c);
}

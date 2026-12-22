#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_057526(struct cpu *c)
{
  SYNC(0x057526);

  uint16_t step_offset = object_slot_step_offset_read(c->a[0]);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | step_offset;
  m68k_flags_move16(c, step_offset);

  uint32_t target = (0x05752Eu + (uint32_t)(int32_t)(int16_t)step_offset) & 0xFFFFFFu;
  CHARGE(84 + 98);
  m68k_jump_to(c, target, 0x05752A);
}

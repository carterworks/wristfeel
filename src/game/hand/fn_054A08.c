#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_054A08(struct cpu *c)
{
  SYNC(0x054A08);

  random_enabled_write(1);
  uint16_t phase = scene_phase_read();
  uint16_t doubled = (uint16_t)(phase + phase);
  uint16_t entry_offset = (uint16_t)(doubled + doubled);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | entry_offset;
  m68k_flags_add16(c, doubled, doubled, entry_offset);

  uint32_t target = (0x054A1Au + (uint32_t)(int32_t)(int16_t)entry_offset) & 0xFFFFFFu;
  CHARGE(112 + 84 + 28 + 28 + 98);
  m68k_jump_to(c, target, 0x054A16);
}

#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_01456C(struct cpu *c)
{
  SYNC(0x01456C);

  uint8_t scene = scene_id_read();
  uint16_t doubled = (uint16_t)(scene + scene);
  uint16_t entry_offset = (uint16_t)(doubled + doubled);
  c->d[0] = entry_offset;
  m68k_flags_add16(c, doubled, doubled, entry_offset);

  uint32_t target = (0x01457Au + entry_offset) & 0xFFFFFFu;
  CHARGE(28 + 84 + 28 + 28 + 98);
  m68k_jump_to(c, target, 0x014576);
}

#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_055646(struct cpu *c)
{
  SYNC(0x055646);

  uint8_t scene = scene_id_read();
  uint16_t entry_offset = (uint16_t)(scene + scene);
  c->d[0] = entry_offset;
  m68k_flags_add16(c, scene, scene, entry_offset);

  uint32_t handler_offset =
      (uint32_t)(int32_t)(int16_t)rd16(level_scene_handler_offset_table + entry_offset);
  uint32_t handler = level_scene_handler_offset_table + handler_offset;
  c->a[1] = handler;

  CHARGE(28 + 84 + 28 + 84 + 126 + 56);
  m68k_jump_to(c, handler & 0xFFFFFFu, 0x055658);
}

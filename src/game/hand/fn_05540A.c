#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_05540A(struct cpu *c)
{
  SYNC(0x05540A);

  uint8_t scene = scene_id_read();
  uint16_t offset_index = (uint16_t)(scene * 4);
  uint32_t script = rd32(level_scene_upload_script_table + offset_index);
  c->d[0] = offset_index;
  c->d[1] = script;
  /* X stays from the second add.w that scaled the scene; the move.l sets the rest. */
  m68k_flags_add16(c, (uint16_t)(scene * 2), (uint16_t)(scene * 2), offset_index);
  m68k_flags_move32(c, script);

  if (script & 0x80000000u) {
    CHARGE(28 + 84 + 28 + 28 + 126 + 70 + 112);
    m68k_rts(c);
    return;
  }
  c->a[1] = script;
  CHARGE(28 + 84 + 28 + 28 + 126 + 56 + 28 + 84);
  m68k_jump_to(c, 0x006C90, 0x05541C);
}

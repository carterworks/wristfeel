#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SCENE_MARKER 0x80

void hand_04266A(struct cpu *c)
{
  SYNC(0x04266A);

  uint8_t scene = scene_id_read();
  vdp_script_scene_id_copy_write(scene);
  vdp_script_scene_marker_write(SCENE_MARKER);

  uint16_t offset_index = (uint16_t)(scene * 2);
  c->d[0] = offset_index;
  m68k_flags_add16(c, scene, scene, offset_index);
  int16_t script_offset = (int16_t)rd16(scene_upload_script_table + offset_index);
  c->a[1] = scene_upload_script_table + (uint32_t)(int32_t)script_offset;

  CHARGE(140 + 112 + 28 + 84 + 28 + 56 + 126 + 84);
  m68k_jump_to(c, 0x006C90, 0x042686);
}

#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_05E970(struct cpu *c)
{
  SYNC(0x05E970);

  uint32_t object = c->a[0];
  uint32_t source = (uint32_t)(int32_t)(int16_t)level_scene_offset_source_object_read();
  uint16_t x = (uint16_t)(int16_t)(int8_t)rd8(source + offset_source_object_offset_x);
  wr16(object + object_slot_position_x, x);
  /* Read only now: the x store above may land on the source's offset bytes. */
  uint16_t y = (uint16_t)(int16_t)(int8_t)rd8(source + offset_source_object_offset_y);
  wr16(object + object_slot_position_y, y);

  c->a[1] = source;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  m68k_flags_move16(c, y);
  CHARGE(84 + 84 + 28 + 84 + 84 + 28 + 84 + 112);
  m68k_rts(c);
}

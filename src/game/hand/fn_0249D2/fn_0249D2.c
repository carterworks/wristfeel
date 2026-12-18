#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0249D2(struct cpu *c)
{
  SYNC(0x0249D2);

  uint32_t object = c->a[0];
  uint32_t row_offset = (uint32_t)object_slot_frame_read(object) * 2;
  c->d[0] = row_offset;
  uint16_t animation = rd16(frame_animation_offset_table + row_offset);
  object_slot_animation_write(object, animation);
  /* X comes from the add.w that doubled the frame byte, which never carries. */
  c->x = 0;
  m68k_flags_move16(c, animation);

  CHARGE(28 + 84 + 28 + 154 + 112);
  m68k_rts(c);
}

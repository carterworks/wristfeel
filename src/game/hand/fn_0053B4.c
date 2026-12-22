#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0053B4(struct cpu *c)
{
  SYNC(0x0053B4);

  uint32_t object = c->a[0];
  uint32_t free_head = object_list_heads + object_list_heads_layout_free;
  uint16_t next = object_slot_next_read(object);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | next;
  CHARGE(84);
  if (next == 0) {
    CHARGE(70);
  } else {
    c->a[6] = (uint32_t)(int32_t)(int16_t)next;
    object_slot_previous_write(c->a[6], object_slot_previous_read(object));
    CHARGE(56 + 28 + 140);
  }
  c->a[5] = (uint32_t)(int32_t)(int16_t)object_slot_previous_read(object);
  object_slot_next_write(c->a[5], object_slot_next_read(object));
  object_slot_next_write(object, rd16(free_head));
  wr16(free_head, (uint16_t)object);
  m68k_flags_move16(c, (uint16_t)object);
  CHARGE(84 + 140 + 140 + 84 + 112);
  m68k_rts(c);
}

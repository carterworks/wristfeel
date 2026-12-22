#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

static uint32_t object_pointer(uint16_t word)
{
  return (uint32_t)(int32_t)(int16_t)word;
}

void hand_00537A(struct cpu *c)
{
  SYNC(0x00537A);

  uint16_t free_slot = object_list_heads_layout_free_read(object_list_heads);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | free_slot;
  m68k_flags_move16(c, free_slot);
  if (free_slot == 0) {
    CHARGE(84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint32_t slot = object_pointer(free_slot);
  c->a[6] = slot;
  object_list_heads_layout_free_write(object_list_heads, (uint16_t)object_slot_next_read(slot));
  uint16_t first = (uint16_t)rd16(c->a[1]);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | first;
  object_slot_next_write(slot, first);
  m68k_flags_move16(c, first);
  CHARGE(84 + 56 + 28 + 140 + 56 + 84);
  if (first == 0) {
    CHARGE(70);
  } else {
    c->a[5] = object_pointer(first);
    object_slot_previous_write(c->a[5], (uint16_t)slot);
    m68k_flags_move16(c, (uint16_t)slot);
    CHARGE(56 + 28 + 84);
  }
  SYNC(0x005396);

  wr16(c->a[1], (uint16_t)slot);
  /* The list head acts as the next link of a pseudo slot that starts object_slot_next bytes before it. */
  c->a[5] = c->a[1] - object_slot_next;
  object_slot_previous_write(slot, (uint16_t)c->a[5]);
  wr32(slot, 0);
  object_slot_state_write(slot, 0);
  object_slot_status_write(slot, 0);
  object_slot_terrain_offset_write(slot, 0);
  uint16_t found = (uint16_t)~c->d[0];
  c->d[0] = (c->d[0] & 0xFFFF0000u) | found;
  m68k_flags_logic16(c, found);
  CHARGE(56 + 56 + 84 + 140 + 112 + 112 + 112 + 28 + 112);
  m68k_rts(c);
}

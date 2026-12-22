#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TRAIL_INDEX_MASK 7u

void hand_03C59E(struct cpu *c)
{
  SYNC(0x03C59E);

  uint16_t head = (uint16_t)((velocity_trail_head_read() + 1) & TRAIL_INDEX_MASK);
  velocity_trail_head_write(head);
  c->x = 0;

  uint32_t entry = (uint32_t)(int32_t)(int16_t)velocity_trail + head * velocity_trail_entry_size;
  uint16_t velocity_x = (uint16_t)object_slot_velocity_x_read(c->a[0]);
  wr16(entry + velocity_trail_entry_velocity_x, velocity_x);
  uint16_t velocity_y = (uint16_t)object_slot_velocity_y_read(c->a[0]);
  wr16(entry + velocity_trail_entry_velocity_y, velocity_y);

  c->a[2] = entry + velocity_trail_entry_velocity_y;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | velocity_y;
  m68k_flags_move16(c, velocity_y);
  CHARGE(56 + 56 + 28 + 56 + 56 + (42 + 28) + 56 + 84 + 56 + 84 + 56 + 112);
  m68k_rts(c);
}

#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ANGLE_STEP_SHIFT 3
#define MIRROR_BIT 0x80

void hand_02B7A6(struct cpu *c)
{
  SYNC(0x02B7A6);

  uint32_t object = c->a[0];
  uint8_t angle = rd8(object + object_slot_state_scratch_b);
  uint32_t entry_index = (uint32_t)angle >> ANGLE_STEP_SHIFT;
  c->d[0] = entry_index;
  uint8_t entry = rd8(angle_frame_and_mirror_table + entry_index);
  uint8_t frame = entry & ~MIRROR_BIT;
  c->d[1] = (c->d[1] & 0xFFFFFF00u) | frame;

  uint8_t flags = rd8(object + object_slot_flags) & ~MIRROR_BIT;
  wr8(object + object_slot_flags, flags);
  CHARGE(28 + 84 + 84 + 98 + 140 + 84 + 84 + 112);
  if (entry & MIRROR_BIT) {
    wr8(object + object_slot_flags, flags | MIRROR_BIT);
    CHARGE(56 + 140);
  } else {
    CHARGE(70);
  }

  wr8(object + object_slot_frame, frame);
  m68k_flags_move8(c, frame);
  /* X is the last bit lsr.w #3 shifted out: bit 2 of the angle byte. */
  c->x = (angle >> 2) & 1;
  m68k_rts(c);
}

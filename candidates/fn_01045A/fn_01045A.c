#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define BLINK_BIT 0x02

void hand_01045A(struct cpu *c)
{
  SYNC(0x01045A);

  uint32_t object = c->a[0];
  uint16_t blink_mask = object_slot_blink_mask_read(object);
  uint16_t blink_frame = (uint16_t)(frame_counter_read() & blink_mask);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | blink_mask;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | blink_frame;
  m68k_flags_logic16(c, blink_frame);

  uint8_t slot_flags = object_slot_flags_read(object);
  /* bset/bclr set Z from the bit's old value, which the logic helper cannot express; N stays from the and. */
  c->z = (uint8_t)((slot_flags & BLINK_BIT) == 0);
  if (blink_frame == 0) {
    object_slot_flags_write(object, (uint8_t)(slot_flags & ~BLINK_BIT));
    CHARGE(84 + 84 + 28 + 70 + 140 + 112);
  } else {
    object_slot_flags_write(object, (uint8_t)(slot_flags | BLINK_BIT));
    CHARGE(84 + 84 + 28 + 56 + 140 + 70 + 112);
  }
  m68k_rts(c);
}

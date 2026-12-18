#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STATE_STEP 4
#define NEXT_FRAME 1
#define MIRROR_BIT 0x80

void hand_0106D8(struct cpu *c)
{
  SYNC(0x0106D8);

  uint32_t object = c->a[0];
  uint8_t state = rd8(object + object_slot_state);
  wr8(object + object_slot_state, (uint8_t)(state + STATE_STEP));
  wr8(object + object_slot_frame, NEXT_FRAME);

  uint16_t velocity = object_slot_velocity_x_read(object);
  uint16_t doubled = (uint16_t)(velocity << 1);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | doubled;
  object_slot_velocity_x_write(object, doubled);
  /* X keeps the bit asl.w shifted out; the tests after it leave X alone. */
  c->x = velocity >> 15;

  uint8_t random_byte = rd8(random_value + random_value_layout_low_word_high_byte);
  m68k_flags_logic8(c, random_byte);
  if (random_byte & 0x80) {
    CHARGE(70 + 112 + 112 + 84 + 56 + 84 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint8_t flags = rd8(object + object_slot_flags);
  wr8(object + object_slot_flags, flags | MIRROR_BIT);
  c->z = (flags & MIRROR_BIT) == 0;
  CHARGE(70 + 112 + 112 + 84 + 56 + 84 + 84 + 56 + 140 + 112);
  m68k_rts(c);
}

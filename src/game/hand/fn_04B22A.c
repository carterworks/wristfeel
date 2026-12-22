#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_04B22A(struct cpu *c)
{
  SYNC(0x04B22A);

  uint16_t pair_index = paired_object_pair_index_read(c->a[0]);
  uint16_t slot_offset = (uint16_t)(pair_index + pair_index);
  /* lea of a short address: the register holds it sign-extended. */
  uint32_t slots = (uint32_t)(int32_t)(int16_t)paired_object_slots;
  uint32_t partner =
      (uint32_t)(int32_t)(int16_t)rd16(slots + (uint32_t)(int32_t)(int16_t)slot_offset);
  uint8_t partner_frame = rd8(partner + object_slot_frame);

  c->d[0] = (c->d[0] & 0xFFFF0000u) | slot_offset;
  c->a[1] = partner;
  m68k_flags_logic8(c, partner_frame);
  /* X survives from doubling the index: tst leaves X alone. */
  c->x = (uint8_t)(pair_index >> 15);
  CHARGE(84 + 28 + 56 + 98 + 84 + 112);
  m68k_rts(c);
}

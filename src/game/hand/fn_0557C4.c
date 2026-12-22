#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SET_REQUEST 0x80
#define BIT_NUMBER_MASK 0x7F
#define BYTE_BIT_COUNT 8

void hand_0557C4(struct cpu *c)
{
  SYNC(0x0557C4);

  uint32_t object = c->a[0];
  uint8_t operand = rd8(c->a[2]);
  c->a[2] += 1;
  uint8_t flags = rd8(object + object_slot_flags);
  CHARGE(70 + 56 + 112 + 140 + 112);

  uint8_t bit_number = operand;
  if (operand & SET_REQUEST) {
    bit_number = operand & BIT_NUMBER_MASK;
    m68k_flags_logic8(c, bit_number);
    CHARGE(56 + 56);
  } else {
    m68k_flags_move8(c, operand);
    CHARGE(70);
  }
  c->d[1] = (c->d[1] & 0xFFFFFF00u) | bit_number;

  uint8_t mask = (uint8_t)(1u << (bit_number % BYTE_BIT_COUNT));
  c->z = (flags & mask) == 0;
  if (operand & SET_REQUEST) {
    wr8(object + object_slot_flags, flags | mask);
  } else {
    wr8(object + object_slot_flags, flags & ~mask);
  }

  /* Pushing the continuation makes the rts resume the interpreter instead of returning. */
  c->a[7] -= 4;
  wr32(c->a[7], level_bytecode_continue_addr);

  m68k_rts(c);
}

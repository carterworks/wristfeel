#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define CALL_OPERAND_BYTES 2
#define STACK_ENTRY_BYTES 4

void hand_0C9D3E(struct cpu *c)
{
  SYNC(0x0C9D3E);

  uint32_t channel = c->a[5];
  uint8_t stack_top = rd8(channel + sound_channel_stack_pointer);
  uint32_t return_point = rd32(channel + stack_top);
  uint8_t popped = (uint8_t)(stack_top + STACK_ENTRY_BYTES);
  wr8(channel + sound_channel_stack_pointer, popped);

  c->a[4] = return_point + CALL_OPERAND_BYTES;
  c->d[0] = popped;
  m68k_flags_add8(c, STACK_ENTRY_BYTES, stack_top, popped);
  m68k_flags_move8(c, popped);

  CHARGE(70 + 28 + 84 + 126 + 56 + 28 + 84 + 112);
  m68k_rts(c);
}

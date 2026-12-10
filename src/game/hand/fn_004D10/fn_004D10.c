#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LOW_14_BITS 0x3FFFu
#define WRITE_COMMAND_BIT 0x4000u

void hand_004D10(struct cpu *c)
{
  SYNC(0x004D10);

  uint32_t address = c->d[0] & 0xFFFFu;
  uint32_t first_word = (address & LOW_14_BITS) | WRITE_COMMAND_BIT;
  uint32_t second_word = address >> 14;
  uint32_t command = (first_word << 16) | second_word;

  c->d[0] = command;
  /* X is always clear here: the lsr.w #2 shifts out a bit that is zero. */
  c->x = 0;
  m68k_flags_move32(c, command);
  CHARGE(448);
  m68k_rts(c);
}

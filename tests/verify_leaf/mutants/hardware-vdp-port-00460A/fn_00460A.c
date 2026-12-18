#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define VRAM_WRITE_COMMAND 0x4000u
#define VRAM_ADDRESS_LOW_MASK 0x3FFFu
#define VRAM_ADDRESS_HIGH_SHIFT 14
#define VRAM_ADDRESS_HIGH_MASK 0x3u

void hand_00460A(struct cpu *c)
{
  SYNC(0x00460A);

  uint32_t vram_address = c->d[0] & 0xFFFFu;
  uint32_t first_word = VRAM_WRITE_COMMAND | (vram_address & VRAM_ADDRESS_LOW_MASK);
  uint32_t second_word = (vram_address >> VRAM_ADDRESS_HIGH_SHIFT) & VRAM_ADDRESS_HIGH_MASK;
  uint32_t command = (first_word << 16) | second_word;

  c->d[1] = command;
  wr32(c->a[6], command);
  m68k_flags_move32(c, command);
  /* X survives the flag helper: lsl.l #2 is the last instruction that sets it, and the bit it shifts out is always 0. */
  c->x = 0;
  CHARGE(518);
  m68k_rts(c);
}

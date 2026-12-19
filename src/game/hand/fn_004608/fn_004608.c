#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TILE_SHIFT 5

void hand_004608(struct cpu *c)
{
  SYNC(0x004608);
  uint16_t tile = (uint16_t)c->d[0];
  uint16_t address = (uint16_t)(tile << TILE_SHIFT);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | address;
  m68k_flags_logic16(c, address);
  /* asl: X and C take the last bit shifted out, V is set when the bits shifted through the sign differ. */
  c->x = c->c = (uint8_t)((tile >> 11) & 1u);
  c->v = (uint8_t)((tile & 0xFC00u) != 0 && (tile & 0xFC00u) != 0xFC00u);
  CHARGE(42 + 70);
  m68k_jump_to(c, 0x00460A, 0x004608);
}

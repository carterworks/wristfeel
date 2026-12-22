#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define INSIDE 0
#define OUTSIDE 1

void hand_027BAC(struct cpu *c)
{
  SYNC(0x027BAC);

  uint32_t object = c->a[0];
  /* lea of an absolute short address sign-extends it, so a1 carries the high byte. */
  uint32_t player = (uint32_t)(int32_t)(int16_t)player_object;
  c->a[1] = player;
  uint16_t player_x = player_object_layout_x_read(player);
  uint32_t entry_offset =
      (uint32_t)rd8(object + routine_488_object_range_index) * player_x_range_size;
  c->d[1] = entry_offset;
  uint32_t range = routine_488_player_x_range_table + entry_offset;
  c->a[2] = range;
  /* lsl.w #2 of a byte shifts out only zero bits, so X is clear. */
  c->x = 0;
  CHARGE(56 + 84 + 84 + 28 + 84 + 42 + 28 + 56);

  uint16_t result = INSIDE;
  uint16_t lowest = rd16(range + player_x_range_left_x);
  m68k_flags_cmp16(c, lowest, player_x, (uint16_t)(player_x - lowest));
  CHARGE(56);
  if ((int16_t)player_x < (int16_t)lowest) {
    result = OUTSIDE;
    CHARGE(70);
  } else {
    uint16_t highest = rd16(range + player_x_range_right_x);
    m68k_flags_cmp16(c, highest, player_x, (uint16_t)(player_x - highest));
    CHARGE(56 + 84);
    if ((int16_t)player_x > (int16_t)highest) {
      result = OUTSIDE;
      CHARGE(70);
    } else {
      CHARGE(56);
    }
  }
  c->d[0] = (c->d[0] & 0xFFFF0000u) | result;
  m68k_flags_move16(c, result);
  CHARGE(56 + 112);
  m68k_rts(c);
}

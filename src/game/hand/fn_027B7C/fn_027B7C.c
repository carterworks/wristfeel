#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define EVERY_8_FRAMES_MASK 7
#define TRAIL_PAIRS 4

void hand_027B7C(struct cpu *c)
{
  SYNC(0x027B7C);

  uint16_t phase = frame_counter_read() & EVERY_8_FRAMES_MASK;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | phase;
  m68k_flags_logic16(c, phase);
  if (phase != 0) {
    CHARGE(84 + 56 + 70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(84 + 56 + 56);

  SYNC(0x027B86);
  /* movea.w and lea of absolute short addresses sign-extend them into the high byte. */
  c->a[1] = (uint32_t)(int32_t)(int16_t)scene_3_player_trail;
  c->a[2] = (uint32_t)(int32_t)(int16_t)player_object;
  uint32_t pair = c->a[1];
  for (int shifted = 1; shifted < TRAIL_PAIRS; shifted++) {
    wr32(pair, rd32(pair + position_pair_size));
    pair += position_pair_size;
  }
  position_pair_x_write(pair, player_object_layout_x_read(c->a[2]));
  uint16_t player_y = player_object_layout_y_read(c->a[2]);
  position_pair_y_write(pair, player_y);
  m68k_flags_move16(c, player_y);
  CHARGE(56 + 56 + 168 + 196 + 196 + 140 + 140 + 112);
  m68k_rts(c);
}

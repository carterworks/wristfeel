#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STARTED_BIT 0x80u
#define DRAW_SKIP_BIT 0x02u
#define OVERLAY_TILE_BASE 0x403B
#define OVERLAY_SCREEN_X 0xC0
#define OVERLAY_SCREEN_Y 0x94
#define WIDE_MODE 0x4C
#define WIDE_SCREEN_X 0x120
#define WIDE_SCREEN_Y 0x148

void hand_01E852(struct cpu *c)
{
  SYNC(0x01E852);

  uint32_t object = c->a[0];
  uint8_t state = rd8(object + object_slot_state);
  wr8(object + object_slot_state, (uint8_t)(state | STARTED_BIT));
  /* bset leaves N, V and C alone and sets Z from the old bit. */
  c->z = (uint8_t)((state & STARTED_BIT) == 0);
  if (state & STARTED_BIT) {
    CHARGE(140 + 70 + 84);
    m68k_jump_to(c, 0x005324, 0x01E89E);
  }

  object_slot_script_write(object, screen_overlay_sprite_script);
  object_slot_flags_write(object, (uint8_t)(object_slot_flags_read(object) & ~DRAW_SKIP_BIT));
  object_slot_layer_write(object, 0);
  object_slot_tile_base_write(object, OVERLAY_TILE_BASE);
  c->a[1] = 0xFFFF0000u | player_object;
  m68k_flags_move16(c, OVERLAY_TILE_BASE);
  CHARGE(140 + 56 + 168 + 140 + 112 + 112 + 56);

  SYNC(0x01E878);
  object_slot_frame_write(object, 0);
  object_slot_screen_x_write(object, OVERLAY_SCREEN_X);
  object_slot_screen_y_write(object, OVERLAY_SCREEN_Y);
  uint16_t mode = game_mode_read();
  m68k_flags_cmp16(c, WIDE_MODE, mode, (uint16_t)(mode - WIDE_MODE));
  if (mode != WIDE_MODE) {
    CHARGE(112 + 112 + 112 + 112 + 70 + 84);
    m68k_jump_to(c, 0x005324, 0x01E89E);
  }
  object_slot_screen_x_write(object, WIDE_SCREEN_X);
  object_slot_screen_y_write(object, WIDE_SCREEN_Y);
  m68k_flags_move16(c, WIDE_SCREEN_Y);
  CHARGE(112 + 112 + 112 + 112 + 56 + 112 + 112 + 84);
  m68k_jump_to(c, 0x005324, 0x01E89E);
}

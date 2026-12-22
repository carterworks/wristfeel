#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEXT_STATE_STEP 4
#define DISMISSED 0xFF
#define TWO_LINES_WORDS 32
#define ONE_LINE_WORDS 16
#define FADE_STEPS 0x0F

static int count_down_d7(struct cpu *c)
{
  uint16_t remaining = (uint16_t)(c->d[7] - 1);
  c->d[7] = (c->d[7] & 0xFFFF0000u) | remaining;
  return remaining != 0xFFFFu;
}

void hand_0581AE(struct cpu *c)
{
  SYNC(0x0581AE);

  uint8_t state = level_object_state_read(c->a[0]);
  uint8_t next_state = (uint8_t)(state + NEXT_STATE_STEP);
  level_object_state_write(c->a[0], next_state);
  m68k_flags_add8(c, NEXT_STATE_STEP, state, next_state);
  level_scene_dismiss_flag_write(DISMISSED);

  c->a[1] = level_scene_palette;
  c->a[2] = (uint32_t)(int32_t)(int16_t)palette_saved_copy;
  c->a[3] = level_scene_saved_palette;
  c->d[7] = TWO_LINES_WORDS - 1;
  m68k_flags_move32(c, c->d[7]);
  CHARGE(70 + 112 + 112 + 84 + 56 + 84 + 28);

  int more;
  do {
    SYNC(0x0581D6);
    uint32_t current_colour = c->a[2] - (palette_saved_copy - palette_buffer);
    uint16_t saved = (uint16_t)rd16(current_colour);
    wr16(c->a[3], saved);
    c->a[3] += 2;
    uint16_t loaded = (uint16_t)rd16(c->a[1]);
    c->a[1] += 2;
    wr16(c->a[2], loaded);
    c->a[2] += 2;
    m68k_flags_move16(c, loaded);
    more = count_down_d7(c);
    CHARGE(112 + 84);
    if (more)
      CHARGE(70);
    else
      CHARGE(98);
  } while (more);

  c->a[1] = (uint32_t)(int32_t)(int16_t)(palette_buffer + palette_line_layout_size);
  c->d[7] = ONE_LINE_WORDS - 1;
  m68k_flags_move32(c, c->d[7]);
  CHARGE(56 + 28);

  do {
    SYNC(0x0581E6);
    uint16_t colour = (uint16_t)rd16(c->a[1]);
    c->a[1] += 2;
    wr16(c->a[2], colour);
    c->a[2] += 2;
    m68k_flags_move16(c, colour);
    more = count_down_d7(c);
    CHARGE(84);
    if (more)
      CHARGE(70);
    else
      CHARGE(98);
  } while (more);

  wr16(c->a[0] + level_scene_object_steps_left, FADE_STEPS);
  wr16(c->a[0] + level_scene_object_timer, 0);
  m68k_flags_move16(c, 0);
  CHARGE(112 + 112 + 112);
  m68k_rts(c);
}

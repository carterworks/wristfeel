#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define GAME_MODE_DEMO 0x4C

void hand_0081B4(struct cpu *c)
{
  SYNC(0x0081B4);

  demo_input_offset_write(0);
  demo_input_timer_write(0);
  uint16_t mode = game_mode_read();
  m68k_flags_cmp16(c, GAME_MODE_DEMO, mode, (uint16_t)(mode - GAME_MODE_DEMO));
  if (mode != GAME_MODE_DEMO) {
    CHARGE(112 + 112 + 112 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint32_t script_table = demo_input_script_table;
  uint8_t pal = is_pal_read();
  m68k_flags_logic8(c, pal);
  uint32_t clocks = 112 + 112 + 112 + 56 + 56 + 84;
  if (pal) {
    script_table = pal_demo_input_script_table;
    clocks += 56 + 56;
  } else {
    clocks += 70;
  }
  c->a[1] = script_table;
  CHARGE(clocks);

  SYNC(0x0081D6);
  uint16_t entry_offset = (uint16_t)(scene_select_index_read() << 2);
  c->d[0] = entry_offset;
  /* lsl.w #2 of a zero-extended byte shifts out bit 14, always 0, into X. */
  c->x = 0;
  uint32_t script = rd32(script_table + entry_offset);
  c->a[1] = script;
  uint8_t first_delay = rd8(script + demo_input_record_frames);
  demo_input_timer_write(first_delay);
  m68k_flags_move8(c, first_delay);
  CHARGE(28 + 84 + 70 + 126 + 140 + 112);
  m68k_rts(c);
}

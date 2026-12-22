#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LOWEST_VISIBLE_SCREEN_Y 0xE0
#define PHASE_MASK 0x03
#define CHOICE_BIT 0x01
#define PALETTE_LONGS 16
#define LONG_BYTES 4

void hand_01200E(struct cpu *c)
{
  SYNC(0x01200E);

  uint16_t screen_y = kill_line_screen_y_read();
  m68k_flags_cmp16(c, LOWEST_VISIBLE_SCREEN_Y, screen_y,
                   (uint16_t)(screen_y - LOWEST_VISIBLE_SCREEN_Y));
  if ((int16_t)screen_y >= LOWEST_VISIBLE_SCREEN_Y) {
    CHARGE(112 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint8_t phase = sprite_list2_phase_timer_read();
  uint8_t counted = (uint8_t)(phase + 1);
  sprite_list2_phase_timer_write(counted);
  m68k_flags_add8(c, 1, phase, counted);
  uint8_t masked = counted & PHASE_MASK;
  sprite_list2_phase_timer_write(masked);
  m68k_flags_logic8(c, masked);
  CHARGE(112 + 56 + 112 + 140);
  if (masked != 0) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  uint32_t source = kill_line_palette_even_table;
  uint8_t choice = kill_line_palette_choice_read();
  kill_line_palette_choice_write(choice ^ CHOICE_BIT);
  c->z = (uint8_t)((choice & CHOICE_BIT) == 0);
  CHARGE(56 + 84 + 140);
  if (choice & CHOICE_BIT) {
    source = kill_line_palette_odd_table;
    CHARGE(56 + 84);
  } else {
    CHARGE(70);
  }
  c->a[0] = source;
  c->a[1] = (uint32_t)(int16_t)hint_palette_buffer;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | (PALETTE_LONGS - 1);
  m68k_flags_move16(c, PALETTE_LONGS - 1);
  CHARGE(56 + 56);

  for (;;) {
    SYNC(0x01203E);
    uint32_t value = rd32(c->a[0]);
    c->a[0] += LONG_BYTES;
    wr32(c->a[1], value);
    c->a[1] += LONG_BYTES;
    m68k_flags_move32(c, value);
    uint16_t remaining = (uint16_t)(c->d[0] - 1);
    c->d[0] = (c->d[0] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFF) {
      CHARGE(140 + 98);
      break;
    }
    CHARGE(140 + 70);
  }
  CHARGE(112);
  m68k_rts(c);
}

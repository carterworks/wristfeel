#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PALETTE_REQUEST_BIT 0x01
#define CYCLE_MASK 0x7F
#define FOLLOW_PHASE 2
#define ALTERNATE_LINE_BIT 0x10
#define PALETTE_LINE_BYTES 0x20
#define LINE_LONGS 8

void hand_051D92(struct cpu *c)
{
  SYNC(0x051D92);

  uint8_t requests = scene_flags_read();
  scene_flags_write((uint8_t)(requests & ~PALETTE_REQUEST_BIT));
  c->z = (uint8_t)((requests & PALETTE_REQUEST_BIT) == 0);
  if (!(requests & PALETTE_REQUEST_BIT)) {
    CHARGE(140 + 70 + 112);
    m68k_rts(c);
    return;
  }
  uint16_t phase = (uint16_t)(frame_counter_read() & CYCLE_MASK);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | phase;
  int clocks = 0;
  clocks += 140 + 84 + 84 + 56;
  if (phase != 0) {
    m68k_flags_cmp16(c, FOLLOW_PHASE, phase, (uint16_t)(phase - FOLLOW_PHASE));
    if (phase != FOLLOW_PHASE) {
      clocks += 56 + 56 + 56 + 112;
      CHARGE(clocks);
      m68k_rts(c);
      return;
    }
    c->a[1] = palette_request_follow_table;
    clocks += 56 + 56 + 70 + 84 + 70;
  } else {
    c->a[1] = palette_request_start_tables;
    clocks += 70 + 84 + 112;
    uint8_t options = game_option_flags_read();
    c->z = (uint8_t)((options & ALTERNATE_LINE_BIT) == 0);
    if (options & ALTERNATE_LINE_BIT) {
      c->a[1] += PALETTE_LINE_BYTES;
      clocks += 84 + 56;
    } else {
      clocks += 70;
    }
  }
  c->a[2] = (uint32_t)(int32_t)(int16_t)palette_buffer;
  c->d[7] = LINE_LONGS - 1;
  m68k_flags_move32(c, LINE_LONGS - 1);
  clocks += 56 + 28;
  CHARGE(clocks);

  for (;;) {
    SYNC(0x051DD2);

    uint32_t colours = rd32(c->a[1]);
    wr32(c->a[2], colours);
    c->a[1] += 4;
    c->a[2] += 4;
    m68k_flags_move32(c, colours);
    uint16_t remaining = (uint16_t)((uint16_t)c->d[7] - 1);
    c->d[7] = (c->d[7] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFF) {
      CHARGE(140 + 98 + 112);
      m68k_rts(c);
      return;
    }
    CHARGE(140 + 70);
  }
}

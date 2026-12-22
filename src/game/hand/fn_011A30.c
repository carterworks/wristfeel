#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PAUSED_BIT 0x40
#define MOVING_UP_BIT 0x80
#define MODE_BITS 0xC0
#define PAUSE_COUNT_BITS 0x3F
#define FRAME_SKIP_BIT 0x02
#define MOVE_STEP 0x0000C000u
#define TOP_LIMIT 0x100
#define BOTTOM_LIMIT 0x200

void hand_011A30(struct cpu *c)
{
  SYNC(0x011A30);

  uint8_t flags = level_script_flags_read();
  if (flags & PAUSED_BIT) {
    uint8_t mode = (uint8_t)(flags & MODE_BITS);
    uint8_t count = (uint8_t)(flags & PAUSE_COUNT_BITS);
    m68k_flags_logic8(c, count);
    CHARGE(112 + 70 + 84 + 28 + 56 + 56 + 112);
    uint8_t frame_low = frame_counter_layout_low_byte_read(frame_counter);
    if (frame_low & FRAME_SKIP_BIT) {
      CHARGE(70);
    } else {
      uint8_t counted = (uint8_t)(count - 1);
      m68k_flags_sub8(c, 1, count, counted);
      count = counted;
      CHARGE(56 + 28);
      if (counted != 0) {
        CHARGE(70);
      } else {
        mode = (uint8_t)(mode & ~PAUSED_BIT);
        CHARGE(56 + 84);
      }
    }
    uint8_t updated = (uint8_t)(count | mode);
    c->d[1] = (c->d[1] & 0xFFFFFF00u) | mode;
    c->d[0] = (c->d[0] & 0xFFFFFF00u) | updated;
    level_script_flags_write(updated);
    m68k_flags_logic8(c, updated);
    CHARGE(28 + 84 + 112);
    m68k_rts(c);
    return;
  }

  c->d[3] = MOVE_STEP;
  CHARGE(112 + 56 + 84 + 112);
  if (flags & MOVING_UP_BIT) {
    c->d[3] = 0u - MOVE_STEP;
    m68k_flags_sub32(c, MOVE_STEP, 0, c->d[3]);
    CHARGE(56 + 42);
  } else {
    m68k_flags_move32(c, MOVE_STEP);
    c->z = 1;
    CHARGE(70);
  }

  SYNC(0x011A48);
  uint32_t position = rd32(scene_3_moving_y_fixed);
  uint32_t moved = position + c->d[3];
  wr32(scene_3_moving_y_fixed, moved);
  m68k_flags_add32(c, c->d[3], position, moved);
  uint16_t y = (uint16_t)rd16(scene_3_moving_y_fixed);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  wr16(gameplay_shared_value, y);
  m68k_flags_cmp16(c, TOP_LIMIT, y, (uint16_t)(y - TOP_LIMIT));
  CHARGE(168 + 84 + 84 + 56);
  if ((int16_t)y >= TOP_LIMIT) {
    m68k_flags_cmp16(c, BOTTOM_LIMIT, y, (uint16_t)(y - BOTTOM_LIMIT));
    CHARGE(56 + 56);
    if ((int16_t)y <= BOTTOM_LIMIT) {
      CHARGE(56 + 112);
      m68k_rts(c);
      return;
    }
  }
  CHARGE(70);
  uint8_t turned =
      (uint8_t)((level_script_flags_read() ^ MOVING_UP_BIT) | PAUSED_BIT | PAUSE_COUNT_BITS);
  level_script_flags_write((uint8_t)(level_script_flags_read() ^ MOVING_UP_BIT));
  level_script_flags_write((uint8_t)(level_script_flags_read() | PAUSED_BIT));
  level_script_flags_write(turned);
  m68k_flags_logic8(c, turned);
  CHARGE(140 + 140 + 140 + 112);
  m68k_rts(c);
}

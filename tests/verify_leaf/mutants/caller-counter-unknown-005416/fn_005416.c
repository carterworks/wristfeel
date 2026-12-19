#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MODE_BOTH 0
#define MODE_NONE 3
#define MODE_Y_ONLY_BIT 0x01
#define PLAYER_STATE_MASK 0x7F
#define STATE_KEEPS_OFFSET_A 0x0E
#define STATE_KEEPS_OFFSET_B 0x07
#define SCREEN_OFFSET 0x12

static uint32_t with_low_word(uint32_t reg, uint16_t value)
{
  return (reg & 0xFFFF0000u) | value;
}

void hand_005416(struct cpu *c)
{
  SYNC(0x005416);
  uint8_t mode = object_screen_update_mode_read();
  c->d[0] = mode;
  m68k_flags_move8(c, mode);
  unsigned clocks = 28;
  clocks += 112;
  if (mode == MODE_BOTH) {
    clocks += 70;
    uint8_t slot_number = 0;
    int slots_wrapped = 0;
    for (;;) {
      CHARGE(clocks);
      SYNC(0x005430);
      uint32_t slot = c->a[0];
      uint16_t handler = level_object_handler_read(slot);
      m68k_flags_move16(c, handler);
      clocks = 56;
      if (handler == 0) {
        clocks += 70;
      } else {
        c->d[1] = with_low_word(c->d[1], level_object_x_read(slot));
        c->d[2] = with_low_word(c->d[2], level_object_y_read(slot));
        uint8_t offset_enabled = object_screen_offset_enabled_read();
        m68k_flags_move8(c, offset_enabled);
        clocks += 56 + 84 + 84 + 112;
        if (offset_enabled == 0) {
          clocks += 70;
        } else {
          CHARGE(clocks + 56);
          SYNC(0x005444);
          slot = c->a[0];
          uint8_t player_state = (uint8_t)(player_object_layout_state_read(player_object) & PLAYER_STATE_MASK);
          c->d[0] = player_state;
          m68k_flags_cmp8(c, STATE_KEEPS_OFFSET_A, player_state, (uint8_t)(player_state - STATE_KEEPS_OFFSET_A));
          clocks = 28 + 84 + 56;
          if (player_state == STATE_KEEPS_OFFSET_A) {
            clocks += 70;
          } else {
            m68k_flags_cmp8(c, STATE_KEEPS_OFFSET_B, player_state, (uint8_t)(player_state - STATE_KEEPS_OFFSET_B));
            clocks += 56 + 56;
            if (player_state == STATE_KEEPS_OFFSET_B) {
              clocks += 70;
            } else {
              c->d[1] = with_low_word(c->d[1], (uint16_t)((uint16_t)c->d[1] - SCREEN_OFFSET));
              c->d[2] = with_low_word(c->d[2], (uint16_t)((uint16_t)c->d[2] - SCREEN_OFFSET));
              clocks += 56 + 56 + 56;
            }
          }
        }
        uint16_t x = (uint16_t)c->d[1];
        uint16_t screen_x = (uint16_t)(x - (uint16_t)c->d[5]);
        c->d[1] = with_low_word(c->d[1], screen_x);
        uint16_t y = (uint16_t)c->d[2];
        uint16_t screen_y = (uint16_t)(y - (uint16_t)c->d[6]);
        c->d[2] = with_low_word(c->d[2], screen_y);
        m68k_flags_sub16(c, (uint16_t)c->d[6], y, screen_y);
        if (!slots_wrapped)
          level_object_screen_x_write(slot, screen_x);
        level_object_screen_y_write(slot, screen_y);
        clocks += 28 + 28 + 70 + 70;
      }
      c->a[0] += level_object_size;
      slot_number++;
      if (slot_number == 0)
        slots_wrapped = 1;
      uint16_t remaining = (uint16_t)(c->d[7] - 1u);
      c->d[7] = with_low_word(c->d[7], remaining);
      clocks += 56;
      if (remaining == 0xFFFFu) {
        CHARGE(clocks + 98 + 112);
        m68k_rts(c);
        return;
      }
      clocks += 70;
    }
  }
  m68k_flags_cmp8(c, MODE_NONE, mode, (uint8_t)(mode - MODE_NONE));
  clocks += 56 + 56;
  if (mode == MODE_NONE) {
    CHARGE(clocks + 70 + 112);
    m68k_rts(c);
    return;
  }
  c->z = (uint8_t)((mode & MODE_Y_ONLY_BIT) == 0);
  clocks += 56 + 70;
  if (mode & MODE_Y_ONLY_BIT) {
    clocks += 70;
    for (;;) {
      CHARGE(clocks);
      SYNC(0x005472);
      uint32_t slot = c->a[0];
      uint16_t handler = level_object_handler_read(slot);
      m68k_flags_move16(c, handler);
      clocks = 56;
      if (handler == 0) {
        clocks += 70;
      } else {
        uint16_t y = level_object_y_read(slot);
        uint16_t screen_y = (uint16_t)(y - (uint16_t)c->d[6]);
        c->d[2] = with_low_word(c->d[2], screen_y);
        m68k_flags_sub16(c, (uint16_t)c->d[6], y, screen_y);
        level_object_screen_y_write(slot, screen_y);
        m68k_flags_move16(c, screen_y);
        clocks += 56 + 84 + 28 + 84;
      }
      c->a[0] += level_object_size;
      uint16_t remaining = (uint16_t)(c->d[7] - 1u);
      c->d[7] = with_low_word(c->d[7], remaining);
      clocks += 56;
      if (remaining == 0xFFFFu) {
        CHARGE(clocks + 98 + 112);
        m68k_rts(c);
        return;
      }
      clocks += 70;
    }
  }
  clocks += 56 + 70;
  for (;;) {
    CHARGE(clocks);
    SYNC(0x00548A);
    uint32_t slot = c->a[0];
    uint16_t handler = level_object_handler_read(slot);
    m68k_flags_move16(c, handler);
    clocks = 56;
    if (handler == 0) {
      clocks += 70;
    } else {
      uint16_t x = level_object_x_read(slot);
      uint16_t screen_x = (uint16_t)(x - (uint16_t)c->d[5]);
      c->d[1] = with_low_word(c->d[1], screen_x);
      m68k_flags_sub16(c, (uint16_t)c->d[5], x, screen_x);
      level_object_screen_x_write(slot, screen_x);
      m68k_flags_move16(c, screen_x);
      clocks += 56 + 84 + 28 + 84;
    }
    c->a[0] += level_object_size;
    uint16_t remaining = (uint16_t)(c->d[7] - 1u);
    c->d[7] = with_low_word(c->d[7], remaining);
    clocks += 56;
    if (remaining == 0xFFFFu) {
      CHARGE(clocks + 98 + 112);
      m68k_rts(c);
      return;
    }
    clocks += 70;
  }
}

#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAST_BYTE_VALUE 0xFF
#define PIXEL_BITS 4
#define PIXEL_MASK 0x0F

static uint32_t with_low_word(uint32_t reg, uint16_t low_word)
{
  return (reg & 0xFFFF0000u) | low_word;
}

static uint32_t with_low_byte(uint32_t reg, uint8_t low_byte)
{
  return (reg & 0xFFFFFF00u) | low_byte;
}

void hand_062186(struct cpu *c)
{
  SYNC(0x062186);

  uint32_t remap_table = c->a[3];
  c->a[7] -= 4;
  wr32(c->a[7], remap_table);
  c->d[6] = 0;
  c->d[4] = with_low_word(c->d[4], LAST_BYTE_VALUE);
  m68k_flags_move16(c, LAST_BYTE_VALUE);
  CHARGE(84 + 28 + 56);

  for (;;) {
    SYNC(0x06218E);

    uint16_t byte_value = (uint16_t)c->d[6];
    uint8_t left_pixel = (uint8_t)((byte_value & 0xFF) >> PIXEL_BITS);
    uint8_t right_pixel = (uint8_t)(byte_value & PIXEL_MASK);
    uint8_t left_colour = rd8(c->a[2] + left_pixel);
    uint8_t right_colour = rd8(c->a[2] + right_pixel);
    uint8_t remapped = (uint8_t)((left_colour << PIXEL_BITS) | right_colour);
    c->d[0] = with_low_byte(c->d[0], remapped);
    c->d[5] = right_pixel;
    wr8(c->a[3], remapped);
    c->a[3] += 1;
    uint16_t next_value = (uint16_t)(byte_value + 1);
    c->d[6] = with_low_word(c->d[6], next_value);
    m68k_flags_add16(c, 1, byte_value, next_value);
    m68k_flags_cmp16(c, LAST_BYTE_VALUE, next_value, (uint16_t)(next_value - LAST_BYTE_VALUE));
    int iteration_clocks = 0;
    iteration_clocks += 28 + 28 + 98 + 98 + 98 + 28 + 56 + 98 + 56 + 28 + 28;
    if ((int16_t)next_value > LAST_BYTE_VALUE) {
      iteration_clocks += 56 + 84;
      CHARGE(iteration_clocks);
      break;
    }
    iteration_clocks += 70;
    CHARGE(iteration_clocks);
  }
  c->a[3] = rd32(c->a[7]);
  c->a[7] += 4;

  for (;;) {
    SYNC(0x0621AE);

    uint8_t pixel_pair = rd8(c->a[1]);
    c->d[5] = with_low_byte(c->d[5], pixel_pair);
    uint8_t remapped = rd8(c->a[3] + pixel_pair);
    wr8(c->a[1], remapped);
    c->a[1] += 1;
    m68k_flags_move8(c, remapped);
    uint16_t remaining = (uint16_t)((uint16_t)c->d[7] - 1);
    c->d[7] = with_low_word(c->d[7], remaining);
    if (remaining == 0xFFFF) {
      CHARGE(56 + 126 + 98 + 112);
      m68k_rts(c);
      return;
    }
    CHARGE(56 + 126 + 70);
  }
}

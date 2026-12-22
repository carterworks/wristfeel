#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FACTOR_SHIFT 8
#define COLUMN_STRIDE 4
#define PLANE_B_WORD 2

static int multiply_extra_clocks(uint16_t factor)
{
  uint32_t bit_changes = (((uint32_t)factor << 1) ^ factor) & 0xFFFFu;
  int changes = 0;
  for (; bit_changes != 0; bit_changes &= bit_changes - 1)
    changes++;
  return 2 * changes * 7;
}

static int next_band(struct cpu *c)
{
  c->d[3] = (c->d[3] & 0xFFFF0000u) | (uint16_t)c->d[0];
  uint16_t columns_less_one = vscroll_band_row_columns_less_one_read(c->a[1]);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | columns_less_one;
  m68k_flags_move16(c, columns_less_one);
  c->a[1] += vscroll_band_row_factor;
  return (int16_t)columns_less_one >= 0;
}

static int scale_by_band_factor(struct cpu *c)
{
  uint32_t row = c->a[1] - vscroll_band_row_factor;
  uint16_t factor = vscroll_band_row_factor_read(row);
  c->a[1] = row + vscroll_band_row_size;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | factor;
  int32_t product = (int32_t)(int16_t)c->d[3] * (int32_t)(int16_t)factor;
  uint32_t scroll = (uint32_t)(product >> FACTOR_SHIFT);
  c->d[3] = scroll;
  c->n = (uint8_t)(scroll >> 31);
  c->z = (uint8_t)(scroll == 0);
  c->v = 0;
  c->x = c->c = (uint8_t)(((uint32_t)product >> (FACTOR_SHIFT - 1)) & 1);
  return multiply_extra_clocks(factor);
}

static int store_column(struct cpu *c)
{
  uint16_t scroll = (uint16_t)c->d[3];
  wr16(c->a[0], scroll);
  m68k_flags_move16(c, scroll);
  c->a[0] += COLUMN_STRIDE;
  uint16_t remaining = (uint16_t)(c->d[1] - 1);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | remaining;
  return remaining != 0xFFFFu;
}

void hand_00B6C6(struct cpu *c)
{
  SYNC(0x00B6C6);
  uint16_t camera = rd16(camera_y);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | camera;
  m68k_flags_move16(c, camera);
  c->a[0] = (uint32_t)(int32_t)(int16_t)column_vscroll_table;
  c->a[1] = plane_a_vscroll_band_table;
  CHARGE(84 + 56 + 84);

  for (;;) {
    SYNC(0x00B6D4);
    int has_band = next_band(c);
    if (!has_band) {
      CHARGE(28 + 56 + 70);
      break;
    }
    int multiply_extra = scale_by_band_factor(c);
    CHARGE(28 + 56 + 56 + 56 + 266 + multiply_extra + 56 + 112);
    for (;;) {
      SYNC(0x00B6E0);
      if (!store_column(c)) {
        CHARGE(56 + 112 + 98 + 70);
        break;
      }
      CHARGE(56 + 112 + 70);
    }
  }

  c->a[0] = (uint32_t)(int32_t)(int16_t)(column_vscroll_table + PLANE_B_WORD);
  c->a[1] = plane_b_vscroll_band_table;
  CHARGE(56 + 84);
  for (;;) {
    SYNC(0x00B6F8);
    int has_band = next_band(c);
    if (!has_band) {
      CHARGE(28 + 56 + 70 + 112);
      m68k_rts(c);
      return;
    }
    int multiply_extra = scale_by_band_factor(c);
    CHARGE(28 + 56 + 56 + 56 + 266 + multiply_extra + 56 + 112);
    for (;;) {
      SYNC(0x00B704);
      if (!store_column(c)) {
        CHARGE(56 + 112 + 98 + 70);
        break;
      }
      CHARGE(56 + 112 + 70);
    }
  }
}

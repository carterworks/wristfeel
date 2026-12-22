#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define OFFSET_LINES 32
#define REPEATED_LINES 0xD0
#define REPEAT_PERIOD_LINES 16
#define WORK_RAM_BANK 0x00FF0000u

static uint32_t dbf_decrement(uint32_t counter)
{
  return (counter & 0xFFFF0000u) | (uint16_t)(counter - 1u);
}

static void charge_dbf(struct cpu *c, uint32_t counter)
{
  if ((uint16_t)counter != 0xFFFFu)
    CHARGE(70);
  else
    CHARGE(98);
}

void hand_014F2A(struct cpu *c)
{
  SYNC(0x014F2A);

  uint16_t offsets_low = rd16(c->a[3] + scanline_scroll_band_line_offsets);
  c->d[2] = ((c->d[2] & 0xFFFF0000u) | offsets_low) | WORK_RAM_BANK;
  c->a[4] = c->d[2];
  c->d[7] = (c->d[7] & 0xFFFF0000u) | (OFFSET_LINES - 1);
  m68k_flags_move16(c, OFFSET_LINES - 1);
  CHARGE(70 + 84 + 112 + 28 + 56);

  uint16_t plane_a = (uint16_t)c->d[6];
  for (int line = 0; line < OFFSET_LINES; line++) {
    SYNC(0x015332);
    uint16_t offset = rd16(c->a[4]);
    c->a[4] += 2;
    c->d[1] = (c->d[1] & 0xFFFF0000u) | offset;
    uint32_t entry = c->a[1];
    scanline_scroll_entry_plane_a_write(entry, plane_a);
    uint16_t plane_b = scanline_scroll_entry_plane_b_read(entry);
    uint16_t moved = (uint16_t)(plane_b + offset);
    scanline_scroll_entry_plane_b_write(entry, moved);
    m68k_flags_add16(c, offset, plane_b, moved);
    c->a[1] += scanline_scroll_entry_size;
    c->d[7] = dbf_decrement(c->d[7]);
    CHARGE(56 + 56 + 84);
    charge_dbf(c, c->d[7]);
  }

  c->d[7] = (c->d[7] & 0xFFFF0000u) | (REPEATED_LINES - 1);
  m68k_flags_move16(c, REPEATED_LINES - 1);
  CHARGE(56);
  for (int line = 0; line < REPEATED_LINES; line++) {
    SYNC(0x015340);
    uint32_t earlier = c->a[1] - REPEAT_PERIOD_LINES * scanline_scroll_entry_size;
    uint16_t plane_a_copy = scanline_scroll_entry_plane_a_read(earlier);
    uint16_t plane_b_copy = scanline_scroll_entry_plane_b_read(earlier);
    c->d[1] = (c->d[1] & 0xFFFF0000u) | plane_a_copy;
    c->d[2] = (c->d[2] & 0xFFFF0000u) | plane_b_copy;
    scanline_scroll_entry_plane_a_write(c->a[1], plane_a_copy);
    scanline_scroll_entry_plane_b_write(c->a[1], plane_b_copy);
    m68k_flags_move16(c, plane_b_copy);
    c->a[1] += scanline_scroll_entry_size;
    c->d[7] = dbf_decrement(c->d[7]);
    CHARGE(84 + 84 + 56 + 56);
    charge_dbf(c, c->d[7]);
  }
  CHARGE(112);
  m68k_rts(c);
}

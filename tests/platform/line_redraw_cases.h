#ifndef LINE_REDRAW_CASES_H
#define LINE_REDRAW_CASES_H

#define LR_LINE 213
#define LR_START(line) (((line) + 38) % 262) * 3420
#define LR_INIT_USED 0x0642u
#define LR_NEW_USED 0x0C24u
#define LR_NEW_USED2 0x0E46u
#define LR_INIT_BORDER 0x0842u
#define LR_NEW_BORDER 0x0A52u
#define LR_NEW_BORDER2 0x0E6Au
#define LR_NEW_UNUSED 0x0628u
#define LR_NEW_UNUSED2 0x0E6Au

enum lr_kind { LR_DATA = 0, LR_REG7 = 1, LR_VRAM = 2, LR_REG = 3, LR_RENDER = 4, LR_SETLINE = 5 };

struct lr_write {
  int offset;
  int kind;
  unsigned addr;
  unsigned value;
};

struct lr_case {
  const char *name;
  int frame;
  int row;
  int display_on;
  int h32;
  int shadow;
  int left_blank;
  int writes;
  const struct lr_write *events;
};

struct lr_pair {
  const char *no_recolour;
  const char *sibling;
};

static const struct lr_write lr_state_remembered[] = {
  { 10, LR_VRAM, 0x0680, 0x0000 },
  { 100, LR_DATA, 0x0022, LR_NEW_USED }
};
static const struct lr_write lr_inside_used[] = {
  { 88, LR_DATA, 0x0022, LR_NEW_USED }
};
static const struct lr_write lr_inside_border[] = {
  { 88, LR_DATA, 0x001E, LR_NEW_BORDER }
};
static const struct lr_write lr_last_inside[] = {
  { 860, LR_DATA, 0x0022, LR_NEW_USED }
};
static const struct lr_write lr_first_outside[] = {
  { 861, LR_DATA, 0x0022, LR_NEW_USED }
};
static const struct lr_write lr_equal[] = {
  { 20, LR_SETLINE, 0, 224 },
  { 88, LR_DATA, 0x0022, LR_NEW_USED },
  { 20, LR_SETLINE, 0, LR_LINE },
  { 88, LR_DATA, 0x0022, LR_NEW_USED }
};
static const struct lr_write lr_equal_changed[] = {
  { 20, LR_SETLINE, 0, 224 },
  { 88, LR_DATA, 0x0022, LR_NEW_USED },
  { 20, LR_SETLINE, 0, LR_LINE },
  { 88, LR_DATA, 0x0022, LR_NEW_USED2 }
};
static const struct lr_write lr_ignored_bits[] = {
  { 20, LR_SETLINE, 0, 224 },
  { 88, LR_DATA, 0x0022, LR_NEW_USED },
  { 20, LR_SETLINE, 0, LR_LINE },
  { 88, LR_DATA, 0x0022, LR_NEW_USED | 1u }
};
static const struct lr_write lr_changed_bit[] = {
  { 20, LR_SETLINE, 0, 224 },
  { 88, LR_DATA, 0x0022, LR_NEW_USED },
  { 20, LR_SETLINE, 0, LR_LINE },
  { 88, LR_DATA, 0x0022, LR_NEW_USED | 2u }
};
static const struct lr_write lr_unused[] = {
  { 88, LR_DATA, 0x001C, LR_NEW_USED }
};
static const struct lr_write lr_two[] = {
  { 100, LR_DATA, 0x0022, LR_NEW_USED },
  { 200, LR_DATA, 0x0022, LR_NEW_USED2 }
};
static const struct lr_write lr_fifo_inside[] = {
  { 700, LR_DATA, 0x001C, LR_NEW_UNUSED },
  { 700, LR_DATA, 0x001C, LR_NEW_UNUSED },
  { 700, LR_DATA, 0x001C, LR_NEW_UNUSED },
  { 700, LR_DATA, 0x001C, LR_NEW_UNUSED },
  { 700, LR_DATA, 0x0022, LR_NEW_USED }
};
static const struct lr_write lr_fifo_outside[] = {
  { 850, LR_DATA, 0x001C, LR_NEW_UNUSED },
  { 850, LR_DATA, 0x001C, LR_NEW_UNUSED },
  { 850, LR_DATA, 0x001C, LR_NEW_UNUSED },
  { 850, LR_DATA, 0x001C, LR_NEW_UNUSED },
  { 850, LR_DATA, 0x0022, LR_NEW_USED }
};
static const struct lr_write lr_display_off_border[] = {
  { 88, LR_DATA, 0x001E, LR_NEW_BORDER }
};
static const struct lr_write lr_display_off_nonborder[] = {
  { 20, LR_SETLINE, 0, 224 },
  { 88, LR_REG, 1, 0x14 },
  { 20, LR_SETLINE, 0, LR_LINE },
  { 88, LR_DATA, 0x0022, LR_NEW_USED }
};
static const struct lr_write lr_display_off_border_after_on[] = {
  { 20, LR_SETLINE, 0, 224 },
  { 88, LR_REG, 1, 0x14 },
  { 20, LR_SETLINE, 0, LR_LINE },
  { 88, LR_DATA, 0x001E, LR_NEW_USED }
};
static const struct lr_write lr_display_off_row[] = {
  { 10, LR_REG, 1, 0x14 },
  { 20, LR_RENDER, 0, 0 },
  { 88, LR_DATA, 0x001E, LR_NEW_BORDER }
};
static const struct lr_write lr_reg7_inside[] = {
  { 88, LR_REG7, 0, 0x01 }
};
static const struct lr_write lr_reg7_at_860[] = {
  { 860, LR_REG7, 0, 0x01 }
};
static const struct lr_write lr_reg7_outside[] = {
  { 861, LR_REG7, 0, 0x01 }
};
static const struct lr_write lr_reg7_display_off_inside[] = {
  { 88, LR_REG7, 0, 0x01 }
};
static const struct lr_write lr_reg7_display_off_outside[] = {
  { 861, LR_REG7, 0, 0x01 }
};
static const struct lr_write lr_reg7_bits_high[] = {
  { 20, LR_SETLINE, 0, 224 },
  { 88, LR_DATA, 0x001E, LR_NEW_BORDER },
  { 20, LR_SETLINE, 0, LR_LINE },
  { 88, LR_REG7, 0, 0xCF }
};
static const struct lr_write lr_reg7_bits_low[] = {
  { 20, LR_SETLINE, 0, 224 },
  { 88, LR_DATA, 0x001E, LR_NEW_BORDER },
  { 20, LR_SETLINE, 0, LR_LINE },
  { 88, LR_REG7, 0, 0x0E }
};
static const struct lr_write lr_late_write[] = {
  { 88, LR_DATA, 0x0022, LR_NEW_USED },
  { 861, LR_DATA, 0x0022, LR_NEW_USED2 }
};
static const struct lr_write lr_line0[] = {
  { 88, LR_DATA, 0x001E, LR_NEW_BORDER }
};
static const struct lr_write lr_line223[] = {
  { 88, LR_DATA, 0x001E, LR_NEW_BORDER }
};
static const struct lr_write lr_line224[] = {
  { 88, LR_DATA, 0x001E, LR_NEW_BORDER }
};
static const struct lr_write lr_h32[] = {
  { 88, LR_DATA, 0x0022, LR_NEW_USED }
};
static const struct lr_write lr_shadow[] = {
  { 88, LR_DATA, 0x0022, LR_NEW_USED }
};
static const struct lr_write lr_left_blank[] = {
  { 88, LR_DATA, 0x001E, LR_NEW_BORDER }
};

static const struct lr_case lr_cases[] = {
  { "inside_used", 25672, LR_LINE, 1, 0, 0, 0, 1, lr_inside_used },
  { "state_remembered", 25672, LR_LINE, 1, 0, 0, 0, 2, lr_state_remembered },
  { "inside_border", 25672, LR_LINE, 1, 0, 0, 0, 1, lr_inside_border },
  { "last_clock_inside", 25673, LR_LINE, 1, 0, 0, 0, 1, lr_last_inside },
  { "first_clock_outside", 25673, LR_LINE, 1, 0, 0, 0, 1, lr_first_outside },
  { "equal_value", 25674, LR_LINE, 1, 0, 0, 0, 4, lr_equal },
  { "equal_value_changed", 25674, LR_LINE, 1, 0, 0, 0, 4, lr_equal_changed },
  { "ignored_colour_bits", 25674, LR_LINE, 1, 0, 0, 0, 4, lr_ignored_bits },
  { "changed_colour_bit", 25674, LR_LINE, 1, 0, 0, 0, 4, lr_changed_bit },
  { "unused_entry", 25672, LR_LINE, 1, 0, 0, 0, 1, lr_unused },
  { "two_writes", 25675, LR_LINE, 1, 0, 0, 0, 2, lr_two },
  { "fifo_delay_inside", 25676, LR_LINE, 1, 0, 0, 0, 5, lr_fifo_inside },
  { "fifo_delay_outside", 25676, LR_LINE, 1, 0, 0, 0, 5, lr_fifo_outside },
  { "display_off_border", 25678, LR_LINE, 0, 0, 0, 0, 1, lr_display_off_border },
  { "display_off_nonborder", 25678, LR_LINE, 1, 0, 0, 0, 4, lr_display_off_nonborder },
  { "display_off_border_after_on", 25678, LR_LINE, 1, 0, 0, 0, 4, lr_display_off_border_after_on },
  { "display_off_row", 25678, LR_LINE, 1, 0, 0, 0, 3, lr_display_off_row },
  { "reg7_inside", 25677, LR_LINE, 1, 0, 0, 0, 1, lr_reg7_inside },
  { "reg7_at_860", 25677, LR_LINE, 1, 0, 0, 0, 1, lr_reg7_at_860 },
  { "reg7_outside", 25678, LR_LINE, 1, 0, 0, 0, 1, lr_reg7_outside },
  { "reg7_display_off_inside", 25678, LR_LINE, 0, 0, 0, 0, 1, lr_reg7_display_off_inside },
  { "reg7_display_off_outside", 25678, LR_LINE, 0, 0, 0, 0, 1, lr_reg7_display_off_outside },
  { "reg7_bits_high", 25677, LR_LINE, 1, 0, 0, 0, 4, lr_reg7_bits_high },
  { "reg7_bits_low", 25677, LR_LINE, 1, 0, 0, 0, 4, lr_reg7_bits_low },
  { "late_write", 25677, LR_LINE, 1, 0, 0, 0, 2, lr_late_write },
  { "line0_inside", 25672, 0, 1, 0, 0, 0, 1, lr_line0 },
  { "line223_inside", 25672, 223, 1, 0, 0, 0, 1, lr_line223 },
  { "line224_write", 25672, 224, 1, 0, 0, 0, 1, lr_line224 },
  { "h32_inside", 25672, LR_LINE, 1, 1, 0, 0, 1, lr_h32 },
  { "shadow_inside", 25672, LR_LINE, 1, 0, 1, 0, 1, lr_shadow },
  { "left_blank_border", 25672, LR_LINE, 1, 0, 0, 1, 1, lr_left_blank },
};

static const struct lr_pair lr_pairs[] = {
  { "first_clock_outside", "last_clock_inside" },
  { "unused_entry", "inside_used" },
  { "equal_value", "equal_value_changed" },
  { "ignored_colour_bits", "changed_colour_bit" },
  { "display_off_nonborder", "display_off_border_after_on" },
  { "reg7_outside", "reg7_at_860" },
  { "reg7_display_off_outside", "reg7_display_off_inside" },
  { "reg7_bits_high", "reg7_bits_low" },
  { "line224_write", "line223_inside" },
  { "fifo_delay_outside", "fifo_delay_inside" }
};

#define LR_CASE_COUNT ((int)(sizeof lr_cases / sizeof lr_cases[0]))
#define LR_PAIR_COUNT ((int)(sizeof lr_pairs / sizeof lr_pairs[0]))

#endif

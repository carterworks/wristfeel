#include "vdp.h"
#include "hw.h"
#include "bus.h"
#include "m68k.h"

#include <string.h>

#define HBLANK_H32_START 280
#define HBLANK_H32_END 860
#define HBLANK_H40_START 228
#define HBLANK_H40_END 872

#define VCOUNT_MAX_NTSC_224 0xEA

struct vdp vdp;

enum dma_kind {
  DMA_KIND_68K_ONE_SLOT,
  DMA_KIND_68K_TWO_SLOT,
  DMA_KIND_FILL,
  DMA_KIND_COPY
};

static uint16_t addr_latch;
static enum dma_kind dma_type;
static int dma_length;
static int64_t dma_end_cycles;
static uint16_t dma_src;
static int64_t dma_line_start;
static int dma_frame_h;
static uint16_t fifo_data[4];
static int64_t fifo_cycles[4];
static int fifo_idx;
static int64_t fifo_last_cycles;

static int line_offset(void)
{
  int off = hw_line_mclk();
  if (off < 0) return 0;
  if (off >= MCLK_PER_LINE) off %= MCLK_PER_LINE;
  return off;
}

static unsigned hcounter_h32(int off)
{
  int n = 0x85 + off / 20;
  if (n >= 171) n -= 171;
  return (unsigned)(n <= 0x93 ? n : n + 0x55);
}

static unsigned hcounter_h40(int off)
{
  static const uint8_t hsync_runs[19] = {
    16, 17, 20, 20, 20, 18, 20, 20, 20, 19, 19, 20, 20, 20, 18, 20, 20, 20, 17
  };
  int p = off;
  int first;

  if (p < 272) return (unsigned)(0xA5 + p / 16);
  if (p < 280) return 0xB6;
  if (p < 288) return 0xE4;
  if (p >= 652) return (unsigned)(0xF8 + (p - 652) / 16) & 0xFF;

  first = 288;
  for (unsigned i = 0; i < sizeof hsync_runs / sizeof hsync_runs[0]; i++) {
    first += hsync_runs[i];
    if (p < first) return 0xE5 + i;
  }
  return 0xF7;
}

static unsigned vcounter(void)
{
  int line = hw_scanline();

  line %= LINES_PER_FRAME;
  if (line < 0) line += LINES_PER_FRAME;
  if (line <= VCOUNT_MAX_NTSC_224) return (unsigned)line;
  return (unsigned)(line - LINES_PER_FRAME) & 0xFF;
}

static unsigned hcounter(void)
{
  int off;

  if (!(vdp.reg[1] & 0x04)) return 0;
  off = line_offset();
  return (vdp.reg[12] & 0x01) ? hcounter_h40(off) : hcounter_h32(off);
}

uint16_t vdp_read_hv(void)
{
  if (vdp.hv_latched) return vdp.hv_latch_value;

  return (uint16_t)((vcounter() << 8) | hcounter());
}

static void fifo_frame_update(int64_t now)
{
  if (now < fifo_last_cycles) memset(fifo_cycles, 0, sizeof fifo_cycles);
  fifo_last_cycles = now;
}

static int fifo_display_active(void)
{
  return !(vdp.status & 0x08) && (vdp.reg[1] & 0x40);
}

static const int slot_offsets_h32[16] = {
  230, 510, 810, 970, 1130, 1450, 1610, 1770,
  2090, 2250, 2410, 2730, 2890, 3050, 3350, 3370
};

static const int slot_offsets_h40[18] = {
  352, 820, 948, 1076, 1332, 1460, 1588, 1844,
  1972, 2100, 2356, 2484, 2612, 2868, 2996, 3124,
  3364, 3380
};

static int64_t fifo_completion(int64_t start, int slots)
{
  int h40 = vdp.reg[12] & 0x01;
  const int *offsets = h40 ? slot_offsets_h40 : slot_offsets_h32;
  int count = h40 ? 18 : 16;
  int64_t line_start = start - start % MCLK_PER_LINE;
  int off = (int)(start - line_start);
  int index = 0;

  while (index < count && offsets[index] <= off) index++;
  if (index == count) {
    line_start += MCLK_PER_LINE;
    index = 0;
  }

  if (slots == 2) {
    index++;
    if (index == count) {
      line_start += MCLK_PER_LINE;
      index = 0;
    }
  }

  return line_start + offsets[index];
}

static int64_t round_up_to_cpu_cycle(int64_t time)
{
  int64_t cycle = MCLK_PER_CPU_CYCLE;
  return ((time + cycle - 1) / cycle) * cycle;
}

static void cpu_hold_until(int64_t time)
{
  int64_t hold = round_up_to_cpu_cycle(time);
  if (hold > g_cpu.cycles) g_cpu.cycles = hold;
}

static int frame_line_at(int64_t time)
{
  int index = (int)(time / MCLK_PER_LINE) % LINES_PER_FRAME;
  if (index < 0) index += LINES_PER_FRAME;
  return (index + VDP_FRAME_START_LINE) % LINES_PER_FRAME;
}

static void recolour_drawn_row(int64_t issued_clock, int64_t window_clock)
{
  int line = frame_line_at(issued_clock);
  int64_t line_start;

  if (line >= VDP_ACTIVE_LINE_COUNT) return;
  if (vdp.drawn_row != line) return;
  line_start = issued_clock - issued_clock % MCLK_PER_LINE;
  if (window_clock < line_start) return;
  if (window_clock > line_start + VDP_RECOLOUR_WINDOW_MCLK) return;
  vdp_recolour_row(line);
}

static int64_t fifo_write_start(int64_t now, int64_t newest)
{
  return now < newest ? newest : now;
}

static void fifo_schedule_write(int64_t now)
{
  int64_t oldest, newest;

  if (!fifo_display_active()) return;

  oldest = fifo_cycles[fifo_idx];
  newest = fifo_cycles[(fifo_idx + 3) & 3];

  if (now < newest && now < oldest) cpu_hold_until(oldest);

  fifo_cycles[fifo_idx] = fifo_completion(fifo_write_start(now, newest),
                                          (vdp.code & 0x06) ? 1 : 2);
}

uint16_t vdp_read_status(void)
{
  int64_t now = g_cpu.cycles;
  int64_t oldest, newest;
  unsigned value;
  int off = line_offset();
  unsigned hblank_start = (vdp.reg[12] & 0x01) ? HBLANK_H40_START : HBLANK_H32_START;
  unsigned hblank_end = (vdp.reg[12] & 0x01) ? HBLANK_H40_END : HBLANK_H32_END;

  fifo_frame_update(now);

  if ((vdp.status & 0x02) && dma_length == 0 && now >= dma_end_cycles)
    vdp.status &= (uint16_t)~0x02;

  value = vdp.status & 0x3FF;

  if (off >= (int)hblank_start && off < (int)hblank_end) value |= 0x04;
  if (!(vdp.reg[1] & 0x40)) value |= 0x08;

  oldest = fifo_cycles[fifo_idx];
  newest = fifo_cycles[(fifo_idx + 3) & 3];
  if (now >= newest) value |= 0x200;
  else if (now < oldest) value |= 0x100;

  vdp.status &= (uint16_t)~0x60;
  vdp.cmd_pending = 0;

  return (uint16_t)(value & 0x3FF);
}

int vdp_irq_level(void)
{
  if ((vdp.reg[1] & 0x20) && vdp.vint_pending) return 6;
  if ((vdp.reg[0] & 0x10) && vdp.hint_pending) return 4;
  return 0;
}

void vdp_irq_ack(int level)
{
  (void)level;

  if ((vdp.reg[1] & 0x20) && vdp.vint_pending) {
    vdp.vint_pending = 0;
    vdp.status &= (uint16_t)~0x80;
  } else {
    vdp.hint_pending = 0;
  }
}

static void vdp_bus_w(uint16_t data)
{
  unsigned index;

  fifo_data[fifo_idx] = data;
  fifo_idx = (fifo_idx + 1) & 3;

  switch (vdp.code & 0x0F) {
  case 0x01:
    index = vdp.addr & 0xFFFE;
    if (vdp.addr & 1) data = (uint16_t)((data >> 8) | (data << 8));
    vdp.vram[index] = (uint8_t)(data >> 8);
    vdp.vram[index + 1] = (uint8_t)data;
    break;
  case 0x03:
    vdp.cram[(vdp.addr & 0x7E) >> 1] = (uint16_t)(data & 0x0EEE);
    break;
  case 0x05:
    index = vdp.addr & 0x7E;
    if (index < 0x50) vdp.vsram[index >> 1] = (uint16_t)(data & 0x07FF);
    break;
  default:
    break;
  }

  vdp.addr = (uint16_t)(vdp.addr + vdp.reg[15]);
}

static void vdp_reg_write(unsigned index, uint8_t value)
{
  int old_level;
  int recolour_border = 0;

  if (index > 23) return;

  /* Registers 11-23 do not exist in Mode 4; the game selects Mode 5 during boot. */
  if (!(vdp.reg[1] & 0x04) && index > 10) return;

  old_level = vdp_irq_level();

  if (index == 0) {
    uint8_t changed = (uint8_t)(value ^ vdp.reg[0]);
    vdp.reg[0] = value;
    if ((changed & 0x02) && (vdp.reg[1] & 0x04)) {
      if (value & 0x02) {
        vdp.hv_latch_value = vdp_read_hv();
        vdp.hv_latched = 1;
      } else {
        vdp.hv_latched = 0;
      }
    }
  } else if (index == 1) {
    uint8_t changed = (uint8_t)(value ^ vdp.reg[1]);
    vdp.reg[1] = value;
    if (changed & 0x04) {
      vdp.hv_latched = 0;
      if ((value & 0x04) && (vdp.reg[0] & 0x02)) {
        vdp.hv_latch_value = vdp_read_hv();
        vdp.hv_latched = 1;
      }
    }
  } else {
    if (index == 7 && (vdp.reg[1] & VDP_MODE5_MASK) &&
        ((value ^ vdp.reg[7]) & VDP_BORDER_INDEX_MASK))
      recolour_border = 1;
    vdp.reg[index] = value;
  }

  if (recolour_border)
    recolour_drawn_row(g_cpu.cycles, g_cpu.cycles);

  if (vdp_irq_level() != old_level) hw_update_irq();
}

static int dma_length_from_regs(void)
{
  int length = (vdp.reg[20] << 8) | vdp.reg[19];
  return length ? length : 65536;
}

static void dma_finish(void)
{
  uint16_t end = (uint16_t)(((vdp.reg[22] << 8) | vdp.reg[21]) +
                            ((vdp.reg[20] << 8) | vdp.reg[19]));

  vdp.reg[19] = 0;
  vdp.reg[20] = 0;
  vdp.reg[21] = (uint8_t)end;
  vdp.reg[22] = (uint8_t)(end >> 8);
  dma_length = 0;
}

static uint16_t dma_read_word(uint32_t source)
{
  unsigned area = (unsigned)((vdp.reg[23] >> 4) & 0x0F);

  if (area <= 3 || area == 5) return rd16(source);
  return rd16(0xE00000 | (source & 0xFFFF));
}

static void dma_68k_words(int words)
{
  uint32_t base = ((uint32_t)vdp.reg[23] << 17) & 0xFFFFFF;
  uint32_t source = base | ((uint32_t)dma_src << 1);

  for (int i = 0; i < words; i++) {
    uint16_t data = dma_read_word(source);
    source = (source + 2) & 0xFFFFFF;
    source = base | (source & 0x1FFFF);
    vdp_bus_w(data);
  }

  dma_src = (uint16_t)((source >> 1) & 0xFFFF);
}

static void dma_fill_bytes(int bytes)
{
  switch (vdp.code & 0x0F) {
  case 0x01: {
    uint8_t data = (uint8_t)(fifo_data[(fifo_idx + 3) & 3] >> 8);
    for (int i = 0; i < bytes; i++) {
      vdp.vram[vdp.addr] = data;
      vdp.addr = (uint16_t)(vdp.addr + vdp.reg[15]);
    }
    break;
  }
  case 0x03: {
    uint16_t data = fifo_data[fifo_idx];
    for (int i = 0; i < bytes; i++) {
      vdp.cram[(vdp.addr & 0x7E) >> 1] = (uint16_t)(data & 0x0EEE);
      vdp.addr = (uint16_t)(vdp.addr + vdp.reg[15]);
    }
    break;
  }
  case 0x05: {
    uint16_t data = fifo_data[fifo_idx];
    for (int i = 0; i < bytes; i++) {
      unsigned index = vdp.addr & 0x7E;
      if (index < 0x50) vdp.vsram[index >> 1] = (uint16_t)(data & 0x07FF);
      vdp.addr = (uint16_t)(vdp.addr + vdp.reg[15]);
    }
    break;
  }
  default:
    vdp.addr = (uint16_t)(vdp.addr + vdp.reg[15] * bytes);
    break;
  }
}

static void dma_copy_bytes(int bytes)
{
  if (vdp.code & 0x10) {
    uint16_t source = dma_src;
    for (int i = 0; i < bytes; i++) {
      vdp.vram[vdp.addr] = vdp.vram[source];
      source++;
      vdp.addr = (uint16_t)(vdp.addr + vdp.reg[15]);
    }
    dma_src = source;
  }
}

static int dma_blanking(void)
{
  return (vdp.status & 0x08) || !(vdp.reg[1] & 0x40);
}

static int dma_units_per_line(int type, int h40, int blanking)
{
  static const uint8_t units[4][2][2] = {
    { {  16,  18 }, { 161, 198 } },
    { {   8,   9 }, {  83, 102 } },
    { {  16,  18 }, { 166, 204 } },
    { {   8,   9 }, {  83, 102 } }
  };

  return units[type][blanking ? 1 : 0][h40 ? 1 : 0];
}

struct dma_window {
  int64_t start;
  int64_t end;
};

static struct dma_window dma_available_window(int64_t cycles, int64_t line_start,
                                              int frame_h, int rate, int fill_trigger)
{
  struct dma_window window;
  int64_t limit;

  window.start = cycles;
  if (fill_trigger) window.start += 2 * (MCLK_PER_LINE / rate);

  if (vdp.status & 0x08)
    limit = (int64_t)(LINES_PER_FRAME - frame_h - 1) * MCLK_PER_LINE;
  else
    limit = line_start + MCLK_PER_LINE;

  window.end = limit > window.start ? limit : window.start;
  return window;
}

struct dma_grant {
  int units;
  int64_t end;
};

static struct dma_grant dma_grant_for(struct dma_window window, int rate, int remaining)
{
  int64_t span = window.end - window.start;
  int fit = (int)(span * rate / MCLK_PER_LINE);
  int units = remaining < fit ? remaining : fit;
  int64_t end = units < fit ? window.start + (int64_t)units * MCLK_PER_LINE / rate
                            : window.end;

  return (struct dma_grant){ units, end };
}

static void dma_run_68k_bus(int64_t cycles, int64_t line_start, int frame_h)
{
  int h40 = vdp.reg[12] & 0x01;
  int rate = dma_units_per_line(dma_type, h40, dma_blanking());
  struct dma_grant grant =
      dma_grant_for(dma_available_window(cycles, line_start, frame_h, rate, 0),
                    rate, dma_length);

  if (grant.end > g_cpu.cycles) g_cpu.cycles = grant.end;
  if (grant.units > 0) {
    dma_68k_words(grant.units);
    dma_length -= grant.units;
    if (dma_length == 0) dma_finish();
  }
}

static void dma_run_fill(int64_t cycles, int64_t line_start, int frame_h)
{
  int h40 = vdp.reg[12] & 0x01;
  int rate = dma_units_per_line(DMA_KIND_FILL, h40, dma_blanking());
  struct dma_grant grant =
      dma_grant_for(dma_available_window(cycles, line_start, frame_h, rate,
                                         vdp.dma_fill_pending),
                    rate, dma_length);

  vdp.status |= 0x02;
  dma_end_cycles = grant.end;
  if (grant.units > 0) {
    dma_fill_bytes(grant.units);
    dma_length -= grant.units;
    if (dma_length == 0) dma_finish();
  }
}

static void dma_run_copy(int64_t cycles, int64_t line_start, int frame_h)
{
  int h40 = vdp.reg[12] & 0x01;
  int rate = dma_units_per_line(DMA_KIND_COPY, h40, dma_blanking());
  struct dma_grant grant =
      dma_grant_for(dma_available_window(cycles, line_start, frame_h, rate, 0),
                    rate, dma_length);

  vdp.status |= 0x02;
  dma_end_cycles = grant.end;
  if (grant.units > 0) {
    dma_copy_bytes(grant.units);
    dma_length -= grant.units;
    if (dma_length == 0) dma_finish();
  }
}

void vdp_dma_update(int64_t cycles, int64_t line_start, int frame_h)
{
  dma_line_start = line_start;
  dma_frame_h = frame_h;

  if (dma_length <= 0) return;

  switch (dma_type) {
  case DMA_KIND_68K_ONE_SLOT:
  case DMA_KIND_68K_TWO_SLOT:
    dma_run_68k_bus(cycles, line_start, frame_h);
    break;
  case DMA_KIND_FILL:
    dma_run_fill(cycles, line_start, frame_h);
    break;
  case DMA_KIND_COPY:
    dma_run_copy(cycles, line_start, frame_h);
    break;
  }
}

static void dma_update_now(void)
{
  vdp_dma_update(g_cpu.cycles, dma_line_start, dma_frame_h);
}

static void dma_start(void)
{
  if (!(vdp.reg[1] & 0x10)) return;

  switch (vdp.reg[23] >> 6) {
  case 2:
    dma_type = DMA_KIND_FILL;
    dma_length = 0;
    vdp.dma_fill_pending = 1;
    vdp.status |= 0x02;
    dma_end_cycles = INT64_MAX;
    break;
  case 3:
    dma_type = DMA_KIND_COPY;
    dma_length = dma_length_from_regs();
    dma_src = (uint16_t)((vdp.reg[22] << 8) | vdp.reg[21]);
    dma_update_now();
    break;
  default:
    dma_type = (vdp.code & 0x06) ? DMA_KIND_68K_ONE_SLOT : DMA_KIND_68K_TWO_SLOT;
    dma_length = dma_length_from_regs();
    dma_src = (uint16_t)((vdp.reg[22] << 8) | vdp.reg[21]);
    dma_update_now();
    break;
  }
}

void vdp_write_ctrl(uint16_t value)
{
  if (!vdp.cmd_pending) {
    vdp.addr = (uint16_t)(addr_latch | (value & 0x3FFF));
    vdp.code = (uint8_t)((vdp.code & 0x3C) | ((value >> 14) & 0x03));
    if ((value & 0xC000) == 0x8000)
      vdp_reg_write((value >> 8) & 0x1F, (uint8_t)value);
    else
      vdp.cmd_pending = (uint8_t)((vdp.reg[1] & 0x04) ? 1 : 0);
  } else {
    vdp.cmd_pending = 0;
    addr_latch = (uint16_t)((value & 0x03) << 14);
    vdp.addr = (uint16_t)(addr_latch | (vdp.addr & 0x3FFF));
    vdp.code = (uint8_t)((vdp.code & 0x03) | ((value >> 2) & 0x3C));
    if (vdp.code & 0x20) dma_start();
  }
}

void vdp_write_data(uint16_t value)
{
  int64_t now = g_cpu.cycles;
  int recolour_colour = 0;
  unsigned cram_index = 0;
  uint16_t colour = (uint16_t)(value & VDP_COLOUR_BITS_MASK);

  if ((vdp.code & VDP_CODE_DEST_MASK) == VDP_CODE_CRAM &&
      (vdp.reg[1] & VDP_MODE5_MASK)) {
    cram_index = (unsigned)((vdp.addr & 0x7E) >> 1);
    if ((vdp.cram[cram_index] & VDP_COLOUR_BITS_MASK) != colour) {
      if ((vdp.reg[1] & VDP_DISPLAY_ENABLE_MASK) ||
          cram_index == (unsigned)(vdp.reg[7] & VDP_BORDER_INDEX_MASK))
        recolour_colour = 1;
    }
  }

  vdp.cmd_pending = 0;
  fifo_frame_update(now);
  fifo_schedule_write(now);
  vdp_bus_w(value);

  if (recolour_colour)
    recolour_drawn_row(now, g_cpu.cycles);

  if (vdp.dma_fill_pending) {
    dma_length = dma_length_from_regs();
    dma_update_now();
    vdp.dma_fill_pending = 0;
  }
}

uint16_t vdp_read_data(void)
{
  uint16_t data = 0;
  unsigned index;

  vdp.cmd_pending = 0;

  switch (vdp.code & 0x1F) {
  case 0x00:
    index = vdp.addr & 0xFFFE;
    data = (uint16_t)((vdp.vram[index] << 8) | vdp.vram[index + 1]);
    break;
  case 0x04:
    index = vdp.addr & 0x7E;
    if (index >= 0x50) index = 0;
    data = (uint16_t)((vdp.vsram[index >> 1] & 0x07FF) |
                      (fifo_data[fifo_idx] & (uint16_t)~0x07FF));
    break;
  case 0x08:
    data = (uint16_t)(vdp.cram[(vdp.addr & 0x7E) >> 1] |
                      (fifo_data[fifo_idx] & (uint16_t)~0x0EEE));
    break;
  case 0x0C:
    data = (uint16_t)(vdp.vram[vdp.addr] |
                      (fifo_data[fifo_idx] & (uint16_t)~0xFF));
    break;
  default:
    break;
  }

  vdp.addr = (uint16_t)(vdp.addr + vdp.reg[15]);
  return data;
}

void vdp_reset(void)
{
  memset(&vdp, 0, sizeof vdp);

  addr_latch = 0;
  dma_type = DMA_KIND_68K_ONE_SLOT;
  dma_length = 0;
  dma_end_cycles = 0;
  dma_src = 0;
  dma_line_start = 0;
  dma_frame_h = 224;
  fifo_idx = 0;
  fifo_last_cycles = -1;
  memset(fifo_data, 0, sizeof fifo_data);
  memset(fifo_cycles, 0, sizeof fifo_cycles);
  vdp.hv_latched = 0;
  vdp.hv_latch_value = 0;
  vdp.drawn_row = VDP_NO_DRAWN_ROW;
}

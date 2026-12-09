#include "hw.h"

#include "bus.h"
#include "m68k.h"
#include "run.h"
#include "vdp.h"

#include <stdint.h>
#include <string.h>

#define FRAME_MCLK ((int64_t)MCLK_PER_LINE * LINES_PER_FRAME)
#define REFRESH_PERIOD (128 * 7)
#define REFRESH_COST (2 * 7)
#define VINT_POINT_H40 788
#define VINT_POINT_H32 770
#define FIRST_LINE 224
#define RESET_LINE 192
#define RESET_VCOUNTER 159
#define RESET_EXCEPTION_MCLK (40 * MCLK_PER_CPU_CYCLE)
#define RESET_START_MCLK ((int64_t)(LINES_PER_FRAME - RESET_LINE + RESET_VCOUNTER) * MCLK_PER_LINE + 1004)

unsigned hw_frame;

/* vdp.h is owned by another task; the DMA update point is a private contract
   between the frame schedule and vdp_io.c. */
extern void vdp_dma_update(int64_t cycles, int64_t line_start, int frame_h);

static int64_t refresh_deadline;
static unsigned next_line;
static int vint_point_passed;
static int vint_point_skipped;
static int irq_recompute;
static int frame_h;

enum event { EV_NONE, EV_LINE_START, EV_VINT_POINT, EV_REFRESH, EV_FRAME_END };

static int64_t line_start_time(void)
{
  return (int64_t)next_line * MCLK_PER_LINE;
}

static int64_t vint_point_time(void)
{
  return vdp_display_width() >= 320 ? VINT_POINT_H40 : VINT_POINT_H32;
}

static enum event earliest_event(int64_t limit, int64_t *when)
{
  enum event kinds[4];
  int64_t times[4];
  unsigned n = 0;
  enum event pick = EV_NONE;
  int64_t pick_time = 0;

  if (next_line < LINES_PER_FRAME) {
    kinds[n] = EV_LINE_START;
    times[n++] = line_start_time();
  }
  if (!vint_point_passed) {
    kinds[n] = EV_VINT_POINT;
    times[n++] = vint_point_time();
  }
  kinds[n] = EV_REFRESH;
  times[n++] = refresh_deadline;
  kinds[n] = EV_FRAME_END;
  times[n++] = FRAME_MCLK;

  for (unsigned i = 0; i < n; i++)
    if (times[i] <= limit && (pick == EV_NONE || times[i] < pick_time)) {
      pick = kinds[i];
      pick_time = times[i];
    }
  *when = pick_time;
  return pick;
}

static int64_t next_event_time(void)
{
  int64_t when = 0;
  (void)earliest_event(INT64_MAX, &when);
  return when;
}

static int hint_tick(void)
{
  if (vdp.hint_counter == 0) {
    vdp.hint_counter = vdp.reg[10];
    vdp.hint_pending = 1;
    return 1;
  }
  vdp.hint_counter--;
  return 0;
}

static int line_start(void)
{
  unsigned index = next_line++;
  unsigned line = (index + FIRST_LINE) % LINES_PER_FRAME;
  int64_t when = (int64_t)index * MCLK_PER_LINE;

  if (index == 0) {
    if (vdp.reg[1] & 0x04) frame_h = (vdp.reg[1] & 0x08) ? 240 : 224;
    else frame_h = 192;
    vdp.status = (uint16_t)((vdp.status & 0xFEED) | 0x08);
    vdp_dma_update(0, 0, frame_h);
    int changed = hint_tick();
    io_set_pad(0, run_pad(0));
    io_set_pad(1, run_pad(1));
    return changed;
  }
  if (line == LINES_PER_FRAME - 1) {
    vdp.hint_counter = vdp.reg[10];
    vdp.status &= (uint16_t)~0x08;
    vdp_dma_update(when, when, frame_h);
    return 0;
  }
  if (line < 224) {
    vdp_dma_update(when, when, frame_h);
    vdp_render_line((int)line);
    return hint_tick();
  }
  return 0;
}

static int vint_point(void)
{
  vint_point_passed = 1;
  if (vint_point_skipped) {
    vint_point_skipped = 0;
    return 0;
  }
  vdp.status |= 0x80;
  vdp.vint_pending = 1;
  return 1;
}

static void frame_end(struct cpu *c)
{
  run_frame_done();
  hw_frame++;
  c->cycles -= FRAME_MCLK;
  refresh_deadline -= FRAME_MCLK;
  io_rebase_clock(FRAME_MCLK);
  next_line = 0;
  vint_point_passed = 0;
}

void hw_reset(void)
{
  vdp_reset();
  io_reset();
  memset(ram, 0, sizeof ram);
  g_cpu.cycles = (RESET_START_MCLK / MCLK_PER_CPU_CYCLE) * MCLK_PER_CPU_CYCLE +
                 RESET_EXCEPTION_MCLK;
  g_cpu.irq = 0;
  hw_frame = 0;
  refresh_deadline = (g_cpu.cycles / REFRESH_PERIOD + 1) * REFRESH_PERIOD;
  next_line = 0;
  vint_point_passed = 0;
  vint_point_skipped = 1;
  irq_recompute = 0;
  g_cpu.cycle_end = next_event_time();
}

void hw_sync(struct cpu *c)
{
  int changed = irq_recompute;
  irq_recompute = 0;

  for (;;) {
    int64_t when = 0;
    switch (earliest_event(c->cycles, &when)) {
      case EV_LINE_START:
        changed |= line_start();
        break;
      case EV_VINT_POINT:
        changed |= vint_point();
        break;
      case EV_REFRESH:
        refresh_deadline = c->cycles + REFRESH_PERIOD;
        c->cycles += REFRESH_COST;
        break;
      case EV_FRAME_END:
        frame_end(c);
        break;
      case EV_NONE:
        goto done;
    }
  }

done:
  if (changed) c->irq = (uint8_t)vdp_irq_level();
  c->cycle_end = next_event_time();
}

void hw_irq_ack(struct cpu *c, int level)
{
  vdp_irq_ack(level);
  c->irq = (uint8_t)vdp_irq_level();
}

void hw_update_irq(void)
{
  irq_recompute = 1;
  g_cpu.cycle_end = g_cpu.cycles + 1;
}

int hw_scanline(void)
{
  int64_t pos = g_cpu.cycles / MCLK_PER_LINE;
  return (int)((pos + FIRST_LINE) % LINES_PER_FRAME);
}

int hw_line_mclk(void)
{
  return (int)(g_cpu.cycles % MCLK_PER_LINE);
}

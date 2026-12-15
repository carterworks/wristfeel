#include "vdp.h"
#include "hw.h"
#include "bus.h"
#include "m68k.h"

#include <stdio.h>
#include <string.h>

int hw_scanline(void)
{
  return (int)(((g_cpu.cycles / MCLK_PER_LINE) + 224) % LINES_PER_FRAME);
}
int hw_line_mclk(void) { return (int)(g_cpu.cycles % MCLK_PER_LINE); }
void hw_update_irq(void) {}
void hw_sync(struct cpu *c) { (void)c; }
void hw_irq_ack(struct cpu *c, int level) { (void)c; (void)level; }
uint8_t io_read8(uint32_t addr) { return (uint8_t)addr; }
uint16_t io_read16(uint32_t addr) { return (uint16_t)addr; }
void io_write8(uint32_t addr, uint8_t value) { (void)addr; (void)value; }
void io_write16(uint32_t addr, uint16_t value) { (void)addr; (void)value; }
const struct m68k_func m68k_functab[1];
const unsigned m68k_functab_len = 0;

#include "line_redraw_cases.h"

static void set_port_addr(unsigned ctrl, unsigned addr)
{
  vdp_write_ctrl((uint16_t)(ctrl | (addr & 0x3FFFu)));
  vdp_write_ctrl((uint16_t)((addr >> 14) & 0x03u));
}

static void write_vram_word(unsigned addr, unsigned word)
{
  set_port_addr(0x4000u, addr);
  vdp_write_data((uint16_t)(word & 0xffffu));
}

static void write_cram_word(unsigned index, unsigned word)
{
  set_port_addr(0xC000u, index << 1);
  vdp_write_data((uint16_t)(word & 0x0EEEu));
}

static void setup(const struct lr_case *c)
{
  unsigned reg0 = 0x04u | (c->left_blank ? 0x20u : 0u);
  unsigned reg1 = 0x14u | (c->display_on ? 0x40u : 0u);
  unsigned reg12 = (c->h32 ? 0x80u : 0x81u) | (c->shadow ? 0x08u : 0u);

  memset(&g_cpu, 0, sizeof g_cpu);
  vdp_reset();
  g_cpu.cycles = 0;
  vdp.status = 8;
  vdp_write_ctrl((uint16_t)(0x8000u | reg0));
  vdp_write_ctrl((uint16_t)(0x8100u | reg1));
  vdp_write_ctrl((uint16_t)(0x8C00u | reg12));
  vdp_write_ctrl(0x8F02);
  vdp_write_ctrl(0x870F);
  write_cram_word(17, LR_INIT_USED);
  write_cram_word(15, LR_INIT_BORDER);
  write_cram_word(14, LR_NEW_UNUSED);
  write_vram_word(0x0034, 0x1111);
  write_vram_word(0x0036, 0x1111);
  write_vram_word(0x0680, 0x2001);
}

static void print_row(const char *state, const struct lr_case *c)
{
  const uint32_t *p = vdp.fb + (size_t)c->row * VDP_FB_W;
  printf("case=%s frame=%d row=%d state=%s pixels=", c->name, c->frame, c->row, state);
  for (int x = 0; x < 320; x++) printf("%06x", (unsigned)(p[x] & 0xffffffu));
  printf("\n");
}

static void run_case(const struct lr_case *c)
{
  int line = c->row;
  int64_t start = LR_START(c->row);

  setup(c);
  vdp.status &= (uint16_t)~8;
  g_cpu.cycles = start;
  if (line < 224) vdp_render_line(line);
  print_row("before", c);
  for (int i = 0; i < c->writes; i++) {
    const struct lr_write *w = &c->events[i];
    if (w->kind == LR_SETLINE) {
      line = (int)w->value;
      start = LR_START(line);
      g_cpu.cycles = start + (unsigned)w->offset;
      continue;
    }
    g_cpu.cycles = start + (unsigned)w->offset;
    if (w->kind == LR_REG) {
      vdp_write_ctrl((uint16_t)(0x8000u | ((w->addr & 0x1Fu) << 8) | (w->value & 0xFFu)));
    } else if (w->kind == LR_RENDER) {
      if (line < 224) vdp_render_line(line);
    } else if (w->kind == LR_REG7) {
      vdp_write_ctrl((uint16_t)(0x8700u | (w->value & 0xffu)));
    } else if (w->kind == LR_VRAM) {
      set_port_addr(0x4000u, w->addr);
      vdp_write_data((uint16_t)(w->value));
    } else {
      set_port_addr(0xC000u, w->addr);
      vdp_write_data((uint16_t)(w->value));
    }
  }
  print_row("after", c);
}

int main(void)
{
  for (int i = 0; i < LR_CASE_COUNT; i++) run_case(&lr_cases[i]);
  return 0;
}

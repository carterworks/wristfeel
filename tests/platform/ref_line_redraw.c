#include "shared.h"
#include <stdio.h>
#include <string.h>

t_config config;
uint8_t cart_size = 0xff;

void error(char *format, ...) { (void)format; }

int load_archive(char *filename, unsigned char *buffer, int maxsize, char *extension)
{
  (void)filename; (void)buffer; (void)maxsize; (void)extension;
  return 0;
}

unsigned long crc32(unsigned long crc, const unsigned char *buf, unsigned int len)
{
  (void)crc; (void)buf; (void)len;
  return 0;
}

int refemu_input_update(void) { return 1; }

extern void vdp_init(void);
extern void vdp_reset(void);
extern void render_init(void);
extern void render_reset(void);
extern void vdp_68k_ctrl_w(unsigned int data);
extern void (*vdp_68k_data_w)(unsigned int data);
extern void render_line(int line);
extern uint32_t mcycles_vdp;
extern uint16_t v_counter;
extern uint16_t status;
extern uint32_t fifo_cycles[4];

static uint32_t pixels[720 * 576];

#include "line_redraw_cases.h"

static void set_port_addr(unsigned ctrl, unsigned addr)
{
  vdp_68k_ctrl_w(ctrl | (addr & 0x3FFFu));
  vdp_68k_ctrl_w((addr >> 14) & 0x03u);
}

static void write_vram_word(unsigned addr, unsigned word)
{
  set_port_addr(0x4000u, addr);
  vdp_68k_data_w(word & 0xffffu);
}

static void write_cram_word(unsigned index, unsigned word)
{
  set_port_addr(0xC000u, index << 1);
  vdp_68k_data_w(word & 0x0EEEu);
}

static void setup(const struct lr_case *c)
{
  unsigned reg0 = 0x04u | (c->left_blank ? 0x20u : 0u);
  unsigned reg1 = 0x14u | (c->display_on ? 0x40u : 0u);
  unsigned reg12 = (c->h32 ? 0x80u : 0x81u) | (c->shadow ? 0x08u : 0u);

  memset(&bitmap, 0, sizeof bitmap);
  bitmap.width = 720;
  bitmap.height = 576;
  bitmap.pitch = 720 * 4;
  bitmap.data = (uint8 *)pixels;
  bitmap.viewport.changed = 3;
  memset(pixels, 0, sizeof pixels);
  system_hw = SYSTEM_MD;
  vdp_pal = 0;
  vdp_init();
  render_init();
  vdp_reset();
  for (int i = 0; i < 4; i++) fifo_cycles[i] = 0;
  render_reset();
  bitmap.viewport.w = c->h32 ? 256 : 320;
  bitmap.viewport.h = 224;
  bitmap.viewport.ow = bitmap.viewport.w;
  bitmap.viewport.oh = 224;
  bitmap.viewport.x = 0;
  bitmap.viewport.y = 0;
  status = 8;
  v_counter = 224;
  mcycles_vdp = 0;
  m68k.cycles = 0;
  vdp_68k_ctrl_w(0x8000u | reg0);
  vdp_68k_ctrl_w(0x8100u | reg1);
  vdp_68k_ctrl_w(0x8C00u | reg12);
  vdp_68k_ctrl_w(0x8F02);
  vdp_68k_ctrl_w(0x870F);
  write_cram_word(17, LR_INIT_USED);
  write_cram_word(15, LR_INIT_BORDER);
  write_cram_word(14, LR_NEW_UNUSED);
  write_vram_word(0x0034, 0x1111);
  write_vram_word(0x0036, 0x1111);
  write_vram_word(0x0680, 0x2001);
  bitmap.viewport.w = c->h32 ? 256 : 320;
  bitmap.viewport.h = 224;
}

static int shown_row(const struct lr_case *c)
{
  return c->row < 224 ? c->row : 223;
}

static void print_row(const char *state, const struct lr_case *c)
{
  int row = shown_row(c);
  uint32_t *p = (uint32_t *)bitmap.data + (row + bitmap.viewport.y) * (bitmap.pitch / 4);
  printf("case=%s frame=%d row=%d state=%s pixels=", c->name, c->frame, row, state);
  for (int x = 0; x < 320; x++) printf("%06x", (unsigned)(p[x] & 0xffffffu));
  printf("\n");
}

static void run_case(const struct lr_case *c)
{
  int line = c->row;
  int64_t start = LR_START(c->row);

  setup(c);
  status &= (uint16_t)~8;
  int row = shown_row(c);
  int64_t row_start = LR_START(row);
  v_counter = (uint16_t)row;
  mcycles_vdp = (uint32_t)row_start;
  m68k.cycles = row_start;
  render_line(row);
  v_counter = (uint16_t)line;
  mcycles_vdp = (uint32_t)start;
  m68k.cycles = start;
  print_row("before", c);
  for (int i = 0; i < c->writes; i++) {
    const struct lr_write *w = &c->events[i];
    if (w->kind == LR_SETLINE) {
      line = (int)w->value;
      start = LR_START(line);
      mcycles_vdp = (uint32_t)start;
      m68k.cycles = start + (unsigned)w->offset;
      v_counter = (uint16_t)line;
      continue;
    }
    m68k.cycles = start + (unsigned)w->offset;
    v_counter = (uint16_t)line;
    if (w->kind == LR_REG) {
      vdp_68k_ctrl_w(0x8000u | ((w->addr & 0x1Fu) << 8) | (w->value & 0xFFu));
    } else if (w->kind == LR_RENDER) {
      if (line < 224) render_line(line);
    } else if (w->kind == LR_REG7) {
      vdp_68k_ctrl_w(0x8700u | (w->value & 0xffu));
    } else if (w->kind == LR_VRAM) {
      set_port_addr(0x4000u, w->addr);
      vdp_68k_data_w(w->value);
    } else {
      set_port_addr(0xC000u, w->addr);
      vdp_68k_data_w(w->value);
    }
  }
  print_row("after", c);
}

int main(void)
{
  for (int i = 0; i < LR_CASE_COUNT; i++) run_case(&lr_cases[i]);
  return 0;
}

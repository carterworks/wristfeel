#ifndef VDP_H
#define VDP_H

#include <stdint.h>

#define VDP_FB_W 320
#define VDP_FB_H 240

struct vdp {
  uint8_t vram[65536];
  uint16_t cram[64];
  uint16_t vsram[40];
  uint8_t reg[24];
  uint16_t status;
  uint8_t cmd_pending;
  uint8_t code;
  uint16_t addr;
  uint8_t vint_pending, hint_pending;
  uint8_t dma_fill_pending;
  uint8_t hv_latched;
  uint16_t hv_latch_value;
  int hint_counter;
  uint32_t fb[VDP_FB_W * VDP_FB_H];
};
extern struct vdp vdp;

void vdp_reset(void);
void vdp_write_ctrl(uint16_t value);
void vdp_write_data(uint16_t value);
uint16_t vdp_read_data(void);
uint16_t vdp_read_status(void);
uint16_t vdp_read_hv(void);
int vdp_irq_level(void);
void vdp_irq_ack(int level);
void vdp_render_line(int line);
int vdp_display_width(void);

#endif

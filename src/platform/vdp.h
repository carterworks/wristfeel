#ifndef VDP_H
#define VDP_H

#include <stdint.h>

#define VDP_FB_W 320
#define VDP_FB_H 240
#define VDP_ACTIVE_LINE_COUNT 224
#define VDP_FRAME_START_LINE 224
#define VDP_RECOLOUR_WINDOW_MCLK 860
#define VDP_COLOUR_BITS_MASK 0x0EEEu
#define VDP_BORDER_INDEX_MASK 0x3Fu
#define VDP_DISPLAY_ENABLE_MASK 0x40u
#define VDP_MODE5_MASK 0x04u
#define VDP_CODE_DEST_MASK 0x0Fu
#define VDP_CODE_CRAM 0x03u
#define VDP_NO_DRAWN_ROW (-1)

struct vdp_drawn {
  uint8_t colour, is_backdrop;
  int8_t shade;
};

/* The part up to fb must match Picture in vdp_render.rs. */
struct vdp {
  uint8_t vram[65536];
  uint16_t cram[64];
  uint16_t vsram[40];
  uint8_t reg[24];
  int drawn_row;
  int drawn_width;
  struct vdp_drawn drawn[VDP_FB_W];
  uint32_t fb[VDP_FB_W * VDP_FB_H];
  uint16_t status;
  uint8_t cmd_pending;
  uint8_t code;
  uint16_t addr;
  uint8_t vint_pending, hint_pending;
  uint8_t dma_fill_pending;
  uint8_t hv_latched;
  uint16_t hv_latch_value;
  int hint_counter;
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
void vdp_recolour_row(int line);
int vdp_display_width(void);

#endif

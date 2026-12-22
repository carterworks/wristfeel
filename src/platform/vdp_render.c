#include "vdp.h"
#include <stddef.h>

struct sprite_pixel {
  int color;
  int palette;
  int priority;
};

struct sprite_line {
  int x, y, w, h, visible_w;
  int tile, palette, priority, hflip, vflip;
};

static uint16_t vram16(uint32_t addr)
{
  addr &= 0xffff;
  return (uint16_t)((vdp.vram[addr] << 8) | vdp.vram[(addr + 1) & 0xffff]);
}

static int screen_h40(void) { return vdp.reg[12] & 0x01; }

int vdp_display_width(void) { return screen_h40() ? 320 : 256; }

static int plane_width_cells(void)
{
  static const int cells[4] = {32, 64, 32, 128};
  return cells[vdp.reg[16] & 0x03];
}

static int plane_height_cells(void)
{
  static const int cells[4] = {32, 64, 32, 128};
  return cells[(vdp.reg[16] >> 4) & 0x03];
}

static uint32_t color_normal(int index)
{
  uint16_t c = vdp.cram[index & 0x3f];
  unsigned r = (c >> 1) & 7, g = (c >> 5) & 7, b = (c >> 9) & 7;
  return ((r * 34) << 16) | ((g * 34) << 8) | (b * 34);
}

static uint32_t color_shadow(int index)
{
  uint16_t c = vdp.cram[index & 0x3f];
  unsigned r = (c >> 1) & 7, g = (c >> 5) & 7, b = (c >> 9) & 7;
  return ((r * 17) << 16) | ((g * 17) << 8) | (b * 17);
}

static uint32_t color_highlight(int index)
{
  uint16_t c = vdp.cram[index & 0x3f];
  unsigned r = ((c >> 1) & 7) + 7, g = ((c >> 5) & 7) + 7, b = ((c >> 9) & 7) + 7;
  return ((r * 17) << 16) | ((g * 17) << 8) | (b * 17);
}

static uint32_t cram_color(int index, int bright)
{
  if (bright < 0) return color_shadow(index);
  if (bright > 0) return color_highlight(index);
  return color_normal(index);
}

struct plane {
  uint32_t base;
  int wcells, hcells;
};

struct plane_pixel {
  int opaque, color, priority;
};

static struct plane_pixel plane_pixel(const struct plane *plane, int px, int py)
{
  int col = (px >> 3) & (plane->wcells - 1);
  int row = (py >> 3) & (plane->hcells - 1);
  uint16_t entry = vram16(plane->base + 2u * (unsigned)(row * plane->wcells + col));
  int tile = entry & 0x7ff;
  int x = px & 7, y = py & 7;
  if (entry & 0x0800) x = 7 - x;
  if (entry & 0x1000) y = 7 - y;
  uint32_t addr = (uint32_t)tile * 32u + (uint32_t)y * 4u + (uint32_t)(x >> 1);
  uint8_t data = vdp.vram[addr & 0xffff];
  int colour = (x & 1) ? (data & 0x0f) : (data >> 4);
  return (struct plane_pixel){.opaque = colour != 0,
                              .color = ((entry >> 13) & 3) * 16 + colour,
                              .priority = (entry >> 15) & 1};
}

static int sprite_pixel(const struct sprite_line *s, int x, int line, struct sprite_pixel *out)
{
  int dx = x - s->x, dy = line - s->y;
  if (dx < 0 || dx >= s->visible_w || dy < 0 || dy >= s->h) return 0;
  if (s->hflip) dx = s->w - 1 - dx;
  if (s->vflip) dy = s->h - 1 - dy;
  int column = dx >> 3, row = dy >> 3;
  int tile = s->tile + column * (s->h >> 3) + row;
  uint32_t addr = (uint32_t)tile * 32u + (uint32_t)(dy & 7) * 4u + (uint32_t)((dx & 7) >> 1);
  uint8_t data = vdp.vram[addr & 0xffff];
  int colour = (dx & 1) ? (data & 0x0f) : (data >> 4);
  if (!colour) return 0;
  out->color = s->palette * 16 + colour;
  out->palette = s->palette;
  out->priority = s->priority;
  return 1;
}

static int line_sprites(int line, struct sprite_line *sprites)
{
  int h40 = screen_h40();
  int max_sprites = h40 ? 80 : 64;
  int line_limit = h40 ? 20 : 16;
  int pixel_limit = h40 ? 320 : 256;
  uint32_t base = (uint32_t)(vdp.reg[5] & (h40 ? 0x7e : 0x7f)) << 9;
  int index = 0, count = 0, pixels = 0;

  for (int processed = 0; processed < max_sprites; processed++) {
    uint32_t e = base + 8u * (unsigned)index;
    uint8_t size = vdp.vram[(e + 2) & 0xffff];
    int link = vdp.vram[(e + 3) & 0xffff] & 0x7f;
    uint16_t attr = vram16(e + 4);
    int x = vram16(e + 6) & 0x1ff;
    int y = (vram16(e) & 0x3ff) - 128;
    int h = ((size & 3) + 1) * 8;
    int w = (((size >> 2) & 3) + 1) * 8;
    if (line >= y && line < y + h) {
      /* A sprite at x 0 hides the ones after it, but only once another x has been seen on the line. */
      if (x == 0 && count > 0) break;
      if (x != 0) {
        if (count >= line_limit || pixels >= pixel_limit) break;
        int room = pixel_limit - pixels;
        sprites[count] = (struct sprite_line){.x = x - 128,
                                              .y = y,
                                              .w = w,
                                              .visible_w = w < room ? w : room,
                                              .h = h,
                                              .tile = attr & 0x7ff,
                                              .palette = (attr >> 13) & 3,
                                              .priority = (attr >> 15) & 1,
                                              .hflip = (attr >> 11) & 1,
                                              .vflip = (attr >> 12) & 1};
        pixels += sprites[count++].visible_w;
      }
    }
    if (link == 0 || link >= max_sprites) break;
    index = link;
  }
  return count;
}

static void put_pixel(uint32_t *out, int x, int index, int is_backdrop, int bright)
{
  out[x] = cram_color(index, bright);
  vdp.drawn_colour[x] = (uint8_t)index;
  vdp.drawn_backdrop[x] = (uint8_t)is_backdrop;
  vdp.drawn_brightness[x] = (int8_t)bright;
}

static int hscroll_line(int line)
{
  switch (vdp.reg[11] & 3) {
  case 0: return 0;
  case 1: return line & 7;
  case 2: return line & ~7;
  default: return line;
  }
}

static int in_window(int x, int line)
{
  int row = (vdp.reg[18] & 0x1f) * 8, column = (vdp.reg[17] & 0x1f) * 16;
  if ((vdp.reg[18] & 0x80) ? line >= row : line < row) return 1;
  return (vdp.reg[17] & 0x80) ? x >= column : x < column;
}

/* The highest of the three layers at a pixel, or -1 where all are transparent. */
static int top_colour(const struct sprite_pixel *sprite, const struct plane_pixel *a,
                      const struct plane_pixel *b)
{
  if (sprite && sprite->priority) return sprite->color;
  if (a->opaque && a->priority) return a->color;
  if (b->opaque && b->priority) return b->color;
  if (sprite) return sprite->color;
  if (a->opaque) return a->color;
  return b->opaque ? b->color : -1;
}

static int brightness(const struct sprite_pixel *sprite, int operator, int plane_priority)
{
  if (operator == 2) return -1;
  int normal = plane_priority || (sprite && sprite->priority) ||
               (sprite && sprite->palette < 3 && (sprite->color & 15) == 14);
  return (normal ? 0 : -1) + (operator == 1);
}

void vdp_render_line(int line)
{
  int width = vdp_display_width();
  uint32_t *out = vdp.fb + (size_t)line * VDP_FB_W;
  int backdrop = vdp.reg[7] & 0x3f;

  vdp.drawn_row = line;
  vdp.drawn_width = width;

  for (int x = width; x < VDP_FB_W; x++) out[x] = 0;

  if (!(vdp.reg[1] & 0x40)) {
    for (int x = 0; x < width; x++) put_pixel(out, x, backdrop, 1, 0);
    return;
  }

  int h40 = screen_h40();
  struct plane a = {(uint32_t)(vdp.reg[2] & 0x38) << 10, plane_width_cells(), plane_height_cells()};
  struct plane b = {(uint32_t)(vdp.reg[4] & 0x07) << 13, a.wcells, a.hcells};
  struct plane window = {(uint32_t)(vdp.reg[3] & (h40 ? 0x3c : 0x3e)) << 10, h40 ? 64 : 32, 32};
  uint32_t hscroll = ((uint32_t)(vdp.reg[13] & 0x3f) << 10) + 4u * (unsigned)hscroll_line(line);
  int hscroll_a = vram16(hscroll) & 0x3ff;
  int hscroll_b = vram16(hscroll + 2) & 0x3ff;
  int per_column = vdp.reg[11] & 0x04;

  struct sprite_line sprites[80];
  int nsprites = line_sprites(line, sprites);

  int shadow_mode = vdp.reg[12] & 0x08;
  int first = (vdp.reg[0] & 0x20) ? 8 : 0;

  for (int x = 0; x < first; x++) put_pixel(out, x, backdrop, 1, 0);
  for (int x = first; x < width; x++) {
    int column = per_column ? (x >> 4) * 2 : 0;
    struct plane_pixel pa =
        in_window(x, line)
            ? plane_pixel(&window, x, line)
            : plane_pixel(&a, x - hscroll_a, line + (vdp.vsram[column & 39] & 0x3ff));
    struct plane_pixel pb =
        plane_pixel(&b, x - hscroll_b, line + (vdp.vsram[(column + 1) & 39] & 0x3ff));

    struct sprite_pixel found;
    const struct sprite_pixel *sprite = NULL;
    for (int i = 0; i < nsprites && !sprite; i++)
      if (sprite_pixel(&sprites[i], x, line, &found)) sprite = &found;

    int operator = 0;
    if (shadow_mode && sprite && sprite->palette == 3 && (sprite->color & 15) >= 14) {
      operator = (sprite->color & 15) == 14 ? 1 : 2;
      sprite = NULL;
    }

    int index = top_colour(sprite, &pa, &pb);
    int bright = shadow_mode ? brightness(sprite, operator, pa.priority || pb.priority) : 0;
    put_pixel(out, x, index < 0 ? backdrop : index, index < 0, bright);
  }
}

void vdp_recolour_row(int line)
{
  uint32_t *out = vdp.fb + (size_t)line * VDP_FB_W;
  int border = vdp.reg[7] & VDP_BORDER_INDEX_MASK;

  for (int x = 0; x < vdp.drawn_width; x++) {
    int index = vdp.drawn_backdrop[x] ? border : (vdp.drawn_colour[x] & VDP_BORDER_INDEX_MASK);
    out[x] = cram_color(index, vdp.drawn_brightness[x]);
  }
}

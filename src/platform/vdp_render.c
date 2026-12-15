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

static int screen_h40(void)
{
  return vdp.reg[12] & 0x01;
}

int vdp_display_width(void)
{
  return screen_h40() ? 320 : 256;
}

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

static int plane_pixel(uint32_t base, int wcells, int hcells, int px, int py,
                       uint32_t *color, int *priority)
{
  int col = (px >> 3) & (wcells - 1);
  int row = (py >> 3) & (hcells - 1);
  uint16_t entry = vram16(base + 2u * (unsigned)(row * wcells + col));
  *priority = (entry >> 15) & 1;
  int tile = entry & 0x7ff;
  int x = px & 7, y = py & 7;
  if (entry & 0x0800) x = 7 - x;
  if (entry & 0x1000) y = 7 - y;
  uint32_t addr = (uint32_t)tile * 32u + (uint32_t)y * 4u + (uint32_t)(x >> 1);
  uint8_t data = vdp.vram[addr & 0xffff];
  int colour = (x & 1) ? (data & 0x0f) : (data >> 4);
  *color = (uint32_t)(((entry >> 13) & 3) * 16 + colour);
  return colour != 0;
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

void vdp_render_line(int line)
{
  int width = vdp_display_width();
  uint32_t *out = vdp.fb + (size_t)line * VDP_FB_W;
  int backdrop = vdp.reg[7] & 0x3f;

  vdp.drawn_row = line;
  vdp.drawn_width = width;

  for (int x = width; x < VDP_FB_W; x++) out[x] = 0;

  if (!(vdp.reg[1] & 0x40)) {
    uint32_t c = color_normal(backdrop);
    for (int x = 0; x < width; x++) {
      out[x] = c;
      vdp.drawn_colour[x] = (uint8_t)backdrop;
      vdp.drawn_backdrop[x] = 1;
      vdp.drawn_brightness[x] = 0;
    }
    return;
  }

  int h40 = screen_h40();
  int wcells = plane_width_cells();
  int hcells = plane_height_cells();
  int pw = wcells * 8, ph = hcells * 8;
  uint32_t base_a = (uint32_t)(vdp.reg[2] & 0x38) << 10;
  uint32_t base_b = (uint32_t)(vdp.reg[4] & 0x07) << 13;
  uint32_t base_w = h40 ? ((uint32_t)(vdp.reg[3] & 0x3c) << 10)
                        : ((uint32_t)(vdp.reg[3] & 0x3e) << 10);

  int hmode = vdp.reg[11] & 3;
  int hline = hmode == 0 ? 0 : hmode == 1 ? (line & 7) : hmode == 2 ? (line & ~7) : line;
  uint32_t hbase = ((uint32_t)(vdp.reg[13] & 0x3f) << 10) + 4u * (unsigned)hline;
  int hscroll_a = vram16(hbase) & 0x3ff;
  int hscroll_b = vram16(hbase + 2) & 0x3ff;

  int per_column = vdp.reg[11] & 0x04;
  int vscroll_a = vdp.vsram[0] & 0x3ff;
  int vscroll_b = vdp.vsram[1] & 0x3ff;

  int win_down = vdp.reg[18] & 0x80;
  int win_vert = win_down ? (line >= (vdp.reg[18] & 0x1f) * 8)
                          : (line < (vdp.reg[18] & 0x1f) * 8);
  int win_right = vdp.reg[17] & 0x80;
  int win_q = (vdp.reg[17] & 0x1f) * 16;
  int win_wcells = h40 ? 64 : 32;

  struct sprite_line sprites[80];
  int nsprites = 0;
  int max_sprites = h40 ? 80 : 64;
  int line_limit = h40 ? 20 : 16;
  int pixel_limit = h40 ? 320 : 256;
  uint32_t sprite_base = h40 ? ((uint32_t)(vdp.reg[5] & 0x7e) << 9)
                             : ((uint32_t)(vdp.reg[5] & 0x7f) << 9);
  int sprite_index = 0, processed = 0, line_sprites = 0, line_pixels = 0, seen_nonzero_x = 0;
  while (processed < max_sprites) {
    uint32_t e = sprite_base + 8u * (unsigned)sprite_index;
    int ypos = vram16(e) & 0x3ff;
    uint8_t sz = vdp.vram[(e + 2) & 0xffff];
    int link = vdp.vram[(e + 3) & 0xffff] & 0x7f;
    uint16_t attr = vram16(e + 4);
    int xraw = vram16(e + 6) & 0x1ff;
    int sy = ypos - 128;
    int sh = ((sz & 3) + 1) * 8;
    int sw = (((sz >> 2) & 3) + 1) * 8;
    processed++;
    if (line >= sy && line < sy + sh) {
      if (xraw == 0) {
        if (seen_nonzero_x) break;
      } else {
        seen_nonzero_x = 1;
        if (line_sprites >= line_limit || line_pixels >= pixel_limit) break;
        int room = pixel_limit - line_pixels;
        struct sprite_line *s = &sprites[nsprites++];
        s->x = xraw - 128;
        s->y = sy;
        s->w = sw;
        s->visible_w = sw < room ? sw : room;
        s->h = sh;
        s->tile = attr & 0x7ff;
        s->palette = (attr >> 13) & 3;
        s->priority = (attr >> 15) & 1;
        s->hflip = (attr >> 11) & 1;
        s->vflip = (attr >> 12) & 1;
        line_sprites++;
        line_pixels += s->visible_w;
      }
    }
    if (link == 0 || link >= max_sprites) break;
    sprite_index = link;
  }

  int shadow_mode = vdp.reg[12] & 0x08;
  int left_blank = vdp.reg[0] & 0x20;

  for (int x = 0; x < width; x++) {
    if (left_blank && x < 8) {
      out[x] = color_normal(backdrop);
      vdp.drawn_colour[x] = (uint8_t)backdrop;
      vdp.drawn_backdrop[x] = 1;
      vdp.drawn_brightness[x] = 0;
      continue;
    }

    int in_window = win_vert || (win_right ? (x >= win_q) : (x < win_q));
    int px = (x - hscroll_a) & (pw - 1);
    int py;
    if (per_column) {
      int k = x >> 4;
      py = (line + (vdp.vsram[(2 * k) & 39] & 0x3ff)) & (ph - 1);
    } else {
      py = (line + vscroll_a) & (ph - 1);
    }
    uint32_t acolor = 0;
    int aprio = 0;
    int aopaque;
    if (in_window) {
      aopaque = plane_pixel(base_w, win_wcells, 32, x, line, &acolor, &aprio);
    } else {
      aopaque = plane_pixel(base_a, wcells, hcells, px, py, &acolor, &aprio);
    }

    int bx = (x - hscroll_b) & (pw - 1);
    int by;
    if (per_column) {
      int k = x >> 4;
      by = (line + (vdp.vsram[(2 * k + 1) & 39] & 0x3ff)) & (ph - 1);
    } else {
      by = (line + vscroll_b) & (ph - 1);
    }
    uint32_t bcolor = 0;
    int bprio = 0;
    int bopaque = plane_pixel(base_b, wcells, hcells, bx, by, &bcolor, &bprio);

    struct sprite_pixel sp;
    int have_sprite = 0;
    for (int i = 0; i < nsprites; i++) {
      if (sprite_pixel(&sprites[i], x, line, &sp)) {
        have_sprite = 1;
        break;
      }
    }

    int operator = 0;
    if (shadow_mode && have_sprite && sp.palette == 3 && (sp.color & 15) >= 14) {
      operator = (sp.color & 15) == 14 ? 1 : 2;
      have_sprite = 0;
    }

    int index, bright = 0;
    int backdrop_pixel = 0;
    if (have_sprite && sp.priority) index = sp.color;
    else if (aopaque && aprio) index = (int)acolor;
    else if (bopaque && bprio) index = (int)bcolor;
    else if (have_sprite) index = sp.color;
    else if (aopaque) index = (int)acolor;
    else if (bopaque) index = (int)bcolor;
    else {
      index = backdrop;
      backdrop_pixel = 1;
    }

    if (shadow_mode) {
      int normal = aprio || bprio || (have_sprite && sp.priority);
      if (have_sprite && sp.palette < 3 && (sp.color & 15) == 14) normal = 1;
      bright = normal ? 0 : -1;
      if (operator == 1) bright = bright < 0 ? 0 : 1;
      else if (operator == 2) bright = -1;
    }
    out[x] = cram_color(index, bright);
    vdp.drawn_colour[x] = (uint8_t)index;
    vdp.drawn_backdrop[x] = (uint8_t)backdrop_pixel;
    vdp.drawn_brightness[x] = (int8_t)bright;
  }
}

void vdp_recolour_row(int line)
{
  uint32_t *out = vdp.fb + (size_t)line * VDP_FB_W;
  int border = vdp.reg[7] & VDP_BORDER_INDEX_MASK;

  for (int x = 0; x < vdp.drawn_width; x++) {
    int index = vdp.drawn_backdrop[x] ? border
                                      : (vdp.drawn_colour[x] & VDP_BORDER_INDEX_MASK);
    out[x] = cram_color(index, vdp.drawn_brightness[x]);
  }
}

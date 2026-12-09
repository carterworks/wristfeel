#include <stdio.h>
#include <string.h>

#include "vdp.h"

struct vdp vdp;

#define SAT_BASE 0xF800u
#define TEST_LINE 40
#define SOLID_TILE 1
#define BACKDROP_INDEX 0
#define SPRITE_COLOUR_INDEX 1
#define OFFSCREEN_X 330

static int failures;
static int filler_count;

static void check(int ok, const char *what)
{
  if (!ok) {
    printf("NOT OK %s\n", what);
    failures++;
  } else {
    printf("ok %s\n", what);
  }
}

static void setup(void)
{
  memset(&vdp, 0, sizeof vdp);
  vdp.reg[1] = 0x44;
  vdp.reg[12] = 0x81;
  vdp.reg[5] = (uint8_t)(SAT_BASE >> 9);
  vdp.reg[7] = BACKDROP_INDEX;
  vdp.cram[SPRITE_COLOUR_INDEX] = 0x000E;
}

static void put_sprite(int index, int x, int y, int width_cells, int link)
{
  uint8_t *e = vdp.vram + SAT_BASE + 8u * (unsigned)index;
  int ypos = y + 128, xpos = x + 128;
  e[0] = (uint8_t)(ypos >> 8);
  e[1] = (uint8_t)ypos;
  e[2] = (uint8_t)((width_cells - 1) << 2);
  e[3] = (uint8_t)link;
  e[4] = 0;
  e[5] = SOLID_TILE;
  e[6] = (uint8_t)(xpos >> 8);
  e[7] = (uint8_t)xpos;
  for (int t = 0; t < width_cells; t++) memset(vdp.vram + 32u * (unsigned)(SOLID_TILE + t), 0x11, 32);
}

static int sprite_at(int x)
{
  return vdp.fb[TEST_LINE * VDP_FB_W + x] == 0xEEu << 16;
}

static int count_sprite_pixels(int x0, int x1)
{
  int n = 0;
  for (int x = x0; x < x1; x++) n += sprite_at(x);
  return n;
}

static void put_filler(int pixels)
{
  int i = 0;
  for (; pixels >= 32; pixels -= 32, i++) put_sprite(i, OFFSCREEN_X, TEST_LINE, 4, i + 1);
  if (pixels) {
    put_sprite(i, OFFSCREEN_X, TEST_LINE, pixels / 8, i + 1);
    i++;
  }
  filler_count = i;
}

/* Off-screen sprites fill 312 of the H40 line's 320 sprite pixels; the next sprite
   is two cells wide, so only its first cell fits. The reference draws that cell
   (docs/hw/platform_spec.md section 10, measured on round1_long). */
static void test_overflowing_sprite_keeps_first_cell(void)
{
  setup();
  put_filler(312);
  put_sprite(filler_count, 100, TEST_LINE, 2, filler_count + 1);
  put_sprite(filler_count + 1, 200, TEST_LINE, 1, 0);
  vdp_render_line(TEST_LINE);
  check(count_sprite_pixels(100, 108) == 8, "dot-limit: first cell of the overflowing sprite is drawn");
  check(count_sprite_pixels(108, 116) == 0, "dot-limit: second cell of the overflowing sprite is cut");
  check(count_sprite_pixels(200, 208) == 0, "dot-limit: sprites after the limit are not drawn");
}

static void test_sprite_that_fits_exactly_is_whole(void)
{
  setup();
  put_filler(304);
  put_sprite(filler_count, 100, TEST_LINE, 2, filler_count + 1);
  put_sprite(filler_count + 1, 200, TEST_LINE, 1, 0);
  vdp_render_line(TEST_LINE);
  check(count_sprite_pixels(100, 116) == 16, "dot-limit: a sprite ending exactly at 320 is whole");
  check(count_sprite_pixels(200, 208) == 0, "dot-limit: nothing after an exactly full line");
}

int main(void)
{
  test_overflowing_sprite_keeps_first_cell();
  test_sprite_that_fits_exactly_is_whole();
  if (failures) {
    printf("FAIL: check-platform-render %d failed\n", failures);
    return 1;
  }
  printf("PASS: check-platform-render\n");
  return 0;
}

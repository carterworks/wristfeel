#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define BOUNDS_ENTRY_SHIFT 2
#define PAL_MASKED_SCENE_LIMIT 0x28
#define PAL_KEEP_HEIGHT_SCENE_BITS 0xA4100u
#define PAL_HEIGHT_TRIM 0x10u
#define SCENE_TOP_MARGIN_A 0x13u
#define SCENE_LEFT_MARGIN 0x14u
#define SCENE_TOP_MARGIN_B 0x2Au
#define TOP_MARGIN 0x10u
#define LEFT_MARGIN 0x60u
#define PLANE_B_WIDTH 0x6C0u
#define PLANE_B_HEIGHT 0x120u
#define TALL_PLANE_B_SCENE 0x08u
#define TALL_PLANE_B_HEIGHT 0x300u

void hand_00890C(struct cpu *c)
{
  SYNC(0x00890C);
  uint8_t scene = scene_id_read();
  uint32_t entry = (uint32_t)scene << BOUNDS_ENTRY_SHIFT;
  c->d[0] = entry;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | scene;
  c->a[2] = scene_camera_bounds_table;
  /* lea ($F000).w sign-extends the short address */
  c->a[1] = (uint32_t)(int32_t)(int16_t)camera_max_x;
  wr16(camera_min_x, 0);
  wr16(camera_min_y, 0);
  uint32_t bounds = scene_camera_bounds_table + entry;
  wr16(camera_max_x, scene_camera_bounds_max_x_read(bounds));
  wr16(camera_max_y, scene_camera_bounds_max_y_read(bounds));
  uint8_t pal = is_pal_read();
  m68k_flags_logic8(c, pal);
  /* lsl.l #2 of a byte shifts out a zero bit into X */
  c->x = 0;
  CHARGE(28 + 84 + 28 + 84 + 84 + 56 + 112 + 112 + 154 + 154 + 84);
  if (pal == 0) {
    CHARGE(70);
  } else {
    CHARGE(56);
    SYNC(0x00893E);

    scene = scene_id_read();
    c->d[2] = scene;
    CHARGE(28 + 84 + 56);
    int keeps_height = 0;
    if ((int8_t)scene < PAL_MASKED_SCENE_LIMIT) {
      c->d[3] = PAL_KEEP_HEIGHT_SCENE_BITS;
      keeps_height = (PAL_KEEP_HEIGHT_SCENE_BITS >> (scene & 31)) & 1;
      CHARGE(56 + 84 + 42);
    } else {
      CHARGE(70);
    }
    if (keeps_height) {
      /* btst sets only Z, and the bit it found set leaves the move.l flags as they were */
      m68k_flags_move32(c, PAL_KEEP_HEIGHT_SCENE_BITS);
      CHARGE(70);
    } else {
      if ((int8_t)scene < PAL_MASKED_SCENE_LIMIT) {
        CHARGE(56);
      }
      uint16_t height = rd16(camera_max_y);
      uint16_t trimmed = (uint16_t)(height - PAL_HEIGHT_TRIM);
      wr16(camera_max_y, trimmed);
      m68k_flags_sub16(c, PAL_HEIGHT_TRIM, height, trimmed);
      /* subi sets X like C */
      c->x = c->c;
      CHARGE(140);
      if ((int16_t)trimmed >= 0) {
        CHARGE(70);
      } else {
        wr16(camera_max_y, 0);
        m68k_flags_move16(c, 0);
        CHARGE(84 + 112);
      }
    }
  }
  SYNC(0x008964);

  uint16_t scene_word = (uint16_t)c->d[1];
  CHARGE(0);
  if (scene_word == SCENE_TOP_MARGIN_A) {
    wr16(camera_min_y, TOP_MARGIN);
    CHARGE(56 + 56 + 112);
  } else {
    CHARGE(56 + 70);
  }
  if (scene_word == SCENE_LEFT_MARGIN) {
    wr16(camera_min_x, LEFT_MARGIN);
    CHARGE(56 + 56 + 112);
  } else {
    CHARGE(56 + 70);
  }
  if (scene_word == SCENE_TOP_MARGIN_B) {
    wr16(camera_min_y, TOP_MARGIN);
    m68k_flags_move16(c, TOP_MARGIN);
    CHARGE(56 + 56 + 112);
  } else {
    m68k_flags_cmp16(c, SCENE_TOP_MARGIN_B, scene_word,
                     (uint16_t)(scene_word - SCENE_TOP_MARGIN_B));
    CHARGE(56 + 70);
  }
  SYNC(0x008988);

  /* lea ($F080).w sign-extends the short address */
  c->a[1] = (uint32_t)(int32_t)(int16_t)plane_b_max_x;
  wr16(plane_b_min_x, 0);
  wr16(plane_b_max_x, PLANE_B_WIDTH);
  wr16(plane_b_min_y, 0);
  wr16(plane_b_max_y, PLANE_B_HEIGHT);
  scene_word = (uint16_t)c->d[1];
  CHARGE(56 + 112 + 112 + 112 + 112 + 56);
  if (scene_word == TALL_PLANE_B_SCENE) {
    wr16(plane_b_max_y, TALL_PLANE_B_HEIGHT);
    m68k_flags_move16(c, TALL_PLANE_B_HEIGHT);
    CHARGE(56 + 112);
  } else {
    m68k_flags_cmp16(c, TALL_PLANE_B_SCENE, scene_word,
                     (uint16_t)(scene_word - TALL_PLANE_B_SCENE));
    CHARGE(70);
  }
  CHARGE(112);
  m68k_rts(c);
}

#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FIRST_SCENE_ID 3
#define SCENE_FLAG_BIT 0x01
#define SCORE_PER_FLAG 500
#define SCENES_PER_GROUP 2

void hand_05B492(struct cpu *c)
{
  SYNC(0x05B492);

  c->d[4] = 0;
  uint8_t loaded_scene = scene_loaded_id_read();
  uint16_t scene_offset = (uint16_t)(loaded_scene - FIRST_SCENE_ID);
  c->d[0] = scene_offset;
  /* X is the borrow of subq.w; the counting addq.w below clears it when it runs. */
  c->x = loaded_scene < FIRST_SCENE_ID;
  c->a[3] = (uint32_t)(int16_t)scene_progress_flags + (uint32_t)(int16_t)scene_offset;
  c->d[7] = SCENES_PER_GROUP - 1;
  m68k_flags_move32(c, c->d[7]);
  CHARGE(70 + 28 + 28 + 84 + 28 + 56 + 56 + 28);

  for (;;) {
    SYNC(0x05B56C);
    uint8_t progress_flags = rd8(c->a[3]);
    c->a[3] += 1;
    uint32_t clocks = 84;
    c->z = (uint8_t)((progress_flags & SCENE_FLAG_BIT) == 0);
    if (progress_flags & SCENE_FLAG_BIT) {
      uint16_t count = (uint16_t)c->d[4];
      uint16_t counted = (uint16_t)(count + 1);
      c->d[4] = (c->d[4] & 0xFFFF0000u) | counted;
      m68k_flags_add16(c, 1, count, counted);
      clocks += 56 + 28;
    } else {
      clocks += 70;
    }
    uint16_t remaining = (uint16_t)(c->d[7] - 1);
    c->d[7] = (c->d[7] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFF) {
      CHARGE(clocks + 98);
      break;
    }
    CHARGE(clocks + 70);
  }

  uint32_t flag_score = (uint32_t)(uint16_t)c->d[4] * SCORE_PER_FLAG;
  c->d[4] = flag_score;
  m68k_flags_move32(c, flag_score);
  CHARGE(294 + 2 * 6 * 7 + 112);
  m68k_rts(c);
}

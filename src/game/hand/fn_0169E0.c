#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define HALF_DIRECTION 4
#define DIRECTION_SHIFT 3
#define FRAME_ROW_BYTES 4
#define KEPT_FLAG_BITS 0x3F
#define MODE_SHIFT 4
#define SHARED_MODE 4
#define SHARED_MODE_COLUMN 3
#define FIRST_UPRIGHT_FRAME 3
#define UPSIDE_DOWN_BIT 0x40

static uint32_t with_low_word(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFF0000u) | (value & 0xFFFFu);
}

void hand_0169E0(struct cpu *c)
{
  SYNC(0x0169E0);

  uint32_t object = c->a[0];
  /* movea.w sign-extends the owner's word address, so a1 carries the high byte. */
  uint32_t owner = (uint32_t)(int32_t)(int16_t)level_object_owner_read(object);
  c->a[1] = owner;
  uint8_t angle = (uint8_t)(player_object_layout_move_angle_read(owner) + HALF_DIRECTION);
  uint32_t direction = (uint32_t)(angle >> DIRECTION_SHIFT);
  c->d[1] = direction;
  c->d[0] = direction * FRAME_ROW_BYTES;
  uint8_t kept = (uint8_t)(object_slot_flags_read(object) & KEPT_FLAG_BITS);
  c->a[2] = owner_angle_flip_table;
  uint8_t flip = rd8(owner_angle_flip_table + direction);
  c->d[3] = flip;
  uint8_t oriented = (uint8_t)(kept | flip);
  c->d[2] = oriented;
  object_slot_flags_write(object, oriented);
  c->a[2] = owner_angle_frame_table;
  uint8_t mode = player_object_layout_interaction_mode_read(owner);
  c->d[2] = mode;
  m68k_flags_move8(c, mode);
  c->x = 0;
  CHARGE(84 + 28 + 28 + 84 + 28 + 84 + 28 + 28 + 28 + 28 + 84 + 84 + 28 + 98 + 28 + 84 + 84 + 28 +
         84);

  SYNC(0x016A1A);
  uint16_t column = (uint16_t)(mode >> MODE_SHIFT);
  CHARGE(98 + 56);
  if (column == SHARED_MODE) {
    column = SHARED_MODE_COLUMN;
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }
  c->d[2] = column;
  uint16_t frame_offset = (uint16_t)(c->d[0] + column);
  c->d[0] = with_low_word(c->d[0], frame_offset);
  uint8_t frame = rd8(c->a[2] + (uint32_t)(int32_t)(int16_t)frame_offset);
  object_slot_frame_write(object, frame);
  m68k_flags_cmp8(c, FIRST_UPRIGHT_FRAME, frame, (uint8_t)(frame - FIRST_UPRIGHT_FRAME));
  CHARGE(28 + 154 + 112);
  if (frame >= FIRST_UPRIGHT_FRAME) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  uint8_t enable = routine_2c_object_vertical_flip_enable_read(object);
  m68k_flags_move8(c, enable);
  if (enable == 0) {
    CHARGE(56 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }
  uint8_t flags = object_slot_flags_read(object);
  object_slot_flags_write(object, (uint8_t)(flags | UPSIDE_DOWN_BIT));
  c->z = (uint8_t)((flags & UPSIDE_DOWN_BIT) == 0);
  CHARGE(56 + 84 + 56 + 140 + 112);
  m68k_rts(c);
}

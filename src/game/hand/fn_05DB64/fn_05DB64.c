#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FLAGS_BIT_3 0x08
#define MIRROR_BIT 0x80
#define TILE_BASE 0x6680
#define LAYER 3
#define ANIMATION 8
#define FIRST_FRAME 0

void hand_05DB64(struct cpu *c)
{
  SYNC(0x05DB64);

  uint32_t object = c->a[6];
  object_slot_script_write(object, level_object_slot_46_sprite_script);
  object_slot_flags_write(object, (uint8_t)(object_slot_flags_read(object) | FLAGS_BIT_3));
  object_slot_tile_base_write(object, TILE_BASE);
  object_slot_layer_write(object, LAYER);
  object_slot_animation_write(object, ANIMATION);
  object_slot_frame_write(object, FIRST_FRAME);
  uint16_t record = (uint16_t)c->a[0];
  object_slot_sprite_record_write(object, record);
  m68k_flags_move16(c, record);

  uint8_t flags = object_slot_flags_read(object);
  object_slot_flags_write(object, (uint8_t)(flags | MIRROR_BIT));
  /* Z is the bit test of the last bset, made before bit 7 is set. */
  c->z = (uint8_t)((flags & MIRROR_BIT) == 0);

  CHARGE(168 + 140 + 112 + 112 + 112 + 112 + 84 + 140 + 112);
  m68k_rts(c);
}

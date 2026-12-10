#include "platform.h"
#include "run.h"

#include <stddef.h>

const int plat_test_configurations = 1;
const int plat_interactive = 0;

int plat_init(const char *title, int scale)
{
  (void)title;
  (void)scale;
  return 1;
}

void plat_shutdown(void)
{
}

void plat_present(const uint32_t *pixels, int width, int height)
{
  (void)pixels;
  (void)width;
  (void)height;
}

unsigned plat_poll_pad(int player)
{
  (void)player;
  return 0;
}

int plat_quit_requested(void)
{
  return 0;
}

const char *plat_quit_reason(void)
{
  return NULL;
}

void plat_take_frame_notes(struct plat_frame_notes *notes)
{
  *notes = (struct plat_frame_notes){ 0 };
}

void plat_keep_keyboard(int keep)
{
  (void)keep;
}

void plat_audio_submit(const int16_t *stereo_samples, int frame_count)
{
  (void)stereo_samples;
  (void)frame_count;
}

void plat_pace_frame(void)
{
}

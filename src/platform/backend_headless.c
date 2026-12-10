#include "platform.h"
#include "run.h"

const int plat_test_configurations = 1;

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

void plat_audio_submit(const int16_t *stereo_samples, int frame_count)
{
  (void)stereo_samples;
  (void)frame_count;
}

void plat_pace_frame(void)
{
}

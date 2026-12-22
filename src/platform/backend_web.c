#include "platform.h"
#include "hw.h"
#include "run.h"

#include <emscripten.h>

const int plat_test_configurations = 0;
const int plat_interactive = 0;

EM_JS(void, web_present, (const uint32_t *pixels, int width, int height, unsigned frame), {
  Module.webPresent(pixels, width, height, frame);
});

EM_JS(unsigned, web_poll_pad, (int player, unsigned frame), {
  return Module.webPollPad(player, frame) >>> 0;
});

EM_JS(int, web_quit, (void), {
  return Module.webQuitRequested() ? 1 : 0;
});

EM_JS(void, web_audio, (const int16_t *samples, int frame_count), {
  Module.webAudio(samples, frame_count);
});

EM_JS(void, web_pace, (void), {
  Module.webPace();
});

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
  if (!pixels || width <= 0 || height <= 0) return;
  if (width > 320) width = 320;
  if (height > 224) height = 224;
  web_present(pixels, width, height, hw_frame);
}

unsigned plat_poll_pad(int player)
{
  return web_poll_pad(player, hw_frame);
}

int plat_quit_requested(void)
{
  return web_quit();
}

const char *plat_quit_reason(void)
{
  return "the page asked the game to quit";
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
  if (!stereo_samples || frame_count <= 0) return;
  web_audio(stereo_samples, frame_count);
}

void plat_pace_frame(void)
{
  web_pace();
}

#ifndef PLATFORM_H
#define PLATFORM_H

#include <stdint.h>

int plat_init(const char *title, int scale);
void plat_shutdown(void);
void plat_present(const uint32_t *pixels, int width, int height);
unsigned plat_poll_pad(int player);
int plat_quit_requested(void);
void plat_audio_submit(const int16_t *stereo_samples, int frame_count);
void plat_pace_frame(void);

/* Only the SDL back end has a probe; the headless and browser back ends do not define it. */
__attribute__((weak)) void plat_audio_probe_entry(int argc, char **argv);

#endif

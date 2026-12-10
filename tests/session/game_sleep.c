#include "hw.h"
#include "sound.h"

#include <stdio.h>
#include <stdlib.h>
#include <time.h>

/* SDL_INPUT_GAME_SLEEP=FRAME:MILLISECONDS sleeps once inside the game's own
   frame work, outside every call the audio log measures, while SDL's audio
   thread keeps draining the queue: what the host does to the game when
   another program takes the CPU. A SIGSTOP would also stop the audio thread
   and leave the queue full. */
size_t __real_sound_frame_end(int64_t end, int16_t *stereo_out, size_t capacity);

size_t __wrap_sound_frame_end(int64_t end, int16_t *stereo_out, size_t capacity)
{
  static int configured, slept;
  static unsigned sleep_frame, sleep_ms;

  if (!configured) {
    const char *spec = getenv("SDL_INPUT_GAME_SLEEP");

    configured = 1;
    if (spec && *spec && sscanf(spec, "%u:%u", &sleep_frame, &sleep_ms) != 2) {
      fprintf(stderr, "game-sleep: SDL_INPUT_GAME_SLEEP must look like FRAME:MILLISECONDS\n");
      exit(3);
    }
  }
  if (sleep_ms && !slept && hw_frame >= sleep_frame) {
    struct timespec pause = { sleep_ms / 1000, (long)(sleep_ms % 1000) * 1000000L };

    slept = 1;
    nanosleep(&pause, NULL);
  }
  return __real_sound_frame_end(end, stereo_out, capacity);
}

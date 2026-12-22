#ifndef RUN_H
#define RUN_H

extern const int plat_interactive;

const char *plat_quit_reason(void);

struct plat_frame_notes {
  unsigned audio_refills, audio_dropped;
  unsigned queued_before, queued_after;
  unsigned events;
  double events_ms, present_ms;
};
void plat_take_frame_notes(struct plat_frame_notes *notes);

void plat_keep_keyboard(int keep);

#endif

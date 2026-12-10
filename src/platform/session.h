#ifndef SESSION_H
#define SESSION_H

#include <stdarg.h>
#include <stddef.h>

/* The exit line and the session movie of the player's binary. Nothing here
   acts until session_guard() has run, so a binary that never calls it exits
   and prints exactly as before. */

enum {
  SESSION_EXIT_QUIT = 0,
  SESSION_EXIT_START_FAILED = 2,
  SESSION_EXIT_TRAP = 3,
  SESSION_EXIT_SIGNAL_BASE = 128,
};

void session_guard(void);
int session_open(const char *dir);
void session_record(unsigned frame, unsigned buttons);
void session_running(void);
void session_frames_done(unsigned frames);
int session_quit_signal(void);
const char *session_signal_name(int sig);
const char *session_movie_path(void);
int session_note_report(const char *path);
int session_binary_directory(char *dir, size_t size, const char *leaf);
void session_keep_newest(const char *dir, const char *suffix);
struct plat_frame_notes;
void session_frame_timing(unsigned frame, double work_ms, double cpu_ms, const struct plat_frame_notes *notes);
void session_note_exit(int status, const char *fmt, ...) __attribute__((format(printf, 2, 3)));
_Noreturn void session_exit(int status, const char *fmt, ...) __attribute__((format(printf, 2, 3)));

/* What run.c calls, through plat_session (run.h). */
struct session_hooks {
  int (*open)(const char *dir);
  void (*record)(unsigned frame, unsigned buttons);
  void (*running)(void);
  void (*frames_done)(unsigned frames);
  int (*quit_signal)(void);
  const char *(*signal_name)(int sig);
  void (*note_exit)(int status, const char *fmt, va_list args) __attribute__((format(printf, 2, 0)));
  void (*frame_timing)(unsigned frame, double work_ms, double cpu_ms, const struct plat_frame_notes *notes);
};

extern const struct session_hooks session_hooks;

#endif

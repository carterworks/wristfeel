#ifndef MOVIE_H
#define MOVIE_H

/* Input movie: text lines "<frame> <buttons>", buttons from UDLRABCS or "." for none.
   A line holds from its frame until the next line's frame. '#' starts a comment. */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum {
  PAD_UP = 0x01, PAD_DOWN = 0x02, PAD_LEFT = 0x04, PAD_RIGHT = 0x08,
  PAD_B = 0x10, PAD_C = 0x20, PAD_A = 0x40, PAD_START = 0x80,
};

struct movie {
  unsigned count;
  struct { unsigned frame, buttons; } *events;
};

static inline int movie_load(struct movie *m, const char *path)
{
  FILE *f = fopen(path, "r");
  if (!f) return 0;
  char line[256];
  unsigned cap = 0;
  m->count = 0;
  m->events = NULL;
  while (fgets(line, sizeof(line), f)) {
    unsigned frame;
    char keys[64];
    if (line[0] == '#' || sscanf(line, "%u %63s", &frame, keys) != 2) continue;
    unsigned b = 0;
    for (char *k = keys; *k; k++) {
      switch (*k) {
        case 'U': b |= PAD_UP; break;
        case 'D': b |= PAD_DOWN; break;
        case 'L': b |= PAD_LEFT; break;
        case 'R': b |= PAD_RIGHT; break;
        case 'A': b |= PAD_A; break;
        case 'B': b |= PAD_B; break;
        case 'C': b |= PAD_C; break;
        case 'S': b |= PAD_START; break;
      }
    }
    if (m->count == cap) {
      cap = cap ? cap * 2 : 64;
      m->events = realloc(m->events, cap * sizeof(*m->events));
    }
    m->events[m->count].frame = frame;
    m->events[m->count].buttons = b;
    m->count++;
  }
  fclose(f);
  return 1;
}

static inline unsigned movie_buttons(const struct movie *m, unsigned frame)
{
  unsigned b = 0;
  for (unsigned i = 0; i < m->count && m->events[i].frame <= frame; i++)
    b = m->events[i].buttons;
  return b;
}

#endif

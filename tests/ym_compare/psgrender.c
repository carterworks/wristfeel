#include "psg.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct sink {
  FILE *raw;
  uint64_t samples;
};

static int16_t buffer[4096];

static void flush_to(struct psg *psg, struct sink *sink, uint64_t time)
{
  for (;;) {
    size_t count = psg_samples_until(psg, time);
    if (count == 0) break;
    if (count > sizeof buffer / sizeof buffer[0]) count = sizeof buffer / sizeof buffer[0];
    psg_run_until(psg, time, buffer, count);
    if (sink->raw != NULL) {
      size_t written = fwrite(buffer, sizeof buffer[0], count, sink->raw);
      if (written != count) {
        fprintf(stderr, "psgrender: short write\n");
        exit(1);
      }
    }
    sink->samples += count;
    if (sink->samples >= (uint64_t)1 << 40) break;
  }
}

int main(int argc, char **argv)
{
  const char *log_path = NULL, *raw_path = NULL;
  struct psg *psg;
  struct sink sink;
  FILE *log;
  char line[256];
  uint64_t last_time = 0, writes = 0;
  int i;

  for (i = 1; i < argc; i++) {
    if (!strcmp(argv[i], "--log") && i + 1 < argc) log_path = argv[++i];
    else if (!strcmp(argv[i], "--out") && i + 1 < argc) raw_path = argv[++i];
    else {
      fprintf(stderr, "usage: psgrender --log FILE --out FILE.raw\n");
      return 2;
    }
  }
  if (log_path == NULL || raw_path == NULL) {
    fprintf(stderr, "psgrender: --log and --out are required\n");
    return 2;
  }

  log = fopen(log_path, "r");
  if (log == NULL) {
    fprintf(stderr, "psgrender: cannot open %s\n", log_path);
    return 1;
  }
  memset(&sink, 0, sizeof sink);
  sink.raw = fopen(raw_path, "wb");
  if (sink.raw == NULL) {
    fprintf(stderr, "psgrender: cannot create %s\n", raw_path);
    return 1;
  }

  psg = malloc(sizeof *psg);
  if (psg == NULL) {
    fprintf(stderr, "psgrender: out of memory\n");
    return 1;
  }
  psg_reset(psg);

  while (fgets(line, sizeof line, log) != NULL) {
    unsigned long long time;
    char kind[32];

    if (sscanf(line, "end %llu", &time) == 1) {
      flush_to(psg, &sink, time);
      if (time > last_time) last_time = time;
      continue;
    }
    if (sscanf(line, "%llu %31s", &time, kind) != 2) continue;
    if (strcmp(kind, "psg") == 0) {
      unsigned value;
      if (sscanf(line, "%llu %31s %u", &time, kind, &value) != 3) continue;
      flush_to(psg, &sink, time);
      psg_write(psg, (uint8_t)value, time);
      writes++;
    }
    if (time > last_time) last_time = time;
  }
  flush_to(psg, &sink, last_time);

  fclose(sink.raw);
  fclose(log);
  free(psg);

  fprintf(stderr, "psgrender: %llu samples, %llu writes\n",
          (unsigned long long)sink.samples, (unsigned long long)writes);
  return 0;
}

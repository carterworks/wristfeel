#include "ym2612.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct sink {
  FILE *raw;
  FILE *wav;
  FILE *status;
  uint64_t samples;
};

static int16_t buffer[4096 * 2];

static void write_samples(struct sink *sink, size_t count)
{
  size_t written;

  if (sink->raw != NULL) {
    written = fwrite(buffer, sizeof(int16_t) * 2, count, sink->raw);
    if (written != count) {
      fprintf(stderr, "ymrender: short write to raw output\n");
      exit(1);
    }
  }
  if (sink->wav != NULL) {
    written = fwrite(buffer, sizeof(int16_t) * 2, count, sink->wav);
    if (written != count) {
      fprintf(stderr, "ymrender: short write to wav output\n");
      exit(1);
    }
  }
  sink->samples += count;
}

static void flush_to(struct ym2612 *ym, struct sink *sink, uint64_t time)
{
  for (;;) {
    size_t count = ym2612_run_until(ym, time, buffer, 4096);
    if (count == 0) break;
    write_samples(sink, count);
  }
}

static void wav_header(FILE *file)
{
  uint8_t header[44];
  uint32_t value;

  memset(header, 0, sizeof header);
  memcpy(header, "RIFF", 4);
  memcpy(header + 8, "WAVEfmt ", 8);
  value = 16;
  memcpy(header + 16, &value, 4);
  value = 1;
  memcpy(header + 20, &value, 2);
  value = 2;
  memcpy(header + 22, &value, 2);
  value = YM2612_SAMPLE_RATE;
  memcpy(header + 24, &value, 4);
  value = YM2612_SAMPLE_RATE * 4;
  memcpy(header + 28, &value, 4);
  value = 4;
  memcpy(header + 32, &value, 2);
  value = 16;
  memcpy(header + 34, &value, 2);
  memcpy(header + 36, "data", 4);
  fwrite(header, 1, sizeof header, file);
}

static void wav_finish(FILE *file, uint64_t samples)
{
  uint32_t data = (uint32_t)(samples * 4);
  uint32_t chunk = data + 36;

  if (fseek(file, 4, SEEK_SET) != 0) return;
  fwrite(&chunk, 4, 1, file);
  fseek(file, 40, SEEK_SET);
  fwrite(&data, 4, 1, file);
  fseek(file, 0, SEEK_END);
}

int main(int argc, char **argv)
{
  const char *log_path = NULL, *raw_path = NULL, *wav_path = NULL, *status_path = NULL;
  struct ym2612 *ym;
  struct sink sink;
  FILE *log;
  char line[256];
  uint64_t last_time = 0, writes = 0, reads = 0;
  int i;

  for (i = 1; i < argc; i++) {
    if (!strcmp(argv[i], "--log") && i + 1 < argc) log_path = argv[++i];
    else if (!strcmp(argv[i], "--out") && i + 1 < argc) raw_path = argv[++i];
    else if (!strcmp(argv[i], "--wav") && i + 1 < argc) wav_path = argv[++i];
    else if (!strcmp(argv[i], "--status-log") && i + 1 < argc) status_path = argv[++i];
    else {
      fprintf(stderr,
              "usage: ymrender --log FILE --out FILE.raw [--wav FILE.wav] "
              "[--status-log FILE]\n");
      return 2;
    }
  }
  if (log_path == NULL || raw_path == NULL) {
    fprintf(stderr, "ymrender: --log and --out are required\n");
    return 2;
  }

  log = fopen(log_path, "r");
  if (log == NULL) {
    fprintf(stderr, "ymrender: cannot open %s\n", log_path);
    return 1;
  }
  memset(&sink, 0, sizeof sink);
  sink.raw = fopen(raw_path, "wb");
  if (sink.raw == NULL) {
    fprintf(stderr, "ymrender: cannot create %s\n", raw_path);
    return 1;
  }
  if (wav_path != NULL) {
    sink.wav = fopen(wav_path, "wb");
    if (sink.wav == NULL) {
      fprintf(stderr, "ymrender: cannot create %s\n", wav_path);
      return 1;
    }
    wav_header(sink.wav);
  }
  if (status_path != NULL) {
    sink.status = fopen(status_path, "w");
    if (sink.status == NULL) {
      fprintf(stderr, "ymrender: cannot create %s\n", status_path);
      return 1;
    }
  }

  ym = malloc(sizeof *ym);
  if (ym == NULL) {
    fprintf(stderr, "ymrender: out of memory\n");
    return 1;
  }
  ym2612_reset(ym);

  while (fgets(line, sizeof line, log) != NULL) {
    unsigned long long time;
    char kind[32];

    if (sscanf(line, "end %llu", &time) == 1) {
      flush_to(ym, &sink, time);
      if (time > last_time) last_time = time;
      continue;
    }
    if (sscanf(line, "%llu %31s", &time, kind) != 2) continue;
    if (strcmp(kind, "ym") == 0) {
      unsigned port, value;
      if (sscanf(line, "%llu %31s %u %u", &time, kind, &port, &value) != 4) continue;
      flush_to(ym, &sink, time);
      ym2612_write(ym, port, (uint8_t)value, time);
      writes++;
    } else if (strcmp(kind, "status") == 0) {
      uint8_t value;
      flush_to(ym, &sink, time);
      value = ym2612_read_status(ym, time);
      if (sink.status != NULL) fprintf(sink.status, "%llu %02x\n", time, value);
      reads++;
    } else if (strcmp(kind, "psg") == 0) {
      /* The PSG is not part of this chip model. */
    }
    if (time > last_time) last_time = time;
  }
  flush_to(ym, &sink, last_time);

  if (sink.raw != NULL) fclose(sink.raw);
  if (sink.wav != NULL) {
    wav_finish(sink.wav, sink.samples);
    fclose(sink.wav);
  }
  if (sink.status != NULL) fclose(sink.status);
  fclose(log);
  free(ym);

  fprintf(stderr, "ymrender: %llu samples, %llu writes, %llu status reads\n",
          (unsigned long long)sink.samples, (unsigned long long)writes,
          (unsigned long long)reads);
  return 0;
}

#include "ym2612.h"

#include <stdio.h>
#include <stdlib.h>

int main(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t buf[8];
  int failures = 0;

  ym2612_reset(ym);
  ym2612_run_until(ym, 4 * YM2612_MCLK_PER_SAMPLE, buf, 4);
  if (buf[0] != 768 || buf[1] != 768 || buf[7] != 768) {
    printf("FAIL: ladder silence floor (got %d %d)\n", buf[0], buf[1]);
    failures++;
  } else {
    printf("ok ladder model: silence floor is +768 per side\n");
  }

  ym2612_write(ym, 0, 0x2B, 0);
  ym2612_write(ym, 1, 0x80, 4 * YM2612_MCLK_PER_SAMPLE);
  ym2612_write(ym, 0, 0x2A, 4 * YM2612_MCLK_PER_SAMPLE);
  ym2612_write(ym, 1, 0xC0, 4 * YM2612_MCLK_PER_SAMPLE);
  ym2612_run_until(ym, 6 * YM2612_MCLK_PER_SAMPLE, buf, 2);
  if (buf[2] != 4864 || buf[3] != 4864) {
    printf("FAIL: ladder DAC (got %d %d want 4864 4864)\n", buf[2], buf[3]);
    failures++;
  } else {
    printf("ok ladder model: DAC 0xC0 plus the six channel floors is 4864\n");
  }
  free(ym);
  return failures == 0 ? 0 : 1;
}

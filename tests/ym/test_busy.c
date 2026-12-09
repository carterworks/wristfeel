#include "ym2612.h"

#include <stdio.h>
#include <stdlib.h>

int main(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int failures = 0;

  if (ym2612_busy_until(1000) != 2352) {
    printf("FAIL: timing_spec_2 busy_until(1000) is %llu\n",
           (unsigned long long)ym2612_busy_until(1000));
    failures++;
  } else {
    printf("ok timing_spec_2 busy_until(1000)=2352\n");
  }
  if (ym2612_busy_until_samples(1000) != 33264) {
    printf("FAIL: 32-sample busy_until(1000) is %llu\n",
           (unsigned long long)ym2612_busy_until_samples(1000));
    failures++;
  } else {
    printf("ok ymref busy_until(1000)=33264\n");
  }

  ym2612_reset(ym);
#if YM2612_BUSY_VECTORS
  ym2612_write(ym, 0, 0x48, 0);
  ym2612_write(ym, 1, 0x01, 40);
  if (ym2612_read_status(ym, 33263) != 0x80 || ym2612_read_status(ym, 33264) != 0x00) {
    printf("FAIL: ymref busy window: 33263=%02x 33264=%02x\n",
           ym2612_read_status(ym, 33263), ym2612_read_status(ym, 33264));
    failures++;
  } else {
    printf("ok ymref build busy at 33263, idle at 33264\n");
  }
#else
  ym2612_write(ym, 0, 0x40, 0);
  ym2612_write(ym, 1, 0x01, 1000);
  if (ym2612_read_status(ym, 2300) != 0x80 || ym2612_read_status(ym, 2407) != 0x00) {
    printf("FAIL: timing_spec_2 window: 2300=%02x 2407=%02x\n",
           ym2612_read_status(ym, 2300), ym2612_read_status(ym, 2407));
    failures++;
  } else {
    printf("ok timing_spec_2 build busy at 2300, idle at 2407\n");
  }
#endif
  free(ym);
  return failures == 0 ? 0 : 1;
}

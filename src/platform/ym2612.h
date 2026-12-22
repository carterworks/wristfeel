#ifndef YM2612_H
#define YM2612_H

#include <stddef.h>
#include <stdint.h>

/* One output sample per 1008 master clocks (7 * 144).  NTSC: 53693175 / 1008 =
   53267.038 Hz; PAL: 53203424 / 1008 = 52781.17 Hz. */
#define YM2612_MCLK_PER_SAMPLE 1008u
#define YM2612_SAMPLE_RATE 53267u

#define YM2612_CHANNELS 6
#define YM2612_OPS 4

/* A timed write or status read first synthesises every sample before its
   time; those samples wait here for ym2612_run_until.  A frame is 889 samples,
   so a caller that drains once per frame never fills the ring; if one does,
   the oldest samples are discarded and dropped, while the
   chip state stays exact. */
#define YM2612_PENDING_SAMPLES 8192u

enum ym2612_env_state {
  YM2612_ENV_OFF = 0,
  YM2612_ENV_ATTACK,
  YM2612_ENV_DECAY,
  YM2612_ENV_SUSTAIN,
  YM2612_ENV_RELEASE
};

struct ym2612_op {
  uint32_t phase;
  int32_t att;
  uint8_t state;
  uint8_t keyed;
  uint8_t tl;
  uint8_t mul;
  uint8_t dt;
  uint8_t ksr;
  uint8_t ar;
  uint8_t dr;
  uint8_t sr;
  uint8_t rr;
  uint8_t sl;
  uint8_t am;
  uint8_t ssg;
  uint8_t ssg_invert;
};

struct ym2612_chan {
  uint16_t fnum;
  uint8_t block;
  uint8_t fb;
  uint8_t algo;
  uint8_t pan;
  uint8_t ams;
  uint8_t pms;
  int32_t prev_op2;
  int32_t prev_op1_op2;
  int32_t fb_hist[2];
};

struct ym2612 {
  struct ym2612_op op[YM2612_CHANNELS][YM2612_OPS];
  struct ym2612_chan chan[YM2612_CHANNELS];

  uint8_t address;
  uint8_t address_part;
  uint8_t dac_data;
  uint8_t dac_enable;

  uint8_t lfo_enable;
  uint8_t lfo_rate;
  uint8_t lfo_counter;
  uint8_t lfo_step;
  int16_t am_value;

  uint8_t eg_phase;
  uint16_t eg_counter;

  uint8_t timer_mode;
  uint8_t slot_mode;
  uint16_t timer_a_period;
  uint8_t timer_b_period;
  uint16_t timer_a_reload;
  uint16_t timer_a_counter;
  uint16_t timer_b_reload;
  uint16_t timer_b_counter;
  uint8_t timer_flags;
  uint64_t timer_cursor;
  uint8_t csm_keyed;

  uint8_t slot_high;
  uint16_t slot_fnum[3];
  uint8_t slot_block[3];

  uint64_t next_sample;
  uint64_t busy_until;

  int16_t pending[2 * YM2612_PENDING_SAMPLES];
  uint32_t pending_head;
  uint32_t pending_count;

  int16_t logsin[1024];
  int16_t expt[3328];
  int8_t detune[8][32];
  uint8_t eg_shift[64];
  uint8_t eg_inc[64][8];
  int16_t pm_table[8][128][8];
};

/* The chip's time origin is 0: call reset before any timed operation.
   Writes take effect in call order.  A write at master clock t is seen by
   sample ceil(t / 1008) and later; a time already behind the synthesis
   position (by less than a sample or more) applies to the next sample not
   yet synthesised, never to one already produced. */
void ym2612_reset(struct ym2612 *ym);
void ym2612_write(struct ym2612 *ym, unsigned port, uint8_t value,
                  uint64_t master_clock_time);
uint8_t ym2612_read_status(struct ym2612 *ym, uint64_t master_clock_time);
size_t ym2612_run_until(struct ym2612 *ym, uint64_t master_clock_time,
                        int16_t *stereo_out, size_t capacity);
uint64_t ym2612_busy_until(uint64_t master_clock_time);

#endif

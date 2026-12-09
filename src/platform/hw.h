#ifndef HW_H
#define HW_H

#include <stdint.h>
struct cpu;

#define MCLK_PER_CPU_CYCLE 7
#define MCLK_PER_LINE 3420
#define LINES_PER_FRAME 262

void hw_reset(void);
void hw_sync(struct cpu *c);
void hw_irq_ack(struct cpu *c, int level);
void hw_update_irq(void);
int hw_scanline(void);
int hw_line_mclk(void);
extern unsigned hw_frame;

void io_rebase_clock(int64_t delta);

#endif

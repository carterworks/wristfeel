#ifndef HW_H
#define HW_H

#include <stdint.h>
struct cpu;

#define HW_MASTER_CLOCK 53693175u
#define MCLK_PER_CPU_CYCLE 7
#define MCLK_PER_LINE 3420
#define LINES_PER_FRAME 262
#define HW_FRAME_MCLK ((int64_t)MCLK_PER_LINE * LINES_PER_FRAME)

void hw_reset(void);
void hw_sync(struct cpu *c);
void hw_irq_ack(struct cpu *c, int level);
void hw_update_irq(void);
int hw_scanline(void);
int hw_line_mclk(void);
extern unsigned hw_frame;

/* Master clocks since the start of frame 0; unlike g_cpu.cycles it is not
   rebased at frame ends. */
int64_t hw_time(void);

#endif

#ifndef _OSD_H_
#define _OSD_H_

#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdlib.h>
#include <time.h>

#define MAX_INPUTS 8

#include "config.h"

extern void error(char *format, ...);
extern int load_archive(char *filename, unsigned char *buffer, int maxsize, char *extension);
extern int refemu_input_update(void);
extern unsigned long crc32(unsigned long crc, const unsigned char *buf, unsigned int len);

#define osd_input_update refemu_input_update

#define GG_ROM      "./ggenie.bin"
#define AR_ROM      "./areplay.bin"
#define SK_ROM      "./sk.bin"
#define SK_UPMEM    "./sk2chip.bin"
#define CD_BIOS_US  "./bios_CD_U.bin"
#define CD_BIOS_EU  "./bios_CD_E.bin"
#define CD_BIOS_JP  "./bios_CD_J.bin"
#define MD_BIOS     "./bios_MD.bin"
#define MS_BIOS_US  "./bios_U.sms"
#define MS_BIOS_EU  "./bios_E.sms"
#define MS_BIOS_JP  "./bios_J.sms"
#define GG_BIOS     "./bios.gg"

#endif

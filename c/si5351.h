/* Sends ASTR tones on output CLK0 of an Si5351A. Plain C for any processor: you supply the function that writes over I2C.
 * Every function returns 1, or 0 if a write failed. Order for a burst: prepare, wait 10 ms, output on, tone every 200 ms, off. */
#ifndef ASTR_SI5351_H
#define ASTR_SI5351_H
#include "astr.h"
#ifdef __cplusplus
extern "C" {
#endif
#define SI5351_ADDRESS 0x60
/* Write count bytes to the registers from reg up, in one I2C transfer. Return 1 if the chip acknowledged. */
typedef int (*si5351_write)(uint8_t reg, const uint8_t *data, uint8_t count);

int si5351_off(si5351_write w);         /* everything silent. Also call it first of all, once the chip has power */
int si5351_prepare(si5351_write w, const astr_si5351 *plan, uint8_t first_tone);     /* still silent */
int si5351_output_on(si5351_write w);
int si5351_tone(si5351_write w, const astr_si5351 *plan, uint8_t tone);              /* the phase goes on without a jump */
#ifdef __cplusplus
}
#endif
#endif

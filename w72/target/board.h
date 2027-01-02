/* The W72 on board version 4 (hsm-board-v4). */
#ifndef HSM_BOARD_H
#define HSM_BOARD_H

#include "device.h"

void board_init(void);
/* NXP's enclave firmware goes into the enclave at every start. */
bool board_enclave(sscp_context_t *sscp);
/* Wait for the main chip to read the frame. */
void link_send(const uint8_t *frame, size_t len);
/* Wait for a frame; its length, HEADER if it is not a valid one. */
size_t link_receive(uint8_t frame[FRAME_MAX]);

#endif

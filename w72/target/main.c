#include "board.h"

static device_t device;
static sscp_context_t sscp;

int main(void)
{
    board_init();
    size_t len = board_enclave(&sscp) ? device_start(&device, &sscp, NULL)
                                      : device_broken(&device);
    for (;;)
    {
        link_send(device.frame, len);
        len = device_handle(&device, link_receive(device.frame));
    }
}

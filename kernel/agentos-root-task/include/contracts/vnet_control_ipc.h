#ifndef AGENTOS_VNET_CONTROL_IPC_H
#define AGENTOS_VNET_CONTROL_IPC_H
#include <sel4/sel4.h>
#include <contracts/vnet_control.h>
#define VNET_CONTROL_WORDS (64u / sizeof(seL4_Word))
static inline void vnet_control_send_bytes(const void *ptr)
{
    const uint8_t *p = ptr;
    for (uint32_t i = 0; i < VNET_CONTROL_WORDS; i++) {
        seL4_Word w = 0;
        for (uint32_t j = 0; j < sizeof(w); j++)
            w |= (seL4_Word)p[i * sizeof(w) + j] << (j * 8);
        seL4_SetMR(i, w);
    }
}
static inline void vnet_control_recv_bytes(void *ptr)
{
    uint8_t *p = ptr;
    for (uint32_t i = 0; i < VNET_CONTROL_WORDS; i++) {
        seL4_Word w = seL4_GetMR(i);
        for (uint32_t j = 0; j < sizeof(w); j++)
            p[i * sizeof(w) + j] = (uint8_t)(w >> (j * 8));
    }
}
#endif

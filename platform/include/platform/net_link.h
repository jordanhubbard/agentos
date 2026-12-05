/* net_virt publishes carrier state in reserved client queue-page padding.
 * A single aligned word is advisory to the VMM; forwarding authority remains
 * private in net_virt. Invalid/uninitialised words preserve legacy carrier. */
#ifndef AOS_PLATFORM_NET_LINK_H
#define AOS_PLATFORM_NET_LINK_H
#include <platform/net_layout.h>
#define AOS_NET_LINK_OFF 0x3f00u
#define AOS_NET_LINK_VALID UINT32_C(0x80000000)
#define AOS_NET_LINK_UP 1u
_Static_assert(AOS_NET_TX_ACTIVE_OFF + sizeof(aos_net_queue_t) +
               AOS_NET_CAPACITY * sizeof(aos_net_buff_desc_t) <= AOS_NET_LINK_OFF,
               "carrier word must not overlap TX descriptors");
_Static_assert(AOS_NET_LINK_OFF + sizeof(uint32_t) <= AOS_NET_RX_DATA_OFF,
               "carrier word must stay inside queue padding");
#endif

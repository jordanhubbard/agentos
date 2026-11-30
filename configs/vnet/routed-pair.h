/* Two guest NICs in VNET 0, on distinct routed legs. No external uplink.
 * MACs match net_pd's existing primary/secondary assignments. */
#include <platform/vnet.h>
static const aos_vnet_config_t aos_vnet_boot_config = {
    .version = AOS_VNET_VERSION,
    .nics = {
        { .enabled = 1, .domain = 0, .address = 0x0a140002,
          .gateway = 0x0a140001, .mac = {2,0,0,0,0,1},
          .router_mac = {2,0,0,0xff,0,1} },
        { .enabled = 1, .domain = 0, .address = 0x0a1e0002,
          .gateway = 0x0a1e0001, .mac = {2,0,0,0,0,2},
          .router_mac = {2,0,0,0xff,0,2} },
    },
    .routes = {
        { .enabled = 1, .domain = 0, .prefix = 0x0a140002,
          .prefix_length = 32, .nic = 0 },
        { .enabled = 1, .domain = 0, .prefix = 0x0a1e0002,
          .prefix_length = 32, .nic = 1 },
    },
};

#ifndef AOS_PLATFORM_VNET_CONFIG_H
#define AOS_PLATFORM_VNET_CONFIG_H
#include <platform/vnet.h>
/* Empty boot policy; durable controller realizes its stored desired graph. */
static const aos_vnet_config_t aos_vnet_boot_config = { .version=AOS_VNET_VERSION };
#endif

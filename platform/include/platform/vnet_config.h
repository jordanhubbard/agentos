/* Default boot policy: preserve existing networking until explicitly scoped.
 * Supply VNET_CONFIG=/absolute/path/policy.h to make; that header defines
 * static const aos_vnet_config_t aos_vnet_boot_config. */
#ifndef AOS_PLATFORM_VNET_CONFIG_H
#define AOS_PLATFORM_VNET_CONFIG_H
#include <platform/vnet.h>
static const aos_vnet_config_t aos_vnet_boot_config = {
    .version = AOS_VNET_VERSION,
};
#endif

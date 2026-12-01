#ifndef AGENTCTL_VNET_STATE_H
#define AGENTCTL_VNET_STATE_H
#include <platform/vnet.h>
typedef struct {
  uint32_t owner[4], next_id, observed_hash, runtime_revision, link_mask;
  uint64_t generation, observed_generation;
  aos_vnet_config_t config;
} vnet_desired_t;
int vnet_random(uint32_t words[4]);
int vnet_store_lock(const char *path);
int vnet_store_load(const char *path, vnet_desired_t *state);
int vnet_store_save(const char *path, const vnet_desired_t *state);
int vnet_manifest(const char *path, aos_vnet_config_t *config);
int vnet_record(unsigned count, char **words, vnet_object_t *object);
int vnet_store_import(vnet_desired_t *state, const aos_vnet_config_t *config);
#endif

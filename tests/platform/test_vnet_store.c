#define _DARWIN_C_SOURCE
#define _POSIX_C_SOURCE 200809L
#include "tools/agentctl/vnet_state.h"
#include <assert.h>
#include <dirent.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>
static void crash(const char *path, vnet_desired_t *s, const char *point,
                  int after_rename) {
  uint64_t old = s->generation;
  assert(!vnet_store_save(path, s));
  s->generation++;
  pid_t p = fork();
  assert(p >= 0);
  if (!p) {
    assert(!setenv("VNET_STORE_CRASH", point, 1));
    (void)vnet_store_save(path, s);
    _exit(99);
  }
  int status;
  assert(waitpid(p, &status, 0) == p && WIFEXITED(status) &&
         WEXITSTATUS(status) == 90);
  vnet_desired_t restored;
  assert(!vnet_store_load(path, &restored));
  assert(restored.generation == (after_rename ? old + 1 : old));
  assert(restored.config.count == s->config.count &&
         aos_vnet_hash(&restored.config) == aos_vnet_hash(&s->config));
}
int main(void) {
  char dir[] = "/tmp/agentos-vnet-store-XXXXXX", path[256];
  assert(mkdtemp(dir));
  snprintf(path, sizeof(path), "%s/state", dir);
  int lock = vnet_store_lock(path);
  assert(lock >= 0);
  vnet_desired_t s = {.owner = {1, 2, 3, 4},
                      .generation = 1,
                      .next_id = 1,
                      .config = {.version = 2}};
  aos_vnet_config_t graph;
  assert(!vnet_manifest("configs/vnet/routed-pair.vnet", &graph));
  assert(!vnet_store_import(&s, &graph) && s.next_id == 12 &&
         s.generation == 2);
  assert(!vnet_store_save(path, &s));
  vnet_desired_t restored;
  assert(!vnet_store_load(path, &restored));
  assert(restored.generation == 2 && !restored.observed_generation &&
         restored.next_id == 12 &&
         aos_vnet_hash(&restored.config) == aos_vnet_hash(&graph));
  crash(path, &s, "write", 0);
  crash(path, &s, "fsync", 0);
  crash(path, &s, "rename", 1);
  assert(!vnet_store_save(path, &s));
  int fd = open(path, O_RDWR);
  assert(fd >= 0);
  uint8_t byte;
  assert(pread(fd, &byte, 1, 80) == 1);
  byte ^= 1;
  assert(pwrite(fd, &byte, 1, 80) == 1);
  close(fd);
  assert(vnet_store_load(path, &restored) == -1);
  assert(!vnet_store_save(path, &s));
  fd = open(path, O_WRONLY);
  assert(fd >= 0 && !ftruncate(fd, 10));
  close(fd);
  assert(vnet_store_load(path, &restored) == -1);
  assert(!vnet_store_save(path, &s));
  assert(!chmod(path, 0644));
  assert(vnet_store_load(path, &restored) == -1);
  assert(!chmod(path, 0600));
  pid_t child = fork();
  assert(child >= 0);
  if (!child) {
    close(lock);
    char name[300];
    snprintf(name, sizeof(name), "%s.lock", path);
    int f = open(name, O_RDWR);
    assert(f >= 0);
    assert(flock(f, LOCK_EX | LOCK_NB) == -1);
    close(f);
    _exit(0);
  }
  int status;
  assert(waitpid(child, &status, 0) == child && WIFEXITED(status) &&
         !WEXITSTATUS(status));
  graph.objects[graph.count++] = (vnet_object_t){.id = 12,
                                                 .kind = VNET_ROUTE,
                                                 .parent = 1,
                                                 .a = 0xc0a83200,
                                                 .b = 24,
                                                 .c = 8,
                                                 .d = 0x0a1e0002};
  assert(!vnet_store_import(&s, &graph) && s.next_id == 13);
  graph.count--;
  assert(!vnet_store_import(&s, &graph) && s.next_id == 13);
  graph.count++;
  assert(vnet_store_import(&s, &graph) == -1);
  graph.count--;
  graph.objects[0].kind = VNET_SUBNET;
  assert(vnet_store_import(&s, &graph) == -1);
  close(lock);
  DIR *d = opendir(dir);
  assert(d);
  struct dirent *e;
  while ((e = readdir(d)))
    if (strcmp(e->d_name, ".") && strcmp(e->d_name, "..")) {
      char file[512];
      snprintf(file, sizeof(file), "%s/%s", dir, e->d_name);
      assert(!unlink(file));
    }
  closedir(d);
  assert(!rmdir(dir));
  puts("PASS: durable VNET journal crash boundaries, corruption, locking and "
       "retired identities");
  return 0;
}

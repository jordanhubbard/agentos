#define _DARWIN_C_SOURCE
#define _POSIX_C_SOURCE 200809L
#include "vnet_state.h"
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <unistd.h>
#define STORE_HEADER 64u
#define STORE_BYTES (STORE_HEADER + 40u * VNET_MAX_OBJECTS)
static void put(uint8_t *p, uint32_t x) {
  for (unsigned i = 0; i < 4; i++)
    p[i] = (uint8_t)(x >> (8 * i));
}
static uint32_t get(const uint8_t *p) {
  return (uint32_t)p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 |
         (uint32_t)p[3] << 24;
}
static uint32_t digest(const uint8_t *p, size_t n) {
  uint32_t h = 2166136261u;
  while (n--) {
    h ^= *p++;
    h *= 16777619u;
  }
  return h;
}
static int transfer(int fd, void *p, size_t n, int writing) {
  uint8_t *b = p;
  while (n) {
    ssize_t k = writing ? write(fd, b, n) : read(fd, b, n);
    if (k < 0 && errno == EINTR)
      continue;
    if (k <= 0)
      return -1;
    b += k;
    n -= (size_t)k;
  }
  return 0;
}
int vnet_random(uint32_t words[4]) {
  int fd = open("/dev/urandom", O_RDONLY | O_CLOEXEC);
  if (fd < 0)
    return -1;
  int rc = transfer(fd, words, 16, 0);
  close(fd);
  return rc;
}
int vnet_store_lock(const char *path) {
  char lock[4096];
  if (snprintf(lock, sizeof(lock), "%s.lock", path) >= (int)sizeof(lock)) {
    errno = ENAMETOOLONG;
    return -1;
  }
  int fd = open(lock, O_CREAT | O_RDWR | O_CLOEXEC | O_NOFOLLOW, 0600);
  if (fd < 0)
    return -1;
  struct stat st;
  if (fstat(fd, &st) || !S_ISREG(st.st_mode) || st.st_uid != getuid() ||
      (st.st_mode & 077) || flock(fd, LOCK_EX)) {
    close(fd);
    return -1;
  }
  return fd;
}
int vnet_store_load(const char *path, vnet_desired_t *s) {
  uint8_t bytes[STORE_BYTES];
  int fd = open(path, O_RDONLY | O_CLOEXEC | O_NOFOLLOW);
  if (fd < 0)
    return -1;
  struct stat st;
  int rc = -1;
  if (fstat(fd, &st) || !S_ISREG(st.st_mode) || st.st_uid != getuid() ||
      (st.st_mode & 077) || st.st_size < STORE_HEADER ||
      st.st_size > STORE_BYTES)
    goto done;
  if (transfer(fd, bytes, (size_t)st.st_size, 0) ||
      memcmp(bytes, "AVNET2\0\0", 8) || get(bytes + 8) != 2)
    goto done;
  uint32_t sum = get(bytes + 44);
  put(bytes + 44, 0);
  if (sum != digest(bytes, (size_t)st.st_size) || get(bytes + 60))
    goto done;
  *s = (vnet_desired_t){
      .generation =
          (uint64_t)get(bytes + 12) | ((uint64_t)get(bytes + 16) << 32),
      .next_id = get(bytes + 20),
      .observed_generation =
          (uint64_t)get(bytes + 48) | ((uint64_t)get(bytes + 52) << 32),
      .observed_hash = get(bytes + 56),
      .config = {.version = AOS_VNET_VERSION, .count = get(bytes + 40)}};
  for (unsigned i = 0; i < 4; i++)
    s->owner[i] = get(bytes + 24 + 4 * i);
  if (!s->generation || !s->next_id || s->observed_generation > s->generation ||
      !(s->owner[0] | s->owner[1] | s->owner[2] | s->owner[3]) ||
      s->config.count > VNET_MAX_OBJECTS ||
      st.st_size != STORE_HEADER + s->config.count * 40)
    goto done;
  for (uint32_t i = 0; i < s->config.count; i++) {
    uint32_t *w = (uint32_t *)&s->config.objects[i];
    for (unsigned j = 0; j < 10; j++)
      w[j] = get(bytes + STORE_HEADER + i * 40 + j * 4);
    if (s->config.objects[i].id >= s->next_id)
      goto done;
  }
  if (aos_vnet_validate(&s->config))
    goto done;
  if (s->observed_generation == s->generation &&
      s->observed_hash != aos_vnet_hash(&s->config))
    goto done;
  rc = 0;
done:
  close(fd);
  if (rc)
    errno = EINVAL;
  return rc;
}
#ifdef VNET_STORE_TEST
static void failpoint(const char *s) {
  const char *v = getenv("VNET_STORE_CRASH");
  if (v && !strcmp(v, s))
    _exit(90);
}
#else
static void failpoint(const char *s) { (void)s; }
#endif
int vnet_store_save(const char *path, const vnet_desired_t *s) {
  if (aos_vnet_validate(&s->config) || !s->generation || !s->next_id ||
      !(s->owner[0] | s->owner[1] | s->owner[2] | s->owner[3]) ||
      s->observed_generation > s->generation ||
      (s->observed_generation == s->generation &&
       s->observed_hash != aos_vnet_hash(&s->config))) {
    errno = EINVAL;
    return -1;
  }
  for (uint32_t i = 0; i < s->config.count; i++)
    if (s->config.objects[i].id >= s->next_id) {
      errno = EINVAL;
      return -1;
    }
  uint8_t bytes[STORE_BYTES] = {0};
  memcpy(bytes, "AVNET2\0\0", 8);
  put(bytes + 8, 2);
  put(bytes + 12, (uint32_t)s->generation);
  put(bytes + 16, (uint32_t)(s->generation >> 32));
  put(bytes + 20, s->next_id);
  for (unsigned i = 0; i < 4; i++)
    put(bytes + 24 + i * 4, s->owner[i]);
  put(bytes + 40, s->config.count);
  put(bytes + 48, (uint32_t)s->observed_generation);
  put(bytes + 52, (uint32_t)(s->observed_generation >> 32));
  put(bytes + 56, s->observed_hash);
  for (uint32_t i = 0; i < s->config.count; i++) {
    const uint32_t *w = (const uint32_t *)&s->config.objects[i];
    for (unsigned j = 0; j < 10; j++)
      put(bytes + STORE_HEADER + i * 40 + j * 4, w[j]);
  }
  size_t len = STORE_HEADER + s->config.count * 40;
  put(bytes + 44, digest(bytes, len));
  char temp[4096], dir[4096];
  if (snprintf(temp, sizeof(temp), "%s.tmp.XXXXXX", path) >=
          (int)sizeof(temp) ||
      strlen(path) >= sizeof(dir)) {
    errno = ENAMETOOLONG;
    return -1;
  }
  strcpy(dir, path);
  char *slash = strrchr(dir, '/');
  if (slash) {
    if (slash == dir)
      slash[1] = 0;
    else
      *slash = 0;
  } else
    strcpy(dir, ".");
  int dfd = open(dir, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
  if (dfd < 0)
    return -1;
  int fd = mkstemp(temp), rc = -1;
  if (fd < 0) {
    close(dfd);
    return -1;
  }
  if (transfer(fd, bytes, len, 1))
    goto done;
  failpoint("write");
  if (fsync(fd))
    goto done;
  failpoint("fsync");
  if (rename(temp, path))
    goto done;
  failpoint("rename");
  if (fsync(dfd))
    goto done;
  rc = 0;
done:
  {
    int saved = errno;
    close(fd);
    close(dfd);
    if (rc)
      unlink(temp);
    errno = saved;
  }
  return rc;
}
static int number(const char *s, uint32_t *out) {
  char *end;
  errno = 0;
  unsigned long x = strtoul(s, &end, 0);
  if (errno || !*s || *s == '-' || *end || x > UINT32_MAX)
    return -1;
  *out = (uint32_t)x;
  return 0;
}
static int address(const char *s, uint32_t *out) {
  struct in_addr a;
  if (inet_pton(AF_INET, s, &a) != 1)
    return -1;
  *out = ntohl(a.s_addr);
  return 0;
}
static int cidr(const char *s, uint32_t *a, uint32_t *b) {
  char buf[64];
  if (strlen(s) >= sizeof(buf))
    return -1;
  strcpy(buf, s);
  char *slash = strchr(buf, '/');
  if (!slash)
    return -1;
  *slash++ = 0;
  return address(buf, a) || number(slash, b) ? -1 : 0;
}
static int mac(const char *s, vnet_object_t *o) {
  uint8_t bytes[6];
  if (strlen(s) != 17)
    return -1;
  for (unsigned i = 0; i < 6; i++) {
    char b[5] = {'0', 'x', s[i * 3], s[i * 3 + 1], 0};
    uint32_t x;
    if (number(b, &x) || x > 255 || (i < 5 && s[i * 3 + 2] != ':'))
      return -1;
    bytes[i] = (uint8_t)x;
  }
  o->c = (uint32_t)bytes[0] | (uint32_t)bytes[1] << 8 |
         (uint32_t)bytes[2] << 16 | (uint32_t)bytes[3] << 24;
  o->d = (uint32_t)bytes[4] | (uint32_t)bytes[5] << 8;
  return 0;
}
static int compare(const void *a, const void *b) {
  uint32_t x = ((const vnet_object_t *)a)->id,
           y = ((const vnet_object_t *)b)->id;
  return (x > y) - (x < y);
}
int vnet_record(unsigned n, char **w, vnet_object_t *o) {
  *o = (vnet_object_t){0};
  if (n < 3 || number(w[1], &o->id))
    return -1;
  if (!strcmp(w[0], "vrf") && n == 3) {
    o->kind = VNET_VRF;
    if (strlen(w[2]) >= VNET_NAME_BYTES)
      return -1;
    memcpy(&o->a, w[2], strlen(w[2]));
    return 0;
  }
  if (number(w[2], &o->parent))
    return -1;
  if (!strcmp(w[0], "subnet") && n == 4) {
    o->kind = VNET_SUBNET;
    return cidr(w[3], &o->a, &o->b);
  }
  if (!strcmp(w[0], "source") && n == 4) {
    o->kind = VNET_SOURCE;
    return cidr(w[3], &o->a, &o->b);
  }
  if (!strcmp(w[0], "rif") && n == 6) {
    o->kind = VNET_RIF;
    return address(w[3], &o->a) || number(w[4], &o->b) || mac(w[5], o) ? -1 : 0;
  }
  if (!strcmp(w[0], "port") && (n == 7 || n == 8)) {
    uint32_t up, start;
    o->kind = VNET_PORT;
    if (number(w[3], &o->a) || mac(w[4], o) || number(w[5], &up) ||
        number(w[6], &start) || up > 1 || start > 1)
      return -1;
    o->b = up | (start << 1);
    if (n == 8) {
      if (strcmp(w[7], "uplink"))
        return -1;
      o->b |= VNET_PORT_UPLINK;
    }
    return 0;
  }
  if (!strcmp(w[0], "reservation") && n == 5) {
    o->kind = VNET_RESERVATION;
    return address(w[3], &o->a) || number(w[4], &o->b) ? -1 : 0;
  }
  if (!strcmp(w[0], "dns") && n == 5) {
    o->kind = VNET_DNS;
    if (strlen(w[3]) >= VNET_NAME_BYTES)
      return -1;
    memcpy((uint8_t *)o + 16, w[3], strlen(w[3]));
    return address(w[4], &o->a);
  }
  if (!strcmp(w[0], "acl") && n == 5) {
    o->kind = VNET_ACL;
    if (!strcmp(w[3], "in"))
      o->a = VNET_INGRESS;
    else if (!strcmp(w[3], "out"))
      o->a = VNET_EGRESS;
    else
      return -1;
    o->b = !strcmp(w[4], "allow");
    return o->b || !strcmp(w[4], "deny") ? 0 : -1;
  }
  if (!strcmp(w[0], "rule") && n == 8) {
    o->kind = VNET_RULE;
    if (cidr(w[3], &o->a, &o->b) || cidr(w[4], &o->c, &o->d) ||
        number(w[5], &o->e) || number(w[6], &o->f))
      return -1;
    o->g = !strcmp(w[7], "allow");
    return o->g || !strcmp(w[7], "deny") ? 0 : -1;
  }
  if (!strcmp(w[0], "neighbor") && n == 5) {
    o->kind = VNET_NEIGHBOR;
    return address(w[3], &o->a) || number(w[4], &o->b) ? -1 : 0;
  }
  if (!strcmp(w[0], "route") && n == 8) {
    o->kind = VNET_ROUTE;
    if (cidr(w[3], &o->a, &o->b) || number(w[4], &o->c) ||
        address(w[5], &o->d) || number(w[6], &o->e))
      return -1;
    if (!strcmp(w[7], "forward"))
      o->f = VNET_ROUTE_FORWARD;
    else if (!strcmp(w[7], "blackhole"))
      o->f = VNET_ROUTE_BLACKHOLE;
    else if (!strcmp(w[7], "unreachable"))
      o->f = VNET_ROUTE_UNREACHABLE;
    else
      return -1;
    return 0;
  }
  return -1;
}
int vnet_manifest(const char *path, aos_vnet_config_t *c) {
  FILE *f = fopen(path, "r");
  if (!f)
    return -1;
  *c = (aos_vnet_config_t){.version = AOS_VNET_VERSION};
  char line[1024];
  unsigned lineno = 0;
  int rc = -1;
  while (fgets(line, sizeof(line), f)) {
    lineno++;
    if (!strchr(line, '\n') && !feof(f))
      goto done;
    char *comment = strchr(line, '#');
    if (comment)
      *comment = 0;
    char *words[12], *save = 0, *p = strtok_r(line, " \t\r\n", &save);
    unsigned n = 0;
    while (p && n < 12) {
      words[n++] = p;
      p = strtok_r(0, " \t\r\n", &save);
    }
    if (p || n == 12)
      goto done;
    if (!n)
      continue;
    if (n < 3 || c->count == VNET_MAX_OBJECTS)
      goto done;
    vnet_object_t o;
    if (vnet_record(n, words, &o))
      goto done;
    c->objects[c->count++] = o;
  }
  if (ferror(f))
    goto done;
  qsort(c->objects, c->count, sizeof(c->objects[0]), compare);
  if (aos_vnet_validate(c))
    goto done;
  rc = 0;
done:
  if (rc)
    fprintf(stderr, "invalid VNET manifest %s near line %u\n", path, lineno);
  fclose(f);
  if (rc)
    errno = EINVAL;
  return rc;
}
int vnet_store_import(vnet_desired_t *s, const aos_vnet_config_t *c) {
  if (aos_vnet_validate(c) || s->generation == UINT64_MAX)
    return -1;
  uint32_t next = s->next_id;
  for (uint32_t i = 0; i < c->count; i++) {
    const vnet_object_t *o = &c->objects[i],
                        *old = aos_vnet_find(&s->config, o->id, o->kind);
    if (o->id < s->next_id && !old)
      return -1; /* Never reuse retired identities. */
    if (o->id >= next) {
      if (o->id == UINT32_MAX)
        return -1;
      next = o->id + 1;
    }
  }
  s->config = *c;
  s->next_id = next;
  s->generation++;
  return 0;
}

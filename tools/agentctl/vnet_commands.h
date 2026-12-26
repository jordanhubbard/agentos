/* Durable host controller. The target PD never owns a filesystem or disk. */
#include "vnet_state.h"
#include <sys/socket.h>
#include <sys/stat.h>
static int vnet_usage(void) {
  fprintf(
      stderr,
      "vnet --state FILE [--offline] init|status|list|get ID|hits ID|reconcile|watch\n"
      "  apply GENERATION MANIFEST | put GENERATION TYPE ID FIELDS...\n"
      "  create GENERATION TYPE FIELDS... | update GENERATION TYPE ID "
      "FIELDS...\n"
      "  delete GENERATION ID | rename GENERATION VRF NAME\n"
      "  port up|down GENERATION ID | port start GENERATION ID 0|1\n");
  return 2;
}
static uint64_t vnet_generation(const char *s) {
  char *end;
  errno = 0;
  unsigned long long n = strtoull(s, &end, 10);
  if (errno || !*s || *s == '-' || *end) {
    fprintf(stderr, "invalid generation\n");
    exit(2);
  }
  return (uint64_t)n;
}
static const char *vnet_kind(uint32_t k) {
  static const char *names[] = {"invalid", "vrf",    "subnet",   "rif",
                                "port",    "source", "neighbor", "route",
                                "acl",     "rule",   "reservation", "dns"};
  return k <= VNET_DNS ? names[k] : names[0];
}
static void vnet_print_ip(uint32_t a) {
  printf("\"%u.%u.%u.%u\"", a >> 24, (a >> 16) & 255, (a >> 8) & 255, a & 255);
}
static void vnet_print_object(const vnet_object_t *o) {
  printf("{\"id\":%u,\"type\":\"%s\",\"parent\":%u", o->id, vnet_kind(o->kind),
         o->parent);
  if (o->kind == VNET_VRF)
    printf(",\"name\":\"%.*s\"", (int)VNET_NAME_BYTES, (const char *)&o->a);
  else if (o->kind == VNET_SUBNET || o->kind == VNET_SOURCE ||
           o->kind == VNET_ROUTE) {
    printf(",\"prefix\":");
    vnet_print_ip(o->a);
    printf(",\"length\":%u", o->b);
    if (o->kind == VNET_ROUTE) {
      printf(",\"interface\":%u,\"next_hop\":", o->c);
      vnet_print_ip(o->d);
      printf(",\"metric\":%u,\"route_type\":%u", o->e, o->f);
    }
  } else if (o->kind == VNET_RIF || o->kind == VNET_PORT) {
    uint8_t mac[6];
    aos_vnet_mac(o, mac);
    printf(",\"mac\":\"%02x:%02x:%02x:%02x:%02x:%02x\"", mac[0], mac[1], mac[2],
           mac[3], mac[4], mac[5]);
    if (o->kind == VNET_RIF) {
      printf(",\"ip\":");
      vnet_print_ip(o->a);
      printf(",\"mtu\":%u", o->b);
    } else
      printf(",\"nic\":%u,\"up\":%s,\"start_connected\":%s,\"uplink\":%s,"
             "\"connection_sequence\":%u",
             o->a, o->b & 1 ? "true" : "false", o->b & 2 ? "true" : "false",
             o->b & 4 ? "true" : "false", o->e);
  } else if (o->kind == VNET_DNS || o->kind == VNET_RESERVATION) {
    printf(",\"ip\":");
    vnet_print_ip(o->a);
    if (o->kind == VNET_DNS)
      printf(",\"name\":\"%s.test\"", (const char *)o + 16);
    else
      printf(",\"lease_seconds\":%u", o->b);
  } else if (o->kind == VNET_ACL) {
    printf(",\"direction\":\"%s\",\"default\":\"%s\"",
           o->a == VNET_INGRESS ? "in" : "out", o->b ? "allow" : "deny");
  } else if (o->kind == VNET_RULE) {
    printf(",\"source\":");
    vnet_print_ip(o->a);
    printf(",\"source_length\":%u,\"destination\":", o->b);
    vnet_print_ip(o->c);
    printf(",\"destination_length\":%u,\"priority\":%u,\"protocol\":%u,"
           "\"action\":\"%s\"", o->d, o->e, o->f, o->g ? "allow" : "deny");
  } else if (o->kind == VNET_NEIGHBOR) {
    printf(",\"ip\":");
    vnet_print_ip(o->a);
    printf(",\"port\":%u", o->b);
  }
  printf("}");
}
static int vnet_rpc(uint32_t op, const uint32_t token[4],
                    const vnet_object_t *o, vnet_control_reply_t *r) {
  vnet_control_req_t q = {.version = VNET_CONTROL_VERSION, .operation = op};
  for (uint32_t i = 0; i < 4; i++)
    q.token[i] = token[i];
  if (o)
    q.object = *o;
  cc_reply_wire_t wire;
  if (!cc_call(MSG_CC_VNET_CONTROL, VNET_CONTROL_VERSION, sizeof(q), 0, &q,
               sizeof(q), &wire) ||
      wire.mr[0] != CC_OK || wire.mr[1] != sizeof(*r))
    return -1;
  memcpy(r, wire.shmem, sizeof(*r));
  if (r->version != VNET_CONTROL_VERSION || memcmp(r->token, token, 16) ||
      r->status) {
    fprintf(stderr, "VNET op %u rejected, status=%u\n", op, r->status);
    return -1;
  }
  return 0;
}
static int vnet_reconcile(vnet_desired_t *s, int apply, uint32_t *bound,
                          uint32_t hit_id) {
  uint32_t token[4];
  vnet_control_reply_t r;
  int rc = -1;
  if (vnet_random(token))
    return -1;
  g_stream_fd = connect_cc();
  if (g_stream_fd < 0)
    return -1;
  struct timeval timeout = {10, 0};
  if (setsockopt(g_stream_fd, SOL_SOCKET, SO_RCVTIMEO, &timeout,
                 sizeof(timeout)) ||
      setsockopt(g_stream_fd, SOL_SOCKET, SO_SNDTIMEO, &timeout,
                 sizeof(timeout)))
    goto done;
  if (vnet_rpc(VNET_HELLO, token, 0, &r))
    goto done;
  vnet_object_t observed = r.object;
  uint32_t guest_ports = 0;
  for (uint32_t i = 0; i < s->config.count; i++)
    if (s->config.objects[i].kind == VNET_PORT &&
        s->config.objects[i].a < AOS_NET_GUEST_CLIENTS)
      guest_ports |= 1u << s->config.objects[i].a;
  if ((guest_ports & (observed.g >> 16)) != guest_ports) {
    fprintf(stderr, "VNET durable guest policy requires VNET_MANAGED_BOOT=1\n");
    goto done;
  }
  uint64_t gen = (uint64_t)observed.parent | ((uint64_t)observed.a << 32);
  uint32_t owner[4] = {observed.c, observed.d, observed.e, observed.f};
  if ((owner[0] | owner[1] | owner[2] | owner[3]) &&
      memcmp(owner, s->owner, 16)) {
    fprintf(stderr, "VNET belongs to another durable controller\n");
    goto done;
  }
  int equal = observed.kind == s->config.count &&
              observed.b == aos_vnet_hash(&s->config) && gen == s->generation &&
              !memcmp(owner, s->owner, 16);
  if (equal) {
    for (uint32_t i = 0; i < s->config.count; i++) {
      vnet_object_t get = {.id = i, .kind = observed.id};
      if (vnet_rpc(VNET_GET, token, &get, &r) ||
          memcmp(&r.object, &s->config.objects[i], sizeof(r.object))) {
        equal = 0;
        break;
      }
    }
  }
  if (!equal) {
    if (!apply) {
      rc = 1;
      goto done;
    }
    vnet_object_t begin = {.id = observed.id,
                           .kind = s->config.count,
                           .parent = (uint32_t)s->generation,
                           .a = (uint32_t)(s->generation >> 32),
                           .b = aos_vnet_hash(&s->config),
                           .c = s->owner[0],
                           .d = s->owner[1],
                           .e = s->owner[2],
                           .f = s->owner[3]};
    if (vnet_rpc(VNET_BEGIN, token, &begin, &r))
      goto done;
    for (uint32_t i = 0; i < s->config.count; i++)
      if (vnet_rpc(VNET_PUT, token, &s->config.objects[i], &r))
        goto done;
    if (vnet_rpc(VNET_COMMIT, token, 0, &r))
      goto done;
    observed = r.object;
    if (observed.kind != s->config.count ||
        observed.b != aos_vnet_hash(&s->config) ||
        ((uint64_t)observed.parent | ((uint64_t)observed.a << 32)) !=
            s->generation)
      goto done;
    /* Verify realized records, not just a hash or an accepted RPC. */
    for (uint32_t i = 0; i < s->config.count; i++) {
      vnet_object_t get = {.id = i, .kind = observed.id};
      if (vnet_rpc(VNET_GET, token, &get, &r) ||
          memcmp(&r.object, &s->config.objects[i], sizeof(r.object)))
        goto done;
    }
  }
  if (hit_id) {
    vnet_object_t query = {.id = hit_id, .kind = observed.id};
    if (vnet_rpc(VNET_HITS, token, &query, &r) ||
        r.object.id != hit_id || r.object.kind != observed.id)
      goto done;
    printf("{\"id\":%u,\"revision\":%u,\"hits\":%llu}\n", hit_id, observed.id,
           ((unsigned long long)r.object.b << 32) | r.object.a);
  }
  s->observed_generation = s->generation;
  s->observed_hash = aos_vnet_hash(&s->config);
  *bound = observed.g & 0xffu;
  s->link_mask = (observed.g >> 8) & 0xffu;
  s->runtime_revision = observed.id;
  rc = 0;
done:
  close(g_stream_fd);
  g_stream_fd = -1;
  return rc;
}
static void vnet_result(const vnet_desired_t *s, const char *phase,
                        uint32_t bound, uint32_t selected, int objects) {
  uint32_t required = 0;
  for (uint32_t i = 0; i < s->config.count; i++)
    if (s->config.objects[i].kind == VNET_PORT &&
        (s->config.objects[i].b & VNET_PORT_UP))
      required |= 1u << s->config.objects[i].a;
  if (!strcmp(phase, "applied"))
    phase = (bound & required) == required ? "ready" : "waiting_ports";
  printf("{\"version\":2,\"generation\":%llu,\"observed_generation\":%llu,"
         "\"hash\":%u,\"next_id\":%u,\"phase\":\"%s\",\"bound_mask\":%u,"
         "\"required_mask\":%u,\"runtime_revision\":%u,\"link_mask\":%u,"
         "\"objects\":[",
         (unsigned long long)s->generation,
         (unsigned long long)s->observed_generation, aos_vnet_hash(&s->config),
         s->next_id, phase, bound, required, s->runtime_revision, s->link_mask);
  unsigned count = 0;
  if (objects)
    for (uint32_t i = 0; i < s->config.count; i++)
      if (!selected || s->config.objects[i].id == selected) {
        if (count++)
          printf(",");
        vnet_print_object(&s->config.objects[i]);
      }
  printf("]}\n");
  fflush(stdout);
}
static int cmd_vnet(int n, char **a) {
  const char *path = 0;
  int offline = 0;
  while (n && a[0][0] == '-') {
    if (!strcmp(a[0], "--state") && n >= 2) {
      path = a[1];
      a += 2;
      n -= 2;
    } else if (!strcmp(a[0], "--offline")) {
      offline = 1;
      a++;
      n--;
    } else
      return vnet_usage();
  }
  if (!path || !n)
    return vnet_usage();
  const char *op = *a++;
  n--;
  int watch = !strcmp(op, "watch");
  if (watch && offline)
    return vnet_usage();
  for (;;) {
    int lock = vnet_store_lock(path);
    if (lock < 0) {
      perror("VNET state lock");
      return 1;
    }
    vnet_desired_t s;
    uint32_t bound = 0, selected = 0;
    int rc = 0, changed = 0, objects = 0;
    const char *phase = "unobserved";
    if (!strcmp(op, "init")) {
      struct stat st;
      if (n || !lstat(path, &st) || errno != ENOENT) {
        fprintf(stderr, "VNET state already exists or invalid init\n");
        close(lock);
        return 1;
      }
      s = (vnet_desired_t){.generation = 1,
                           .next_id = 1,
                           .config = {.version = AOS_VNET_VERSION}};
      if (vnet_random(s.owner) || vnet_store_save(path, &s)) {
        perror("VNET initialize");
        close(lock);
        return 1;
      }
    } else if (vnet_store_load(path, &s)) {
      perror("VNET state (refusing corrupt/unknown store)");
      close(lock);
      return 1;
    }
    if (!strcmp(op, "hits")) {
      if (offline || n != 1 || !(selected = parse_u32(a[0], "id")))
        rc = 2;
      else
        rc = vnet_reconcile(&s, 0, &bound, selected) != 0;
      close(lock);
      return rc;
    }
    if (!strcmp(op, "list")) {
      if (n)
        rc = 2;
      objects = 1;
    } else if (!strcmp(op, "get")) {
      if (n != 1)
        rc = 2;
      else {
        selected = parse_u32(a[0], "id");
        objects = 1;
        int found = 0;
        for (uint32_t i = 0; i < s.config.count; i++)
          if (s.config.objects[i].id == selected)
            found = 1;
        if (!found || !selected)
          rc = 1;
      }
    } else if (!strcmp(op, "reconcile") || !strcmp(op, "status") || watch ||
               !strcmp(op, "init")) {
      if (n)
        rc = 2;
    } else {
      const char *verb = op;
      if (!strcmp(op, "port")) {
        if (!n) {
          close(lock);
          return vnet_usage();
        }
        verb = *a++;
        n--;
      }
      if (n < 1 || vnet_generation(a[0]) != s.generation) {
        fprintf(stderr, "VNET desired generation conflict\n");
        close(lock);
        return 1;
      }
      a++;
      n--;
      aos_vnet_config_t next = s.config;
      int valid = 0;
      if (!strcmp(verb, "apply") && n == 1)
        valid = !vnet_manifest(a[0], &next);
      else if (!strcmp(verb, "put") || !strcmp(verb, "update") ||
               !strcmp(verb, "create")) {
        vnet_object_t record;
        char *words[12];
        unsigned count = (unsigned)n;
        char id[16];
        if (!strcmp(verb, "create")) {
          if (n < 2 || n > 10)
            rc = 2;
          else {
            snprintf(id, sizeof(id), "%u", s.next_id);
            words[0] = a[0];
            words[1] = id;
            for (int i = 1; i < n; i++)
              words[i + 1] = a[i];
            count++;
          }
        } else {
          if (n < 3 || n > 11)
            rc = 2;
          else
            for (int i = 0; i < n; i++)
              words[i] = a[i];
        }
        if (!rc && !vnet_record(count, words, &record)) {
          uint32_t i = 0;
          while (i < next.count && next.objects[i].id != record.id)
            i++;
          if (!strcmp(verb, "update") && i == next.count)
            rc = 1;
          else if (i == next.count && next.count == VNET_MAX_OBJECTS)
            rc = 1;
          else {
            if (i == next.count)
              next.count++;
            next.objects[i] = record;
            for (uint32_t j = i;
                 j > 0 && next.objects[j].id < next.objects[j - 1].id; j--) {
              vnet_object_t t = next.objects[j];
              next.objects[j] = next.objects[j - 1];
              next.objects[j - 1] = t;
            }
            selected = record.id;
            valid = 1;
          }
        }
      } else if ((!strcmp(verb, "delete") && n == 1) ||
                 (!strcmp(verb, "rename") && n == 2) ||
                 ((!strcmp(verb, "up") || !strcmp(verb, "down")) && n == 1) ||
                 (!strcmp(verb, "start") && n == 2)) {
        uint32_t id = parse_u32(a[0], "id"), i = 0;
        while (i < next.count && next.objects[i].id != id)
          i++;
        if (i < next.count) {
          vnet_object_t *o = &next.objects[i];
          if (!strcmp(verb, "delete")) {
            for (uint32_t j = i + 1; j < next.count; j++)
              next.objects[j - 1] = next.objects[j];
            next.count--;
            valid = 1;
          } else if (!strcmp(verb, "rename") && o->kind == VNET_VRF &&
                     strlen(a[1]) < VNET_NAME_BYTES) {
            memset(&o->a, 0, VNET_NAME_BYTES);
            memcpy(&o->a, a[1], strlen(a[1]));
            valid = 1;
          } else if (o->kind == VNET_PORT) {
            if (!strcmp(verb, "up")) {
              o->b |= VNET_PORT_UP;
              valid = o->e != UINT32_MAX;
              if (valid)
                o->e++;
            } else if (!strcmp(verb, "down")) {
              o->b &= ~VNET_PORT_UP;
              valid = o->e != UINT32_MAX;
              if (valid)
                o->e++;
            } else if (!strcmp(verb, "start")) {
              uint32_t start = parse_u32(a[1], "start");
              if (start <= 1) {
                o->b =
                    (o->b & ~VNET_PORT_START) | (start ? VNET_PORT_START : 0);
                valid = 1;
              }
            }
          }
        }
      }
      if (!valid || vnet_store_import(&s, &next)) {
        fprintf(stderr, "VNET edit rejected (invalid graph, dependency, stale "
                        "ID or capacity)\n");
        close(lock);
        return rc ? rc : 1;
      }
      if (vnet_store_save(path, &s)) {
        perror("VNET durable write");
        close(lock);
        return 1;
      }
      changed = 1;
      objects = 1;
    }
    if (rc) {
      close(lock);
      return rc;
    }
    if (!offline && (changed || !strcmp(op, "reconcile") ||
                     !strcmp(op, "status") || watch)) {
      rc = vnet_reconcile(&s, changed || !strcmp(op, "reconcile") || watch,
                          &bound, 0);
      if (!rc) {
        phase = "applied";
        if (vnet_store_save(path, &s)) {
          perror("VNET observation write");
          rc = 1;
          phase = "pending";
        }
      } else
        phase = rc == 1 ? "drift" : "pending";
    }
    vnet_result(&s, phase, bound, selected, objects);
    close(lock);
    if (!watch)
      return rc ? 1 : 0;
    struct timespec pause = {1, 0};
    nanosleep(&pause, 0);
  }
}

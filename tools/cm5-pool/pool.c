// SPDX-License-Identifier: BSD-2-Clause
#define _GNU_SOURCE
#include "pool.h"
#include "worker.h"
#include <errno.h>
#include <mpi.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <unistd.h>

extern char **environ;
static MPI_Comm group;
static _Noreturn void stop(const char *why) {
  fprintf(stderr, "pool rejected %s\n", why);
  fflush(stderr);
  MPI_Abort(group, 2);
  abort();
}
#define REQUIRE(expr)                                                          \
  do {                                                                         \
    if (!(expr))                                                               \
      stop(#expr);                                                             \
  } while (0)

static enum pool_mode mode;
static uint32_t shader[16385], shader_bytes;
static uint32_t generation;
enum { REQUEST = 1, INPUT, RECEIPT, RESULT };

static void receive(uint32_t *p, int n, int from, int tag) {
  MPI_Status status;
  MPI_Recv(p, n, MPI_UINT32_T, from, tag, group, &status);
  int got;
  MPI_Get_count(&status, MPI_UINT32_T, &got);
  REQUIRE(got == n);
}

// No MPI state is shared with the compute program after exec. This is
// crash containment for trusted jobs, not a security boundary.
struct child {
  pid_t pid;
  struct work_page *page;
};
static struct child start(const uint32_t *h, uint32_t stage,
                          const uint32_t *input) {
  int fd = memfd_create("cm5-tile", MFD_CLOEXEC);
  REQUIRE(fd >= 0 && ftruncate(fd, sizeof(struct work_page)) == 0);
  struct work_page *page =
      mmap(NULL, sizeof(*page), PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
  REQUIRE(page != MAP_FAILED);
  page->supervisor = getpid();
  memcpy(page->header, h, sizeof(page->header));
  page->stage = stage;
  page->mode = mode;
  if (stage == CPU_THEN_COMPUTE) {
    page->shader_bytes = shader_bytes;
    memcpy(page->shader, shader, shader_bytes);
  }
  if (input)
    memcpy(page->data, input, h[LENGTH] * sizeof(uint32_t));
  posix_spawn_file_actions_t actions;
  REQUIRE(!posix_spawn_file_actions_init(&actions));
  REQUIRE(!posix_spawn_file_actions_adddup2(&actions, fd, WORK_FD));
  REQUIRE(!posix_spawn_file_actions_addclosefrom_np(&actions, WORK_FD + 1));
  char *const args[] = {"cm5-tile", "--compute", NULL};
  pid_t pid;
  REQUIRE(!posix_spawn(&pid, "/proc/self/exe", &actions, NULL, args, environ));
  posix_spawn_file_actions_destroy(&actions);
  close(fd);
  return (struct child){pid, page};
}

// Negative means still running. Only a clean exit authorizes publication.
static int collect(struct child child, int flags) {
  int status;
  pid_t result;
  do
    result = waitpid(child.pid, &status, flags);
  while (result < 0 && errno == EINTR);
  REQUIRE(result >= 0);
  if (!result)
    return -1;
  return WIFEXITED(status) ? (WEXITSTATUS(status) != 0)
                           : 128 + WTERMSIG(status);
}

static void serve(const uint32_t control[3]) {
  uint32_t reply[HEADER_WORDS + 1];
  uint32_t *input = control[2] ? malloc(POOL_MAX_CHUNK * sizeof(*input)) : NULL;
  REQUIRE(!control[2] || input);
  for (;;) {
    receive(reply, HEADER_WORDS, 0, REQUEST);
    REQUIRE(reply[MAP] == generation);
    uint32_t n = reply[LENGTH];
    if (!n)
      break;
    REQUIRE(n >= POOL_CORES && n <= POOL_MAX_CHUNK && n <= control[0] &&
            reply[OFFSET] <= control[0] - n && reply[ATTEMPT] <= 1);
    if (input)
      receive(input, n, 0, INPUT);
    struct child c = start(reply, control[1], input);
    int status = collect(c, 0);
    reply[HEADER_WORDS] = status;
#ifdef CM5_POOL_TEST
    const char *fault = getenv("CM5_TILE_FAULT");
    if (fault && !strcmp(fault, "stale") && generation == 5)
      --reply[MAP];
#endif
    MPI_Send(reply, HEADER_WORDS + 1, MPI_UINT32_T, 0, RECEIPT, group);
    if (!status)
      MPI_Send(c.page->data, n, MPI_UINT32_T, 0, RESULT, group);
    munmap(c.page, sizeof(*c.page));
  }
  free(input);
}

struct slot {
  uint32_t h[HEADER_WORDS];
  unsigned completed;
  int offline;
};

static void schedule(const uint32_t control[3], const uint32_t *input,
                     uint32_t *output) {
  uint32_t count = control[0], tiles = count / POOL_CORES;
  if (tiles > POOL_TILES)
    tiles = POOL_TILES;
  // Allocate each interval once. At most one additional entry per tile.
  uint32_t queue[2 * POOL_TILES][HEADER_WORDS];
  uint32_t next = 0, tail = tiles, offset = 0, done = 0;
  for (uint32_t i = 0; i < tiles; i++) {
    uint32_t n = count / tiles + (i < count % tiles);
    uint32_t task[] = {generation, offset, n, 0};
    memcpy(queue[i], task, sizeof(task));
    offset += n;
  }
  struct slot slots[POOL_NODES] = {0};
  struct child local = {0};
  while (done < tiles) {
    unsigned busy = 0;
    for (int i = 0; i < POOL_NODES; i++) {
      struct slot *s = &slots[i];
      if (s->offline)
        continue;
      if (!s->h[LENGTH] && next < tail) {
        memcpy(s->h, queue[next++], sizeof(s->h));
        const uint32_t *src = input ? input + s->h[OFFSET] : NULL;
        if (!i)
          local = start(s->h, control[1], src);
        else {
          MPI_Send(s->h, HEADER_WORDS, MPI_UINT32_T, i, REQUEST, group);
          if (src)
            MPI_Send(src, s->h[LENGTH], MPI_UINT32_T, i, INPUT, group);
        }
      }
      busy += s->h[LENGTH] != 0;
    }
    REQUIRE(busy);
    int rank = 0;
    int status = slots[0].h[LENGTH] ? collect(local, WNOHANG) : -1;
    if (status < 0) {
      MPI_Status incoming;
      int ready;
      MPI_Iprobe(MPI_ANY_SOURCE, RECEIPT, group, &ready, &incoming);
      if (!ready) {
        usleep(500);
        continue;
      }
      rank = incoming.MPI_SOURCE;
      uint32_t receipt[HEADER_WORDS + 1];
      receive(receipt, HEADER_WORDS + 1, rank, RECEIPT);
      REQUIRE(slots[rank].h[LENGTH]);
      if (memcmp(receipt, slots[rank].h, sizeof(slots[rank].h)))
        stop("stale completion");
      status = receipt[HEADER_WORDS];
    }
    struct slot *s = &slots[rank];
    if (!status) {
      uint32_t *dst = output + s->h[OFFSET];
      if (!rank)
        memcpy(dst, local.page->data, s->h[LENGTH] * sizeof(*dst));
      else
        receive(dst, s->h[LENGTH], rank, RESULT);
      s->completed++;
      done++;
    } else {
      fprintf(stderr, "map %u offset %u rank %d exit %d attempt %u\n",
              generation, s->h[OFFSET], rank, status, s->h[ATTEMPT]);
      if (status < 128)
        stop("compute rejected task");
      if (s->h[ATTEMPT])
        stop("retry exhausted");
      s->offline = 1;
      s->h[ATTEMPT] = 1;
      memcpy(queue[tail++], s->h, sizeof(s->h));
    }
    if (!rank)
      munmap(local.page, sizeof(*local.page));
    s->h[LENGTH] = 0;
  }
  uint32_t finish[HEADER_WORDS] = {generation};
  for (int i = 1; i < POOL_NODES; ++i)
    MPI_Send(finish, HEADER_WORDS, MPI_UINT32_T, i, REQUEST, group);
  printf("{\"map\":%u,\"tiles\":%u,\"retries\":%u,\"completed\":[", generation,
         tiles, tail - tiles);
  for (int i = 0; i < POOL_NODES; i++)
    printf("%s%u", i ? "," : "", slots[i].completed);
  puts("]}");
}

static void execute(const uint32_t control[3], const uint32_t *input,
                    uint32_t *output) {
  REQUIRE(++generation);
  REQUIRE(control[0] >= POOL_NODES * POOL_CORES &&
          control[0] <= POOL_NODES * POOL_MAX_CHUNK);
  REQUIRE(control[1] == CPU_ONLY ||
          (control[1] == CPU_THEN_COMPUTE && shader_bytes));
  if (output)
    schedule(control, input, output);
  else
    serve(control);
}
void pool_map(enum pool_stage stage, const uint32_t *input, uint32_t *output,
              uint32_t count) {
  REQUIRE(count && output && input != output);
  uint32_t control[] = {count, stage, input != NULL};
  MPI_Bcast(control, 3, MPI_UINT32_T, 0, group);
  execute(control, input, output);
}

int main(int argc, char **argv) {
  if (argc == 2 && !strcmp(argv[1], "--compute"))
    return compute_tile();
  int level, rank, size;
  MPI_Init_thread(&argc, &argv, MPI_THREAD_FUNNELED, &level);
  group = MPI_COMM_WORLD;
  MPI_Comm_rank(group, &rank);
  MPI_Comm_size(group, &size);
  REQUIRE(level >= MPI_THREAD_FUNNELED);
  if (size != POOL_NODES) {
    if (!rank)
      fprintf(stderr, "pool rejected wrong worker count\n");
    MPI_Finalize();
    return 2;
  }
  REQUIRE(argc == 3);
  if (!strcmp(argv[1], "v3dv"))
    mode = POOL_V3DV;
  else
    REQUIRE(!strcmp(argv[1], "software"));
  int selected = mode;
  MPI_Bcast(&selected, 1, MPI_INT, 0, group);
  REQUIRE(selected == (int)mode);
  if (mode == POOL_V3DV) {
    MPI_Comm local;
    MPI_Comm_split_type(group, MPI_COMM_TYPE_SHARED, rank, MPI_INFO_NULL,
                        &local);
    int local_size;
    MPI_Comm_size(local, &local_size);
    MPI_Comm_free(&local);
    int largest;
    MPI_Allreduce(&local_size, &largest, 1, MPI_INT, MPI_MAX, group);
    if (largest != 1) {
      if (!rank)
        fprintf(stderr, "pool rejected duplicate hardware domain\n");
      MPI_Finalize();
      return 2;
    }
  }
  if (!rank && strcmp(argv[2], "-")) {
    FILE *fp = fopen(argv[2], "rb");
    REQUIRE(fp);
    shader_bytes = fread(shader, 1, sizeof(shader), fp);
    REQUIRE(!ferror(fp) && feof(fp) && shader_bytes >= 20 &&
            shader_bytes <= 65536 && !(shader_bytes % 4));
    fclose(fp);
  }
  MPI_Bcast(&shader_bytes, 1, MPI_UINT32_T, 0, group);
  if (shader_bytes) {
    MPI_Bcast(shader, shader_bytes / 4, MPI_UINT32_T, 0, group);
    REQUIRE(shader[0] == 0x07230203u);
  }
  int result = 0;
  uint32_t control[3] = {0};
  if (!rank) {
    result = pool_main();
    MPI_Bcast(control, 3, MPI_UINT32_T, 0, group);
  } else {
    for (;;) {
      MPI_Bcast(control, 3, MPI_UINT32_T, 0, group);
      if (!control[0])
        break;
      execute(control, NULL, NULL);
    }
  }
  MPI_Bcast(&result, 1, MPI_INT, 0, group);
  if (!rank)
    printf(
        "{\"backend\":\"%s\",\"ranks\":6,\"cpu_workers\":24,\"status\":%d}\n",
        argv[1], result);
  MPI_Finalize();
  return result;
}

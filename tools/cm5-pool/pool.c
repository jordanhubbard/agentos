// SPDX-License-Identifier: BSD-2-Clause
#define _GNU_SOURCE
#include "pool.h"
#include "queue.h"
#include "worker.h"
#include <fcntl.h>
#include <mpi.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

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
    struct child c =
        start_tile(reply, control[1], input, mode, shader, shader_bytes);
    int status = collect_tile(c, 0);
    reply[HEADER_WORDS] = status;
#ifdef CM5_POOL_TEST
    const char *fault = getenv("CM5_TILE_FAULT");
    if (!status && fault && !strcmp(fault, "wrong") && generation == 5 &&
        reply[OFFSET] == 8193)
      c.page->data[n - 1] ^= 1;
    if (fault && !strcmp(fault, "stale") && generation == 5)
      --reply[MAP];
    if (fault && !strcmp(fault, "bad-status") && generation == 5)
      reply[HEADER_WORDS] = UINT32_MAX;
#endif
    MPI_Send(reply, HEADER_WORDS + 1, MPI_UINT32_T, 0, RECEIPT, group);
    if (!reply[HEADER_WORDS])
      MPI_Send(c.page->data, n, MPI_UINT32_T, 0, RESULT, group);
    munmap(c.page, sizeof(*c.page));
  }
  free(input);
}

static void schedule(const uint32_t control[3], const uint32_t *input,
                     uint32_t *output) {
  struct work_queue q;
  partition(&q, generation, control[0]);
  // Keep the caller's array intact even if the final receipt is rejected.
  // Verify the same private bytes that will be published on success.
  size_t bytes = control[0] * sizeof(*output);
  uint32_t *staged = malloc(bytes);
  REQUIRE(staged);
  struct slot *slots = q.slots;
  struct child local = {0};
  while (q.done < q.tiles) {
    unsigned busy = 0;
    for (int i = 0; i < POOL_NODES; i++) {
      struct slot *s = &slots[i];
      if (s->offline)
        continue;
      if (assign_tile(&q, s)) {
        const uint32_t *src = input ? input + s->h[OFFSET] : NULL;
        if (!i)
          local = start_tile(s->h, control[1], src, mode, shader, shader_bytes);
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
    int status = slots[0].h[LENGTH] ? collect_tile(local, WNOHANG) : -1;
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
      uint32_t code = receipt[HEADER_WORDS];
      if (code > 1 && !tile_retryable(code))
        stop("invalid completion status");
      status = (int)code;
    }
    struct slot *s = &slots[rank];
    if (!status) {
      uint32_t *tile = staged + s->h[OFFSET];
      if (rank)
        receive(tile, s->h[LENGTH], rank, RESULT);
      else
        memcpy(tile, local.page->data, s->h[LENGTH] * sizeof(*tile));
      if (!pool_verify(control[1], input, s->h[OFFSET], tile, s->h[LENGTH])) {
        fprintf(stderr, "invalid result rank %d map %u offset %u attempt %u\n",
                rank, generation, s->h[OFFSET], s->h[ATTEMPT]);
        stop("invalid tile");
      }
    } else {
      fprintf(stderr, "map %u offset %u rank %d exit %d attempt %u\n",
              generation, s->h[OFFSET], rank, status, s->h[ATTEMPT]);
      if (!tile_retryable(status))
        stop("compute rejected task");
    }
    if (!rank)
      munmap(local.page, sizeof(*local.page));
    if (!retire_tile(&q, s, !status))
      stop("retry exhausted");
  }
  uint32_t finish[HEADER_WORDS] = {generation};
  for (int i = 1; i < POOL_NODES; ++i)
    MPI_Send(finish, HEADER_WORDS, MPI_UINT32_T, i, REQUEST, group);
  memcpy(output, staged, bytes);
  free(staged);
  printf("{\"map\":%u,\"tiles\":%u,\"retries\":%u,\"completed\":[", generation,
         q.tiles, q.tail - q.tiles);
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
  REQUIRE(pool_buffers_valid(input, output, count));
  uint32_t control[] = {count, stage, input != NULL};
  MPI_Bcast(control, 3, MPI_UINT32_T, 0, group);
  execute(control, input, output);
}

int main(int argc, char **argv) {
  if (argc == 2 && !strcmp(argv[1], "--compute"))
    return compute_tile();
#if defined(CM5_POOL_TEST) || defined(CM5_RANK_LOG_TEST)
  // Local fault tests must retain the rejection even if MPI_Abort
  // terminates Hydra before its stderr forwarding pipe drains.
  const char *diagnostic = getenv("CM5_TEST_RANK_LOG");
  if (diagnostic && (!freopen(diagnostic, "a", stderr) ||
                     setvbuf(stderr, NULL, _IONBF, 0)))
    return 3;
#endif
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
    // A blocking open here can strand every other rank in MPI_Bcast.
    int fd = open(argv[2], O_RDONLY | O_CLOEXEC | O_NONBLOCK | O_NOFOLLOW |
                              O_NOCTTY);
    REQUIRE(fd >= 0);
    struct stat st;
    REQUIRE(!fstat(fd, &st) && S_ISREG(st.st_mode));
    FILE *fp = fdopen(fd, "rb");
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
  int ready = worker_ready(mode, shader, shader_bytes), all_ready;
  MPI_Allreduce(&ready, &all_ready, 1, MPI_INT, MPI_MIN, group);
  if (!all_ready) {
    if (!rank)
      fprintf(stderr, "pool rejected worker resources\n");
    MPI_Finalize();
    return 2;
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

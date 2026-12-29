// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include "contracts/compute_link.h"
#include <openssl/evp.h>
#include <openssl/rand.h>

struct link_public {
  uint8_t gateway[32], board[32];
};

static int link_valid(const uint8_t key[32], const void *msg, size_t n,
                      const uint8_t sig[64]) {
  EVP_PKEY *p = EVP_PKEY_new_raw_public_key(EVP_PKEY_ED25519, NULL, key, 32);
  EVP_MD_CTX *ctx = EVP_MD_CTX_new();
  int ok = p && ctx && EVP_DigestVerifyInit(ctx, NULL, NULL, NULL, p) == 1 &&
           EVP_DigestVerify(ctx, sig, 64, msg, n) == 1;
  EVP_MD_CTX_free(ctx);
  EVP_PKEY_free(p);
  return ok;
}

static EVP_PKEY *private_link(const uint8_t seed[32]) {
  return EVP_PKEY_new_raw_private_key(EVP_PKEY_ED25519, NULL, seed, 32);
}
#ifdef CM5_GATEWAY
static struct aos_link_keys credentials;
static unsigned transport = 1;

static void sign_frame(struct aos_signed_request *r, int foreign) {
  EVP_PKEY *p = foreign ? EVP_PKEY_Q_keygen(NULL, NULL, "ED25519")
                        : private_link(credentials.seed);
  EVP_MD_CTX *ctx = EVP_MD_CTX_new();
  size_t n = sizeof(r->signature);
  CHECK(p && ctx && EVP_DigestSignInit(ctx, NULL, NULL, NULL, p) == 1 &&
        EVP_DigestSign(ctx, r->signature, &n, (const unsigned char *)r,
                       sizeof(*r) - 64) == 1 &&
        n == 64);
  EVP_MD_CTX_free(ctx);
  EVP_PKEY_free(p);
}
static int trusted_reply(const struct aos_signed_response *r) {
  return r->domain == AOS_SIGN_RESPONSE && r->slot == credentials.slot &&
         r->number == transport &&
         link_valid(credentials.peer, r, sizeof(*r) - 64, r->signature);
}
#else
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/un.h>
static struct aos_link_keys launch_keys[N];
static void generate_key(uint8_t seed[32], uint8_t pub[32]) {
  TEST(RAND_priv_bytes(seed, 32) == 1);
  EVP_PKEY *p = private_link(seed);
  size_t n = 32;
  TEST(p && EVP_PKEY_get_raw_public_key(p, pub, &n) == 1 && n == 32);
  EVP_PKEY_free(p);
}
// Hold this exact connection through delivery. A pathname alone cannot
// identify which of the six QEMU children will receive the seed.
static int board_uart(unsigned i, pid_t expected) {
  struct sockaddr_un addr = {.sun_family = AF_UNIX};
  TEST(i < N && expected > 0);
  TEST(snprintf(addr.sun_path, sizeof(addr.sun_path), "%s.uart", sock[i]) <
       (int)sizeof(addr.sun_path));
  int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
  TEST(fd >= 0);
  TEST(!connect(fd, (struct sockaddr *)&addr, sizeof(addr)));
  struct ucred peer;
  socklen_t size = sizeof(peer);
  TEST(!getsockopt(fd, SOL_SOCKET, SO_PEERCRED, &peer, &size) && size == sizeof(peer));
  TEST(peer.pid == expected && peer.uid == geteuid());
  return fd;
}
// This is the trusted launcher, prior to starting the worker. The board
// receives a seed once via its private UART. Only public bytes go to disk.
static void provision(unsigned i, int fd, const char *serial, unsigned prior, int bound) {
  TEST(i < N && prior <= AOS_LINK_MAPS);
  struct aos_link_keys local = {.slot = i};
  if (prior == AOS_LINK_MAPS)
    local.mode = AOS_LINK_PARKED;
  else if (bound || prior) {
    local.prior_maps = prior;
    local.mode = bound ? AOS_LINK_STENCIL : AOS_LINK_RESUME;
  }
  TEST(aos_link_boot_valid(&local));
  struct aos_link_keys *gateway = &launch_keys[i];
  *gateway = local;
  generate_key(local.seed, gateway->peer);
  generate_key(gateway->seed, local.peer);
  struct link_public pub;
  memcpy(pub.board, gateway->peer, 32);
  memcpy(pub.gateway, local.peer, 32);
  ssize_t sent = send(fd, &local, sizeof(local), MSG_NOSIGNAL);
  if (sent != sizeof(local)) OPENSSL_cleanse(&local, sizeof(local));
  TEST(sent == sizeof(local));
  for (unsigned j = 0; j < 1000 && !matches(serial, AOS_LINK_READY); j++)
    usleep(10000);
  TEST(matches(serial, AOS_LINK_READY) == 1);
  close(fd);
  FILE *f = fopen(serial, "rb");
  unsigned char log[65536];
  TEST(f);
  size_t used = fread(log, 1, sizeof(log), f);
  TEST(feof(f) && !ferror(f) && !memmem(log, used, local.seed, 32));
  fclose(f);
  OPENSSL_cleanse(&local, sizeof(local));
  char path[64];
  snprintf(path, sizeof(path), "public-%u.bin", i);
  f = fopen(path, "wb");
  TEST(f && fwrite(&pub, sizeof(pub), 1, f) == 1 && !fclose(f));
}
// Pass a single slot to exec via stdin, never via argv, files or environment.
static void gateway_input(int slot) {
  int p[2];
  if (pipe(p) ||
      write(p[1], &launch_keys[slot], sizeof(*launch_keys)) !=
          sizeof(*launch_keys) ||
      dup2(p[0], STDIN_FILENO) < 0)
    _exit(125);
  if (p[0] != STDIN_FILENO)
    close(p[0]);
  close(p[1]);
}
#endif

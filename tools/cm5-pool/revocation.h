// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include "checkpoint.h"
#include <fcntl.h>
#include <openssl/x509v3.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

// Single-threaded Linux pool process. A dedicated job CA signs all leaves
// directly. Each authorization uses a single bounded, atomically replaced
// DER file. Never fall back to cached policy after a failed refresh.
static const char *crl_path;
static struct crl_revision latest;
#ifdef CM5_POOL_TEST
#include <signal.h>
#include <stdio.h>
static bool pause_after_leaf;
#endif

static bool verify_leaf(X509_STORE *store, STACK_OF(X509_CRL) * lists,
                        X509 *leaf, bool *revoked) {
  X509_STORE_CTX *ctx = X509_STORE_CTX_new();
  bool valid = false;
  if (ctx && leaf && X509_STORE_CTX_init(ctx, store, leaf, NULL) == 1) {
    if (lists) {
      X509_STORE_CTX_set0_crls(ctx, lists);
      X509_STORE_CTX_set_flags(ctx, X509_V_FLAG_CRL_CHECK);
    }
    int result = X509_verify_cert(ctx);
    if (sk_X509_num(X509_STORE_CTX_get0_chain(ctx)) == 2) {
      valid = result == 1;
      if (revoked && lists && result == 0 &&
          X509_STORE_CTX_get_error_depth(ctx) == 0 &&
          X509_STORE_CTX_get_error(ctx) == X509_V_ERR_CERT_REVOKED)
        *revoked = true;
    }
  }
  X509_STORE_CTX_free(ctx);
  return valid;
}

// One policy snapshot for the whole decision, even if the operator
// replaces the file while we walk the job roster.
enum { CRL_LIMIT = 65536 };
#include "worker_policy.h"

static unsigned char received_list[CRL_LIMIT];
static size_t received_size;
static struct crl_revision received_revision;

static bool covers_local(void) {
  return received_revision.number > latest.number ||
         (received_revision.number == latest.number &&
          !memcmp(received_revision.hash, latest.hash, sizeof(latest.hash)));
}
static size_t read_list(const char *path, unsigned char *data) {
  int fd = open(path, O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK);
  if (fd < 0)
    return 0;
  struct stat st;
  bool valid = !fstat(fd, &st) && S_ISREG(st.st_mode) && st.st_size > 0 &&
               st.st_size <= CRL_LIMIT &&
               read(fd, data, CRL_LIMIT) == st.st_size;
  close(fd);
  return valid ? (size_t)st.st_size : 0;
}

static bool verify_list(X509_STORE *store, X509 *local, X509 *const *peers,
                        unsigned count, const unsigned char *data, size_t size,
                        struct crl_revision *floor) {
  if (!size || size > CRL_LIMIT)
    return false;
  const unsigned char *cursor = data;
  X509_CRL *crl = d2i_X509_CRL(NULL, &cursor, size);
  STACK_OF(X509_CRL) *lists = sk_X509_CRL_new_null();
  ASN1_INTEGER *number =
      crl ? X509_CRL_get_ext_d2i(crl, NID_crl_number, NULL, NULL) : NULL;
  uint64_t serial;
  bool revoked = false;
  unsigned char digest[32];
  bool valid =
      crl && cursor == data + size && number &&
      ASN1_INTEGER_get_uint64(&serial, number) && serial > 0 &&
      serial >= floor->number && X509_CRL_get0_nextUpdate(crl) &&
      X509_CRL_get_ext_by_NID(crl, NID_delta_crl, -1) < 0 &&
      X509_CRL_get_ext_by_NID(crl, NID_issuing_distribution_point, -1) < 0 &&
      EVP_Digest(data, size, digest, NULL, EVP_sha256(), NULL) &&
      (serial != floor->number ||
       !memcmp(floor->hash, digest, sizeof(digest))) &&
      lists && sk_X509_CRL_push(lists, crl) &&
      verify_leaf(store, lists, local, &revoked);
  // A revoked local leaf must never authorize work. Check its direct
  // trust path separately before persisting the authenticated denial.
  if (valid || (revoked && verify_leaf(store, NULL, local, NULL))) {
    if (serial > floor->number) {
      floor->number = serial;
      memcpy(floor->hash, digest, sizeof(digest));
      if (floor == &latest && !checkpoint_advance(&latest))
        abort_checkpoint_session();
      // Save authenticated withdrawals too. A failed peer check must
      // not make an older revision usable after restarting the worker.
      if (policy_dir >= 0) {
        if (floor == &latest)
          policy_save(operator_list, data, size);
        else if (floor == &received_revision && covers_local())
          policy_save(delivered_list, data, size);
      }
    }
#ifdef CM5_POOL_TEST
    if (pause_after_leaf && valid && count) {
      pause_after_leaf = false;
      fprintf(stderr, "paused after local CRL check %llu\n",
              (unsigned long long)serial);
      raise(SIGSTOP);
    }
#endif
    for (unsigned i = 0; valid && i < count; ++i)
      valid = verify_leaf(store, lists, peers[i], NULL);
  }
  ASN1_INTEGER_free(number);
  sk_X509_CRL_free(lists);
  X509_CRL_free(crl);
  return valid;
}

// Verify into temporary revisions before enabling publication. Startup
// must never write a provisioned file merely because it was read.
static bool policy_restore(const char *path, X509_STORE *store, X509 *local) {
  if (!policy_lock(path))
    return false;
  static unsigned char data[CRL_LIMIT];
  struct crl_revision disk = {0}, remote = {0};
  size_t n = policy_read(operator_list, data);
  received_size = policy_read(delivered_list, received_list);
  if (!verify_list(store, local, NULL, 0, data, n, &disk) ||
      !verify_list(store, local, NULL, 0, received_list, received_size, &remote))
    return false;
  latest = disk;
  received_revision = remote;
  return covers_local();
}

static bool revocation_allowed_set(X509_STORE *store, X509 *local,
                                   X509 *const *peers, unsigned count) {
  if (!crl_path)
    return true;
  static unsigned char data[CRL_LIMIT];
  size_t size = read_list(crl_path, data);
  if (!verify_list(store, local, peers, count, data, size, &latest))
    return false;
  if (!received_size)
    return true;
  return verify_list(store, local, peers, count, received_list, received_size,
                     &received_revision) &&
         covers_local();
}

static bool revocation_allowed(X509_STORE *store, X509 *local, X509 *peer) {
  return revocation_allowed_set(store, local, &peer, peer ? 1 : 0);
}

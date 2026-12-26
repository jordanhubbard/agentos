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
static bool revocation_allowed_set(X509_STORE *store, X509 *local,
                                   X509 *const *peers, unsigned count) {
  if (!crl_path)
    return true;
  static unsigned char data[65536];
  int fd = open(crl_path, O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK);
  if (fd < 0)
    return false;
  struct stat st;
  bool valid = !fstat(fd, &st) && S_ISREG(st.st_mode) && st.st_size > 0 &&
               st.st_size <= (off_t)sizeof(data) &&
               read(fd, data, sizeof(data)) == st.st_size;
  close(fd);
  if (!valid)
    return false;
  const unsigned char *cursor = data;
  X509_CRL *crl = d2i_X509_CRL(NULL, &cursor, st.st_size);
  STACK_OF(X509_CRL) *lists = sk_X509_CRL_new_null();
  ASN1_INTEGER *number =
      crl ? X509_CRL_get_ext_d2i(crl, NID_crl_number, NULL, NULL) : NULL;
  uint64_t serial;
  bool revoked = false;
  unsigned char digest[32];
  valid =
      crl && cursor == data + st.st_size && number &&
      ASN1_INTEGER_get_uint64(&serial, number) && serial > 0 &&
      serial >= latest.number && X509_CRL_get0_nextUpdate(crl) &&
      X509_CRL_get_ext_by_NID(crl, NID_delta_crl, -1) < 0 &&
      X509_CRL_get_ext_by_NID(crl, NID_issuing_distribution_point, -1) < 0 &&
      EVP_Digest(data, st.st_size, digest, NULL, EVP_sha256(), NULL) &&
      (serial != latest.number ||
       !memcmp(latest.hash, digest, sizeof(digest))) &&
      lists && sk_X509_CRL_push(lists, crl) &&
      verify_leaf(store, lists, local, &revoked);
  // A revoked local leaf must never authorize work. Check its direct
  // trust path separately before persisting the authenticated denial.
  if (valid || (revoked && verify_leaf(store, NULL, local, NULL))) {
    if (serial > latest.number) {
      latest.number = serial;
      memcpy(latest.hash, digest, sizeof(digest));
      checkpoint_advance(&latest);
    }
    for (unsigned i = 0; valid && i < count; ++i)
      valid = verify_leaf(store, lists, peers[i], NULL);
  }
  ASN1_INTEGER_free(number);
  sk_X509_CRL_free(lists);
  X509_CRL_free(crl);
  return valid;
}

static bool revocation_allowed(X509_STORE *store, X509 *local, X509 *peer) {
  return revocation_allowed_set(store, local, &peer, peer ? 1 : 0);
}

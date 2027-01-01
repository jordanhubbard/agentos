// SPDX-License-Identifier: BSD-2-Clause
#pragma once
// QEMU filter-dump, classic little-endian pcap. Reconstruct each frame
// independently of the gateway, including direction and unused bytes.
#ifdef CM5_AUTH
#include "test_link_auth.h"
#else
static void packet(FILE *f, const uint8_t *header, const void *body, size_t n) {
  uint32_t record[4];
  uint8_t frame[14 + sizeof(struct aos_link_request)];
  TEST(n <= sizeof(frame) - 14 && fread(record, sizeof(record), 1, f) == 1);
  TEST(record[2] == 14 + n && record[3] == 14 + n);
  TEST(fread(frame, 14 + n, 1, f) == 1 && !memcmp(frame, header, 14) &&
       !memcmp(frame + 14, body, n));
}

#endif
static void pair(FILE *f, const struct aos_link_request *req, unsigned status) {
  struct aos_link_response rep = {
      AOS_LINK_MAGIC, status, req->sequence, req->map, req->offset,
      req->count,     {0}};
  if (status == AOS_LINK_OK)
    for (unsigned i = 0; i < req->count; i++)
      rep.output[i] = reference[req->map][req->offset + i];
#ifdef CM5_AUTH
  // Only this negative case permits one precisely specified signed error.
  if (wrong && capture_slot == 2 && status == AOS_LINK_OK &&
      req->map == 5 && req->offset == 192 && req->count == AOS_LINK_WORDS)
    rep.output[AOS_LINK_WORDS - 1] ^= 1;
#endif
  packet(f, aos_to_board, req, sizeof(*req));
  packet(f, aos_from_nic, &rep, sizeof(rep));
#ifdef CM5_AUTH
  if (counter == 1)
    packet(f, aos_to_board, req, sizeof(*req));
  counter++;
#endif
}

static FILE *capture_stream(unsigned slot) {
  char name[64];
  snprintf(name, sizeof(name), "link-%u.pcap", slot);
  FILE *f = fopen(name, "rb");
  uint32_t hdr[6];
  TEST(f && fread(hdr, sizeof(hdr), 1, f) == 1 && hdr[0] == 0xa1b2c3d4 &&
       hdr[1] == 0x00040002 && hdr[5] == 1);
  return f;
}

static void pack_reference(struct aos_link_request *r) {
  const unsigned *v = reference[r->map - 1];
  for (unsigned k = 0; k < r->count; ++k) {
    unsigned j = r->offset + k;
    r->input[k] = v[j ? j - 1 : AOS_LINK_POINTS - 1] | v[j] << 8 |
                  v[(j + 1) % AOS_LINK_POINTS] << 16;
  }
}
static FILE *capture_prefix(unsigned slot) {
  FILE *f = capture_stream(slot);
  unsigned prior = prefix_for(slot);
  struct aos_link_request probe = {
      .magic = AOS_LINK_MAGIC, .map = prior == AOS_LINK_MAPS ? 1 : prior + 1, .count = 1};
#ifdef CM5_AUTH
#ifdef CM5_STENCIL_PROBE
  if (prior != AOS_LINK_MAPS) {
    probe.count = AOS_LINK_WORDS;
    pack_reference(&probe);
  }
#endif
  verify_challenges(f, slot, &probe);
#else
  uint8_t foreign[14];
  memcpy(foreign, aos_to_board, 14);
  foreign[11] ^= 1;
  packet(f, foreign, &probe, sizeof(probe));
  packet(f, aos_to_board, &probe, sizeof(probe) - 1);
#endif
  pair(f, &probe, AOS_LINK_REJECT);
  return f;
}

static FILE *capture_open(unsigned slot) {
  FILE *f = capture_prefix(slot);
  unsigned prior_maps = prefix_for(slot);
  struct aos_link_request probe = {
      .magic = AOS_LINK_MAGIC, .sequence = 1, .map = prior_maps + 1, .count = 1};
  if (prior_maps == AOS_LINK_MAPS)
    probe.map = 1;
  else if (prior_maps == AOS_LINK_MAPS - 1 && slot == 5)
    probe.map = probe.count = 0;
  else if (prior_maps) {
    unsigned wrong_map = slot % 2 ? prior_maps + 2 : prior_maps;
#ifdef CM5_STENCIL_PROBE
    probe.count = AOS_LINK_WORDS;
    if (wrong_map <= AOS_LINK_MAPS) probe.map = wrong_map;
    pack_reference(&probe);
#endif
    probe.map = wrong_map;
  }
#ifdef CM5_STENCIL_PROBE
  else {
    probe.offset = slot == 4 ? 1 : slot == 5 ? 2208 : 0;
    probe.count = slot == 3 || slot == 5 ? 95 : 96;
    pack_reference(&probe);
    if (slot == 0) probe.input[0] ^= 1;
    if (slot == 1) probe.input[48] ^= 256;
    if (slot == 2) probe.input[95] ^= 65536;
    if (slot == 5) probe.input[94] ^= 65536;
    struct aos_link_history h = {0};
    TEST(aos_link_admit(&h, &probe));
  }
#else
  else if (padding)
    probe.input[slot == 0 ? 1 : 96 - slot] = 1;
  else
    probe.offset = UINT32_MAX;
#endif
  pair(f, &probe, AOS_LINK_REJECT);
  return f;
}

static void capture_tile(FILE *f, unsigned seq, unsigned map, unsigned off,
                         unsigned n) {
  struct aos_link_request req = {AOS_LINK_MAGIC, seq, map, off, n, {0}};
  pack_reference(&req);
  pair(f, &req, AOS_LINK_OK);
  if (seq == 1) {
    pair(f, &req, AOS_LINK_REJECT);
#ifdef CM5_RANGE_PROBE
    if (padding)
      return;
    // Independently reconstruct the first tile and its fresh-sequence
    // overlap. The probe retains the first request's entire input.
    unsigned tile = pending_tile(capture_slot);
    if (tile == TILES)
      tile = capture_slot;
    TEST(map == prefix_for(capture_slot) + 1 && off == tile * AOS_LINK_WORDS &&
         n == (tile + 1 == TILES ? AOS_LINK_WORDS - 1 : AOS_LINK_WORDS));
    req.sequence = 2;
    if ((capture_slot & 1) ||
        (capture_slot && off + 2 * n - capture_slot > AOS_LINK_POINTS))
      req.offset = off - n + capture_slot;
    else if (capture_slot)
      req.offset = off + n - capture_slot;
    pair(f, &req, AOS_LINK_REJECT);
#endif
  }
}

static void capture_close(FILE *f, unsigned total, int dead) {
  struct aos_link_request end = {.magic = AOS_LINK_MAGIC,
                                 .sequence = total + 1};
  if (!dead) {
#ifdef CM5_RANGE_PROBE
    if (padding) {
      end.input[capture_slot] = UINT32_MAX;
      pair(f, &end, AOS_LINK_REJECT);
      end.input[capture_slot] = 0;
    }
#endif
#ifdef CM5_AUTH
    if (prefix_for(capture_slot) == AOS_LINK_MAPS) {
      pair(f, &end, AOS_LINK_REJECT);
      if (retire_parked()) {
        end.offset = AOS_LINK_RETIRE;
        if (!pinned_gateway) {
          end.input[capture_slot] = 1;
          pair(f, &end, AOS_LINK_REJECT);
          end.input[capture_slot] = 0;
        }
        if (!retire_withdraw || capture_slot != 0)
          pair(f, &end, AOS_LINK_RETIRED);
      }
    } else
#endif
      pair(f, &end, AOS_LINK_END);
  }
  TEST(fgetc(f) == EOF && feof(f) && !ferror(f));
  TEST(!fclose(f));
}

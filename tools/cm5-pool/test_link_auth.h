// SPDX-License-Identifier: BSD-2-Clause
#pragma once
static struct link_public peers;
static unsigned capture_slot, counter;
static struct aos_signed_request first;
static void check_boot_packet(const struct aos_signed_request *current) {
  struct aos_signed_request original;
  char path[64];
  snprintf(path, sizeof(path), "%sfirst-%u.bin", loss ? "../normal/" : "",
           capture_slot);
  FILE *file = fopen(path, "rb");
  TEST(file && fread(&original, sizeof(original), 1, file) == 1 &&
       !fclose(file));
  if (!loss) {
    TEST(!memcmp(&original, current, sizeof(original)));
    return;
  }
  snprintf(path, sizeof(path), "../normal/public-%u.bin", capture_slot);
  struct link_public old;
  file = fopen(path, "rb");
  TEST(file && fread(&old, sizeof(old), 1, file) == 1 && !fclose(file));
  TEST(memcmp(old.gateway, peers.gateway, 32) &&
       memcmp(old.board, peers.board, 32));
  TEST(!memcmp(&original, current, sizeof(original)));
  TEST(link_valid(old.gateway, current, sizeof(*current) - 64,
                  current->signature));
  TEST(!link_valid(peers.gateway, current, sizeof(*current) - 64,
                   current->signature));
}
static void signed_frame(FILE *f, const uint8_t *header, void *body, size_t n) {
  uint32_t record[4];
  uint8_t eth[14];
  TEST(fread(record, sizeof(record), 1, f) == 1 && record[2] == 14 + n &&
       record[3] == 14 + n);
  TEST(fread(eth, 14, 1, f) == 1 && !memcmp(eth, header, 14) &&
       fread(body, n, 1, f) == 1);
}
static void packet(FILE *f, const uint8_t *header, const void *body, size_t n) {
  if (n == sizeof(struct aos_link_request)) {
    struct aos_signed_request p;
    signed_frame(f, header, &p, sizeof(p));
    if (counter == 3) {
      check_boot_packet(&p);
      if (loss) {
        struct aos_signed_request old = p;
        signed_frame(f, header, &p, sizeof(p));
        TEST(!memcmp(&old, &p, sizeof(p) - 64));
      }
    }
    TEST(p.domain == AOS_SIGN_REQUEST && p.slot == capture_slot &&
         p.number == counter);
    TEST(!memcmp(&p.body, body, n) &&
         link_valid(peers.gateway, &p, sizeof(p) - 64, p.signature));
    if (counter == 1)
      TEST(!memcmp(&first, &p, sizeof(p)));
  } else {
    struct aos_signed_response p;
    signed_frame(f, header, &p, sizeof(p));
    TEST(n == sizeof(p.body) && p.domain == AOS_SIGN_RESPONSE &&
         p.slot == capture_slot && p.number == counter);
    TEST(!memcmp(&p.body, body, n) &&
         link_valid(peers.board, &p, sizeof(p) - 64, p.signature));
  }
}

static void verify_challenges(FILE *f, unsigned slot,
                              const struct aos_link_request *probe) {
  capture_slot = slot;
  counter = 1;
  char path[64];
  snprintf(path, sizeof(path), "public-%u.bin", slot);
  FILE *pub = fopen(path, "rb");
  TEST(pub && fread(&peers, sizeof(peers), 1, pub) == 1 && fgetc(pub) == EOF &&
       feof(pub));
  TEST(!fclose(pub) && memcmp(peers.gateway, peers.board, 32));
  struct aos_link_request admissible = *probe;
  admissible.sequence = 1;
  for (int i = 3; i <= 6; i++) {
    struct aos_signed_request p;
    signed_frame(f, aos_to_board, &p, sizeof(p));
    TEST(p.domain == (i == 6 ? AOS_SIGN_RESPONSE : AOS_SIGN_REQUEST) &&
         p.slot == (i == 5 ? (slot + 1) % 6 : slot) && p.number == 1);
    TEST(link_valid(peers.gateway, &p, sizeof(p) - 64, p.signature) ==
         (i >= 5));
    if (i == 4) {
      p.body.input[0] ^= 1;
      TEST(link_valid(peers.gateway, &p, sizeof(p) - 64, p.signature));
    }
    TEST(!memcmp(&p.body, &admissible, sizeof(admissible)));
  }
  uint8_t foreign[14];
  memcpy(foreign, aos_to_board, 14);
  foreign[11] ^= 1;
  struct aos_signed_request p;
  signed_frame(f, foreign, &p, sizeof(p));
  first = p;
  signed_frame(f, aos_to_board, &p, sizeof(p) - 1);
  TEST(!memcmp(&first, &p, sizeof(p) - 1));
}

// SPDX-License-Identifier: BSD-2-Clause
// Compare both public keys from each acknowledged UART delivery, across
// roles and slots as well as across the aborted and replacement cohorts.
#include <stdint.h>
#include <stdio.h>
#include <string.h>

int main(int argc, char **argv) {
  if (argc != 3) return 2;
  uint8_t keys[16][32];
  unsigned count = 0;
  for (int run = 1; run <= 2; ++run) {
    for (unsigned slot = 0; slot < (run == 1 ? 2u : 6u); ++slot) {
      char path[4096];
      int n = snprintf(path, sizeof(path), "%s/public-%u.bin", argv[run], slot);
      if (n < 0 || (size_t)n >= sizeof(path)) return 2;
      FILE *f = fopen(path, "rb");
      if (!f) return 2;
      for (unsigned role = 0; role < 2; ++role) {
        if (fread(keys[count], 1, 32, f) != 32) return 2;
        for (unsigned j = 0; j < count; ++j) {
          if (!memcmp(keys[j], keys[count], 32)) {
            fprintf(stderr, "duplicate public key at run %d slot %u role %u\n",
                    run, slot, role);
            return 1;
          }
        }
        ++count;
      }
      if (fgetc(f) != EOF || !feof(f) || ferror(f) || fclose(f)) return 2;
    }
  }
  printf("{\"distinct_public_keys\":%u}\n", count);
  return 0;
}

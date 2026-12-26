// SPDX-License-Identifier: BSD-2-Clause
#include <assert.h>
#include <stdio.h>
#include <string.h>
#define AGENTOS_TEST_HOST 1
#include "services/serial-mux/serial_pd.c"

int main(void)
{
    serial_pd_test_init();
    unsigned cases = 0;
    for (unsigned pattern = 0; pattern < 256; ++pattern) {
        for (unsigned i = 0; i < SERIAL_MAX_CLIENTS; ++i) {
            uint32_t seed = pattern * UINT32_C(0x01010101) + i;
            clients[i] = (serial_client_t){
                .owner = i ? SERIAL_TRANSFER_BADGE(i) : 0, .open = pattern & 1u,
                .baud = seed, .tx_count = ~seed, .rx_count = seed ^ 0x55aa55aa,
                .err_flags = seed * 19u
            };
        }
        serial_client_t snapshot[SERIAL_MAX_CLIENTS];
        memcpy(snapshot, clients, sizeof(clients));
        for (unsigned s = 0; s <= SERIAL_MAX_CLIENTS+1; ++s) {
            unsigned slot = s > SERIAL_MAX_CLIENTS ? UINT32_MAX : s;
            for (unsigned b = 0; b <= SERIAL_MAX_CLIENTS; ++b) {
                sel4_badge_t badge = b ? SERIAL_TRANSFER_BADGE(b) : 0;
                sel4_msg_t req, rep;
                memset(&req, 0x55, sizeof(req));
                req.opcode = MSG_SERIAL_STATUS;
                req.length = 4;
                data_wr32(req.data, 0, slot);
                serial_pd_dispatch_one(badge, &req, &rep);
                uint64_t words[8];
                memset(words, 0xa5, sizeof(words));
                serial_status_frame(badge, slot, words);
                assert(words[0] == rep.opcode && words[1] == rep.length);
                assert(words[1] == ((s == b && s < SERIAL_MAX_CLIENTS && (pattern&1)) ? 20 : 4));
                for (unsigned n = 0; n < sizeof(rep.data); ++n)
                    assert((uint8_t)(words[2+n/8] >> (8*(n%8))) == rep.data[n]);
                ++cases;
            }
        }
        assert(!memcmp(snapshot, clients, sizeof(clients)));
    }
    assert(cases == 23040);
    printf("PASS: %u complete PL011 status frames and unchanged client tables\n", cases);
}

#pragma once
/* Generic PC99 diagnostic. No capability transfer or variable-length data.
 * The revocation variant blocks on the first report until slot deletion. */
#define PC99_CLIENT_INDEX 5u
#define PC99_REPORT_SLOT 48u
#define PC99_REPORT_BADGE 0x5043u
#define PC99_REPORT_LABEL 0x43u
#define PC99_ROUNDS 32u
#define PC99_RETRY_LABEL 0x44u
#define PC99_FAULT_BADGE 0x5044u
#define PC99_FAULT_ADDRESS 0x4000000000ull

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

/* Only the seven-domain probe uses this separate endpoint and RAM page.
 * Ready Call (0 words) -> reply (1 challenge) -> progress Call (challenge, count)
 * -> reply (fresh challenge) -> done Send
 * (challenge, count). Neither direction accepts transferred caps. */
#define PC99_SURVIVOR_INDEX 6u
#define PC99_SURVIVOR_BADGE 0x5045u
#define PC99_READY_LABEL 0x45u
#define PC99_DONE_LABEL 0x46u
#define PC99_PROGRESS_LABEL 0x47u
#define PC99_BUDGET_US 1000u
#define PC99_PERIOD_US 100000u
#define PC99_PAGE_WORDS 512u
#define PC99_TICK_LIMIT (1ull << 32)
#define PC99_SENTINEL(i) (0x41534f5355525600ull ^ (i))
#ifdef AGENTOS_PC99_SURVIVE
#define PC99_DOMAIN_COUNT (PC99_SURVIVOR_INDEX + 1u)
#else
#define PC99_DOMAIN_COUNT (PC99_CLIENT_INDEX + 1u)
#endif

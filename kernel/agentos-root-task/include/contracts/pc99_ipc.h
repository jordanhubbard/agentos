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

#ifdef AGENTOS_PC99_RECYCLE
/* The surviving client calls the revoked alias at 49 before each batch.
 * Root replies to READY and each intermediate PROGRESS with a fresh tick.
 * Final DONE is a Send. Each fresh reporter receives a separate badge. */
#define PC99_GENERATIONS 3u
#define PC99_STALE_SLOT 49u
#define PC99_DIRTY_ADDRESS 0x4100000000ull
#define PC99_GENERATION_BADGE(g) (0x6000u + (g))
#define PC99_STALE_BADGE 0x6100u
#endif
#ifdef AGENTOS_PC99_RECYCLE
/* After DONE the survivor sends the address of the IN instruction,
 * then reads the emulated COM1 scratch register. No I/O authority. */
#define PC99_IO_LABEL 0x48u
#define PC99_SCRATCH_PORT 0x3ffu
#endif

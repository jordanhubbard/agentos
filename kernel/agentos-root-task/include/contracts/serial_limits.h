#pragma once

#define SERIAL_MAX_WRITE_BYTES 256u
/* One complete tagged line, including newline, from the root-designated
 * collector. A second RPC would let another writer split the line. */
#define SERIAL_COLLECTOR_WRITE_BYTES 319u

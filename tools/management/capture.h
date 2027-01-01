// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include <inttypes.h>

enum { SEGMENT = 1 << 20 };
#define CAPTURE_PREFIX "{\"rotations\":"
#define CAPTURE_FORMAT CAPTURE_PREFIX "%" PRIu64 ",\"target_start\":%" PRIu64 \
                       ",\"discarded_bytes\":%" PRIu64 "}"
#ifdef AOS_USB_CONSOLE
// USB readers and collectors enter the same private directory before I/O.
#include <string.h>
#define CAPTURE_PATH(name) name
#define USB_SESSION "console.id"
#define USB_SERIAL "console.serial"
static inline int usb_serial_valid(const char *s) {
    return *s && strlen(s) <= 64 &&
        strspn(s, "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_-") == strlen(s);
}
static inline const char *usb_directory(const char *slot) {
    if (!strcmp(slot, "0")) return "/run/usb0";
    if (!strcmp(slot, "1")) return "/run/usb1";
    return NULL;
}
#else
#define CAPTURE_PATH(name) "/run/" name
#endif
#define CAPTURE_SOCKET CAPTURE_PATH("collector.sock")

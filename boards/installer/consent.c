// SPDX-License-Identifier: BSD-2-Clause
// Opt-in PC diagnostic only. Firmware and its console are trusted.
// A local boot gesture is neither operator authentication nor a lease.
#include <efi.h>

extern UINT8 payload[], payload_end[];

static BOOLEAN consent(EFI_SYSTEM_TABLE *st)
{
    EFI_BOOT_SERVICES *bs = st->BootServices;
    EFI_SIMPLE_TEXT_IN_PROTOCOL *in = st->ConIn;
    if (!in || !in->WaitForKey || !st->ConOut ||
        st->ConOut->EnableCursor(st->ConOut, FALSE) != EFI_SUCCESS ||
        st->ConOut->ClearScreen(st->ConOut) != EFI_SUCCESS ||
        in->Reset(in, FALSE) != EFI_SUCCESS)
        return FALSE;

    EFI_EVENT events[2] = { NULL, in->WaitForKey };
    if (bs->CreateEvent(EVT_TIMER, TPL_APPLICATION, NULL, NULL, &events[0]) != EFI_SUCCESS)
        return FALSE;
    BOOLEAN accepted = FALSE;
    if (bs->SetTimer(events[0], TimerRelative, 12 * 10000000ULL) != EFI_SUCCESS ||
        st->ConOut->OutputString(st->ConOut, L"agentOS PC diagnostic armed 12s  F10 F6\r\n") != EFI_SUCCESS)
        goto finish;

    // Timer first in WaitForEvent. Recheck after each successful read,
    // including the last, so no queued input renews the shared deadline.
    const UINT16 keys[] = { SCAN_F10, SCAN_F6 };
    for (unsigned i = 0; i < 2; ++i) {
        UINTN index;
        EFI_INPUT_KEY key;
        if (bs->WaitForEvent(2, events, &index) != EFI_SUCCESS || index != 1 ||
            in->ReadKeyStroke(in, &key) != EFI_SUCCESS ||
            key.UnicodeChar || key.ScanCode != keys[i] ||
            bs->CheckEvent(events[0]) != EFI_NOT_READY)
            goto finish;
    }
    accepted = TRUE;
finish:
    return bs->CloseEvent(events[0]) == EFI_SUCCESS && accepted;
}

EFI_STATUS EFIAPI efi_main(EFI_HANDLE image, EFI_SYSTEM_TABLE *st)
{
    EFI_BOOT_SERVICES *bs = st->BootServices;
    CHAR16 *status = L"agentOS PC diagnostic refused\r\n";
    if (consent(st)) {
        status = L"agentOS PC diagnostic handoff failed\r\n";
        EFI_HANDLE child;
        if (bs->LoadImage(FALSE, image, NULL, payload,
                          (UINTN)payload_end - (UINTN)payload, &child) == EFI_SUCCESS)
            bs->StartImage(child, NULL, NULL);
    }
    if (st->ConOut) {
        st->ConOut->OutputString(st->ConOut, status);
        bs->Stall(2000000);
    }
    // Never fall through to another boot option on refusal or failed handoff.
    st->RuntimeServices->ResetSystem(EfiResetShutdown, EFI_ABORTED, 0, NULL);
    for (;;) __asm__ volatile ("pause");
}

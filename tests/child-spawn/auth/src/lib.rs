// SPDX-License-Identifier: BSD-2-Clause
#![cfg_attr(target_os = "none", no_std)]
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

#[cfg(target_os = "none")]
#[panic_handler]
fn halt(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}

/// # Safety
/// Parent supplies disjoint fixed-size key and output buffers and a
/// readable private copy of the complete response prefix.
#[no_mangle]
pub unsafe extern "C" fn tile_sign(seed: &[u8; 32], p: *const u8, n: usize, out: &mut [u8; 64]) {
    let message = unsafe { core::slice::from_raw_parts(p, n) };
    *out = SigningKey::from_bytes(seed).sign(message).to_bytes();
}

/// # Safety
/// All pointers are to live immutable parent-owned memory, never RX queues.
/// The prefix spans n bytes and excludes the trailing signature.
#[no_mangle]
pub unsafe extern "C" fn tile_verify(
    key: &[u8; 32],
    p: *const u8,
    n: usize,
    sig: &[u8; 64],
) -> i32 {
    let Ok(peer) = VerifyingKey::from_bytes(key) else {
        return 0;
    };
    let message = unsafe { core::slice::from_raw_parts(p, n) };
    peer.verify_strict(message, &Signature::from_bytes(sig))
        .is_ok() as i32
}

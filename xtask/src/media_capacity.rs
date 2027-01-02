// SPDX-License-Identifier: BSD-2-Clause

pub const PC99_MIN: u64 = 66 << 20;
pub const PI5B_MIN: u64 = 96 << 20;
pub const SETUP_MIN: u64 = 128 << 20;

/// Numeric disk envelope shared by provisioning, fitting and transfer.
/// The caller chooses the minimum for its board or setup layout.
pub fn valid_capacity(bytes: u64, minimum: u64) -> bool {
    (minimum..=128u64 << 30).contains(&bytes) && bytes.is_multiple_of(512)
}

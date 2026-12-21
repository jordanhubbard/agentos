# Acceptance for scoped etcd authority

Use the real three-member mTLS lab and two independent client identities.
Require own-workload reads and proposal writes, denial of cross-workload
reads and mutations, administrative operations, direct changes to the
decision, and out-of-scope transaction comparisons. Only a conditional
broker transaction can promote a current proposal. Reject replay and stale
epoch. Revoke one role while a watch is open. Record what the existing
watch receives and require fresh requests denied. Rotate the workload
prefix before exposing new data. Restart members from their original data
and verify both revocation and unaffected access. Reject the peer identity
at the client listener. Preserve unexpected results as failures or explicit
limitations and make no claim about the earlier full-authority QEMU lab.

On detecting a watch that still receives updates, fence the writer as
well as the reader. Test separate old and new publisher certificates.
Deny old publisher writes in both epochs, deny new publisher writes to
the retired prefix and verify the new reader receives the new value.
Recheck after member restart. A laboratory root canary on the retired key
is the sole intentional exception to the publishing freeze.

In each six-case QEMU custody run, authorize the original controller
for the lab instance, remove its write role before granting a separate
instance-specific recovery principal and deny stale controller writes.
Deny recovery writes to the inventory and target fence, access to a
foreign audit path and user administration. Run the actual conditional
takeover, cold validation and release under the restricted certificate.
Remove this role on completion and verify fresh access fails.

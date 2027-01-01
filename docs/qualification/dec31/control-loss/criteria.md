# Interrupted control exchange · #468

After the normal restart checks, stop only the owned Arm QEMU child.
Require the SSH helper to time out on STATUS 14. Resume the child.
A second read-only STATUS 14 in the disposable lab must fail locally
with an uncertainty warning. Show the delayed valid reply on the wire.
Require normal management, installed-image and host regressions.
Exercise truncated and malformed responses, pre-dispatch failures and
clean exchanges separately. No auto-retry or operator reset command.

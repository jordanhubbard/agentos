# PC99 one-shot admission · #468

Keep the stock survivor profile unchanged. Opt in to a separate PC99
QEMU diagnostic build. Use the root's existing COM1 capability. Admit
only the fixed signed pair, after five foundation starts and before
either worker starts. Require one complete command matching this boot's
challenge within the tick budget. Reject timeout, partial, mismatched
challenge and wrong opcode. Confirm no worker starts or survivor success
on refusal. Require the original full survivor checks after grant and
no second grant on repeated input. Run stock before and after, test-host
and gate. No physical or adversarial authentication claim.

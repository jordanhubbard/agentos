# Acceptance for generation-scoped notifications

Use a fresh three-member etcd quorum and a separate Linux broker with
mutual TLS. Give subscribers and publishers no store credentials.
Authenticate both ends. Require a permitted delivery, reject unknown
certificates, malformed frames, wrong roles and future cursors. Bound
unacknowledged work and require a precise gap on reconnect. Kill the
broker between durable publication and delivery, reconnect and require
the missing sequence, replay refusal and no authority resurrection.
Race publication with a generation change. Confirm exactly one order
in quorum, no new-generation event on the old stream and no old-reader
resume. Allow an already queued old event to arrive. Confirm fresh
delivery to the replacement and stale publisher denial after restart.
Audit sequences and decisions without logging payloads. Exercise
quorum loss and fail closed on an uncertain decision. Preserve the
direct etcd watch experiment as a regression.

## Live custody integration

With a real two-slot and three-slot Buildroot recovery, expose only
instance and lifecycle state from the outer controller. Test a generation
change and broker loss in both inventories. Enqueue without waiting for
the subscriber. Require the old stream closed, the replacement stream
correlated with verified release and no broker credentials for the
placement store. When the observer is killed require a witnessed outage
before recovery rotation, explicit lost notices and the same guest,
fencing, audit and release checks. Do not use the notice as authority.

## Broker replacement

Run two broker processes with separate store identities. Hold the first
after a durable rotation and before its reply. The standby must stay
unbound through quorum loss and until an independent parent reaps the
old process, removes write authority and advances the epoch against the
confirmed cut. Reject an old epoch with a current head, delayed writes,
stale acknowledgements and rotation replay. Verify the new reader's
gap and next event against the durable audit. This tests local fencing.

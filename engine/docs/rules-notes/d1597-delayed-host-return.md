# D-1597 Return a dead attachment host at the next end step

CR effective 2026-11-06. See [delayed death returns](d859-delayed-counter-return.md).

CR 603.6c, 603.10a, 700.4. Check the attachment immediately before the
host dies. The trigger can resolve even if the attachment has left or
attached to a different creature (CR 113.7a).

CR 400.7, 603.7c. The delayed ability remembers the new graveyard object
of the host that died. It cannot find another card or a new object from a
later visit to the same graveyard. The return is under the owner’s control.
A creature exiled instead of dying never produces the death trigger.

Restrict `RememberObjects$ TriggeredCard` here to a host death and the
unconditional end-step return. The existing event and delayed trigger
supply both object and timing.

Tests in `crates/harness/tests/forge_delayed_host_return.rs`.

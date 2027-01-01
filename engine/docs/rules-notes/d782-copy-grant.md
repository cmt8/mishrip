# D-782 — Temporary keyword grants on token copies

[CR 514.2, 611.2a,c, 613.1f, 707.2](d426-token-keyword-grants.md)
and [CR 603.7c, 707.9](d737-copy-group.md).

* When copying a permanent, exceptions to the copy are copiable.
  A keyword granted to the resulting token until end of turn is
  a separate effect lasting through cleanup of the current turn.
  Any extra tokens created by replacements share this grant.
* A delayed action at the beginning of the next end step uses its
  own timing. A token created during an end step may outlast the
  grant. A later copy of that token gets neither the grant nor the
  delayed action.
* TokenEffectBase.addPumpUntil in Forge depends on PumpDuration.
  For the unambiguous single copy spell with a separate temporary
  haste sentence, use the duration specified by Oracle even when
  the script omits PumpDuration. Reject unknown durations.

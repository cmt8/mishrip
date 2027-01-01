# D-129 — the enchanted or equipped permanent at resolution

The existing **November 6, 2026** Comprehensive Rules extracts cover the rules used
here. See [301.5f, 303.4f, 303.4m, 113.7a and 608.2h](d114-attach.md),
[602.2a–b and 601.2h](601-casting-602-activating-605-mana.md),
[400.7](614.12a-607.2d-chosen-type-color.md),
[608.2b](608-resolution.md), [603.10a](d100-this-turn.md),
[707.2](707-copies.md), [701.19a](701-regenerate.md) and [702.26b, 702.26g](d108-phasing.md).

- An ability referring to the enchanted or equipped permanent asks what its
  source is attached to when the instruction resolves. The host is not a target.
  If the attachment moved, use its current host. If it remains in play unattached,
  there is no host.
- An ability on the stack exists independently of its source. The ability is there
  before its activation cost is paid. An Aura sacrificed to pay for that very
  ability, or removed in response, supplies its last known attachment. The same
  rule covers a triggered ability still waiting to go onto the stack. An Aura
  returning as a new object cannot redirect an old ability.
- The host itself must still be the same permanent. An ability can't modify
  a former host that left and returned as a new object, or a phased-out permanent.
  Other independent instructions still happen.

[Forge's Defined forms](../forge/script-format.md) distinguish `Enchanted` and
`Equipped` from both the attachment itself and a targeted card. The permanent's
attachment is saved with its characteristics for last known information, like
its counters (D-105). It isn't a copiable value. Invented examples are in
`crates/harness/tests/forge_host.rs`.

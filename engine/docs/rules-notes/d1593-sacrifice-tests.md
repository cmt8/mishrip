# D-1593 Checking a sacrificed permanent’s characteristics

CR effective 2026-11-06. See [sacrifice amounts](d164-sacrifice-amounts.md)
for CR 601.2h, 602.2b, 608.2h and 707.10. These conditions count matching
permanents in that same payment. A returning permanent is a new object (CR
400.7). A copy uses the original choices, including its additional costs.
An unmet condition skips only the instruction it governs. Targets must still
be chosen and legal for a targeted ability to resolve (CR 601.2c, 608.2b).

Use final colors and types, including changeling for creature types. A
legendary creature must be both legendary and a creature. An outlaw has
one of the five outlaw subtypes. For modification (CR 700.9), include
any Equipment, an Aura controlled by the permanent’s controller or at least
one counter. Keep all of these facts as of payment.

Accept only a positive existence check on a supported property of
`ConditionDefined$ Sacrificed`. Require the validated, unambiguous cost
of this spell or activation. The separate resolution-time optional
sacrifice in [D-1592](d1592-sacrifice-payment-draw.md) stays explicit.
If a cost label instead offers two sacrifices, a single Forge predicate
cannot distinguish which cost the player chose (CR 601.2b). Reject such
a payment even if the creature could qualify for both descriptions.

Tests in `crates/harness/tests/forge_paid_sacrifice_filters.rs`.

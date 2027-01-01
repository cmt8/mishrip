# D-272 — Attacking as though a creature lacked defender

Comprehensive Rules effective November 6, 2026. See the extracts in
[defender](702-evasion-protection-keywords-701-actions.md),
[as though and prohibitions](d109-cast-and-activation-rules.md),
[declarations](508.1-509.1-declarations.md) and
[defending players](d270-attack-destinations.md). Tests in
`crates/harness/tests/forge_attack_defender.rs`.

- CR 702.3b, 609.4. The permission changes how the declaration treats
  defender. The keyword remains a characteristic throughout. Checks
  for creatures with defender can still find the creature, and its
  other restrictions are unchanged.
- CR 101.2, 508.1a–d. Summoning sickness, being tapped, a separate
  prohibition on attacking and restrictions on destinations still
  apply. A creature given permission must satisfy attack requirements
  just like any other eligible attacker.
- CR 613.11, 611.2c, 400.7. Apply permissions after evaluating the
  battlefield. A temporary rule can apply to a creature selected as
  the effect resolves. Keep its identity separate from the source.
  A card leaving and reentering is a different object. A temporary
  effect ends at its stated duration even if defender is unchanged.

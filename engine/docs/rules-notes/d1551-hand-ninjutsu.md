# D-1551 Ninjutsu granted to cards and activation triggers

See [ninjutsu](d245-ninjutsu.md) and [the Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- CR 109.4, 113.6, 611.3a, 613.1f. A permanent's continuous effect
  reaches creature cards in its controller's hand. Cards gained or lost
  by that hand change the set. Each printed ability and grant is separate.
- CR 702.49a–d, 602.2, 113.7a. Activate only when an unblocked attacker
  can be returned. Reveal the hand card at announcement. Once the ability
  is on the stack, loss of the grant does not remove it.
- CR 602.2b, 601.2i, 603.2, 707.10. Check watchers after all costs.
  A watcher that left as payment misses the activation. Commander
  ninjutsu qualifies, copies do not. A once-per-turn limit belongs to
  the source and trigger, regardless of the recipient card.
- Accept a fixed price on an unconditional hand grant to creature cards
  owned by the controller. Require a matching printed price. Other zones,
  recipients and payment shapes stay blocked.

Tests in `crates/harness/tests/forge_ninjutsu_grants.rs`.

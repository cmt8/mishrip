# Damage prevention and simultaneous damage (D-121)

Rule extracts already recorded for the 2026-11-06 edition

- [614–616](614-616-replacement-prevention.md), especially 614.5, 614.7a, 615.1,
  615.6–7 and 616.1, 616.1e–f. The key sentence of 615.7 is “If damage would be dealt
  to the shielded permanent or player by two or more applicable sources at the same
  time, the player or the controller of the permanent chooses which damage the shield
  prevents.”
- [608.2b and 608.2h](608-resolution.md) cover target legality and amounts at resolution. [400.7, 514.2 and 611.2a–c](611.2-lasting-effects-615-prevention.md)
  cover changes of zone, cleanup and effects modifying game rules.
- [510.2, 120.9 and 603.2c](603-triggered-abilities.md) cover simultaneous damage
  and triggering. [120.4b–c](d096-player-counters.md) apply prevention before
  processing damage into its results.
- [Combat keywords](506-511-combat-keywords.md) cover deathtouch,
  double strike and lifelink. [Resolution counts](d105-resolved-this-turn.md)
  cover the conditional damage chain.

## Consequences

- A “next N” shield spends only damage it actually prevents, across as many events
  as necessary. A shield on a permanent cannot follow a zone change. The amount is
  determined when the instruction resolves. A target must still be legal. A defined
  recipient does not require targeting.
- On simultaneous damage to one recipient, the affected player or permanent's
  controller can apply another replacement or prevention to a source first, including
  a source later in the batch. Once a shield is chosen, allocate as much as possible
  across the remaining damage, with each share capped by its source's damage. If
  all of it fits there is only one allocation. Recheck the remaining events after
  each change. Keep all results in a single batch, including damage to other
  recipients.
- All combat damage this turn includes later arrivals and subsequent damage steps.
  It excludes noncombat damage. Like unused finite shields it expires at cleanup.
- Damage to matching permanents and players in one instruction is one batch. An
  ability that triggers once for that event sees it once, after prevention.

## Tests in `crates/harness/tests/forge_damage.rs`

| Rule | Test |
|---|---|
| 615.7, 514.2 | `finite_prevention_is_spent_point_by_point` |
| 608.2b, 400.7 | `protection_does_not_follow_a_zone_change` |
| 608.2h, 615.7 | `counted_shields_and_defined_recipients` |
| 510.2, 615.7, 702.15b | `the_player_allocates_prevention_among_simultaneous_sources` |
| 510.2, 615.7, 702.2b | `the_permanents_controller_chooses_which_blocker_to_prevent` |
| 616.1e–f | `other_prevention_on_a_later_source_can_go_first` |
| 611.2c, 615.1, 514.2 | `fog_lasts_for_the_turn_and_only_prevents_combat_damage` |
| 120.9, 603.2c, 615.6 | `damage_to_permanents_and_players_is_one_event` |
| 608.2 | `only_the_selected_link_of_a_resolution_count_chain_happens` |
| 608.2b, 615.7 | `independent_shields_are_not_a_divided_amount` |
| Unsupported forms | `unimplemented_damage_forms_still_name_their_blocker` |

# Counters on players: poison, energy, experience (D-096)

Comprehensive Rules effective 2026-11-06 (`docs/rules/MagicCompRules.txt`), quoted.

## Counters

> **122.1.** A counter is a marker placed on an object or player that modifies its
> characteristics and/or interacts with a rule, ability, or effect. Counters are not objects
> and have no characteristics. Notably, a counter is not a token, and a token is not a
> counter. Counters with the same name or description are interchangeable.
>
> **122.1f** If a player has ten or more poison counters, that player loses the game as a
> state-based action. See rule 704. A player is “poisoned” if they have one or more poison
> counters. (See rule 810 for additional rules for Two-Headed Giant games.)
>
> **122.1i** One or more rad counters on a player cause a triggered ability to trigger at
> the beginning of that player’s precombat main phase. See rule 729, “Rad Counters.”

This edition has no sub-rule for energy or experience counters: they do nothing by
themselves, only what refers to them (as `CounterKind::Named` on permanents, D-084).

> **107.14.** The energy symbol is {E}. It represents one energy counter. To pay {E}, a
> player removes one energy counter from themselves.
>
> **107.17.** The ticket symbol is {TK}. It represents one ticket counter.
> **107.17a** A ticket symbol with a number inside it represents a ticket cost. To pay that
> cost, a player removes that many ticket counters from themselves.

## Losing to poison

> **104.3d** If a player has ten or more poison counters, that player loses the game the next
> time a player would receive priority. (This is a state-based action. See rule 704.)
>
> **704.5c** If a player has ten or more poison counters, that player loses the game. Ignore
> this rule in Two-Headed Giant games; see rule 704.6b instead.

Commander (903) says nothing about poison: no 903 rule names poison counters, so the number
stays ten (the only variant that changes poison is Two-Headed Giant, 704.6b / 810, and
Archenemy 904.13c, which keeps ten per player).

> **800.4.** Unlike two-player games, multiplayer games can continue after one or more
> players have left the game.

## What damage does

> **120.3a** Damage dealt to a player by a source without infect causes that player to lose
> that much life.
>
> **120.3b** Damage dealt to a player by a source with infect causes that source’s controller
> to give the player that many poison counters.
>
> **120.3c** Damage dealt to a planeswalker causes that many loyalty counters to be removed
> from that planeswalker.
>
> **120.3d** Damage dealt to a creature by a source with wither and/or infect causes that
> source’s controller to put that many -1/-1 counters on that creature.
>
> **120.3e** Damage dealt to a creature by a source with neither wither nor infect causes
> that much damage to be marked on that creature.
>
> **120.3f** Damage dealt by a source with lifelink causes that source’s controller to gain
> that much life, in addition to the damage’s other results.
>
> **120.3g** Combat damage dealt to a player by a creature with toxic causes that creature’s
> controller to give the player a number of poison counters equal to that creature’s total
> toxic value, in addition to the damage’s other results. See rule 702.164, “Toxic.”
>
> **120.4b** Second, damage is dealt, as modified by replacement and prevention effects that
> interact with damage. … **120.4c** Third, damage that’s been dealt is processed into its
> results, as modified by replacement effects that interact with those results (such as life
> loss or counters).

## Keywords

> **702.90b** Damage dealt to a player by a source with infect doesn’t cause that player to
> lose life. Rather, it causes that source’s controller to give the player that many poison
> counters. See rule 120.3.
>
> **702.90c** Damage dealt to a creature by a source with infect isn’t marked on that
> creature. Rather, it causes that source’s controller to put that many -1/-1 counters on
> that creature. See rule 120.3.
>
> **702.90d** If an object is no longer in the zone it’s expected to be in as an effect
> causes it to deal damage, its last known information is used to determine whether it had
> infect. **702.90e** The infect rules function no matter what zone an object with infect
> deals damage from. **702.90f** Multiple instances of infect on the same object are
> redundant.
>
> **702.80a** Wither is a static ability. Damage dealt to a creature by a source with wither
> isn’t marked on that creature. Rather, it causes that source’s controller to put that many
> -1/-1 counters on that creature. See rule 120.3. (702.80b–d: as 702.90d–f.)
>
> **702.164a** Toxic is a static ability. It is written “toxic N,” where N is a number.
> **702.164b** … A creature’s total toxic value is the sum of all N values of toxic
> abilities that creature has. Example: If a creature with toxic 2 gains toxic 1 due to
> another effect, its total toxic value is 3. **702.164c** Combat damage dealt to a player
> by a creature with toxic causes that creature’s controller to give the player a number of
> poison counters equal to that creature’s total toxic value, in addition to the damage’s
> other results.
>
> **702.70a** Poisonous is a triggered ability. “Poisonous N” means “Whenever this creature
> deals combat damage to a player, that player gets N poison counters.” **702.70b** If a
> creature has multiple instances of poisonous, each triggers separately.
>
> **702.2b** A creature with toughness greater than 0 that’s been dealt damage by a source
> with deathtouch since the last time state-based actions were checked is destroyed as a
> state-based action.

## Proliferate

> **701.34a** To proliferate means to choose any number of permanents and/or players that
> have a counter, then give each one additional counter of each kind that permanent or
> player already has.

## What follows for the engine

- A player's counters are `PlayerState::counters` (`CounterKind` → number, the one
  representation of D-084). They are put through `Proposed::PlayerCounters` (replaceable:
  "if you would get one or more {E}", CR 614.1a) and removed by paying a cost (107.14).
- Damage is dealt first (120.4b: prevention and damage replacement act on it, the
  `DamageDealt` event says it was dealt); its results follow as their own replaceable
  events (120.4c): poison counters for infect to a player, −1/−1 counters for infect or
  wither to a creature, poison counters for toxic combat damage to a player, life gain for
  lifelink. Infect damage to a player is no life loss ("lose life" triggers don't see it);
  infect to a planeswalker removes loyalty as any damage (120.3c); deathtouch still makes
  the creature dealt damage destroyed (702.2b) — it was dealt damage even though none was
  marked.
- 704.5c: ten or more poison counters, `LossReason::Poison`; in a multiplayer game the rest
  play on (800.4).

## Tests (crates/harness/tests/forge_player_counters.rs)

| Test | Rule |
|---|---|
| `cr_704_5c_ten_poison_counters_lose_and_nine_dont` | 704.5c, 122.1f, 104.3d |
| `cr_702_90b_infect_to_a_player_gives_poison_not_life_loss` | 120.3a–b, 702.90b, 120.4b |
| `cr_702_90c_infect_and_wither_to_a_creature_give_minus_one_counters` | 120.3d, 702.90c, 702.80a, 704.5f |
| `cr_120_3c_d_infect_to_a_creature_planeswalker` | 120.3, 120.3c–e |
| `defending_player_gets_a_poison_counter` | 508.5 |
| `cr_120_3f_infect_with_lifelink` | 120.3f |
| `cr_615_prevented_infect_damage_gives_nothing` | 615.1, 120.4b–c |
| `cr_702_164_toxic_adds_poison_to_combat_damage_to_a_player` | 702.164b–c, 120.3g |
| `cr_702_70_poisonous` | 702.70a |
| `cr_614_1a_doubling_counters_on_players` | 614.1a, 122.1 |
| `cr_701_34a_proliferate_players` | 701.34a |
| `cr_107_14_energy_gained_and_paid` | 107.14, 118.3 |
| `cr_107_14_a_trigger_that_may_pay_energy` | 107.14, 603.5, 118.3 |
| `cr_122_1_counting_counters_on_players` | 122.1 |
| `cr_800_4_a_four_player_game_goes_on_after_a_poison_loss` | 800.4, 104.3d |
| `what_stays_blocked` | (invariant 15) |
| `the_heuristic_agent_blocks_lethal_poison` | 704.5c, 702.90b |

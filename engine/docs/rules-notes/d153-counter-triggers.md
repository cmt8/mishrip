# D-153 — Counters being put on permanents or players

CR effective November 6, 2026. Rules from [counters](122-counters.md),
[damage and counters](d096-player-counters.md), [doubling](d105-double.md),
[proliferate](d075-commander-staples.md), [triggers](603-triggered-abilities.md),
[zone changes](400-hidden-information.md), [copies](707-copies.md) and
[phasing](d108-phasing.md). See also the [March of the Machine release
notes, Botanical Brawler](https://magic.wizards.com/en/news/feature/march-of-the-machine-release-notes).
Tests in `crates/harness/tests/forge_counter_events.rs`.

> 122.1. A counter is a marker placed on an object or player that modifies its characteristics and/or interacts with a rule, ability, or effect. […]

> 122.6. Some spells and abilities refer to counters being put on an object. This refers to putting counters on that object while it’s on the battlefield and also to an object that’s given counters as it enters the battlefield.

> 122.6a If an object enters the battlefield with counters on it, the effect causing the object to be given counters may specify which player puts those counters on it. If the effect doesn’t specify a player, the object’s controller puts those counters on it.

> 120.3d Damage dealt to a creature by a source with wither and/or infect causes that source’s controller to put that many -1/-1 counters on that creature.

> 701.10e To double the number of a kind of counters on a player or permanent, give that player or permanent as many of those counters as that player or permanent already has.

> 701.34a To proliferate means to choose any number of permanents and/or players that have a counter, then give each one additional counter of each kind that permanent or player already has.

> 603.2c An ability triggers only once each time its trigger event occurs. However, it can trigger repeatedly if one event contains multiple occurrences.

> 603.2d An ability may state that a triggered ability triggers additional times. […]

> 603.2g An ability triggers only if its trigger event actually occurs. An event that’s prevented or replaced won’t trigger anything.

> 603.10. Normally, objects that exist immediately after an event are checked to see if the event matched any trigger conditions, and continuous effects that exist at that time are used to determine what the trigger conditions are and what the objects involved in the event look like. […]

> 400.7. An object that moves from one zone to another becomes a new object with no memory of, or relation to, its previous existence. […]

> 707.10. […] A copy of a spell or ability copies both the characteristics of the spell or ability and all decisions made for it, including modes, targets, the value of X, and additional or alternative costs. […]

> 702.26d The phasing event doesn’t actually cause a permanent to change zones or control, even though it’s treated as though it’s not on the battlefield and not under its controller’s control while it’s phased out. […]

## Application

- Use positive additions after all replacement effects. Keep the player
  who added them separate from the recipient's controller, including when
  damage puts counters on an opponent's creature. The controller of the
  entering permanent places its initial counters in the entry forms built
  here. Include tokens. Look for triggers once the whole batch has happened.
- A single counter, one or more on a permanent, and one or more on one or
  more permanents are distinct events. The ordinal form checks whether the
  total passes through that number. Preserve the actual number placed for
  an ability that refers to it, even if the recipient has since changed or
  left the battlefield.
- Remember a permanent receiving that kind for the first time this turn
  even if it loses all those counters or the watching ability only appears
  later. This history survives phasing and control changes. A different
  permanent starts afresh. A trigger limit instead belongs to the particular
  ability on its source, and a resolution limit is a separate condition.

## What puts counters there

See [replacement effects](614-616-replacement-prevention.md),
[loyalty](306-planeswalkers.md), [Sagas](715-sagas.md), [combat](506-511-combat-keywords.md),
the [Foundations release notes](https://magic.wizards.com/en/news/feature/foundations-release-notes)
and [Dominaria mechanics](https://magic.wizards.com/en/news/feature/dominaria-mechanics-2018-03-21).

> 614.16. Some replacement effects apply “if an effect would create one or more tokens” or “if an effect would put one or more counters on a permanent.” These replacement effects apply if the effect of a resolving spell or ability creates a token or puts a counter on a permanent, and they also apply if another replacement or prevention effect does so, even if the original event being modified wasn’t itself an effect.

> 606.4. The cost to activate a loyalty ability of a permanent is to put on or remove from that permanent a certain number of loyalty counters, as shown by the loyalty symbol in the ability’s cost. This cost may be modified by other effects.

> 715.3c As a player’s precombat main phase begins, that player puts a lore counter on each Saga they control with one or more chapter abilities. This turn-based action doesn’t use the stack.

> 510.2. Second, all combat damage that’s been assigned is dealt simultaneously. This turn-based action doesn’t use the stack. […]

- A placement as a cost or a turn-based action (including combat damage
  with wither and the precombat lore counter) doesn't by itself meet "if
  an effect would put". A resolving instruction, initial counters from
  entry effects and a placement modified by another counter replacement
  do. The number that actually gets put on is what can trigger an ability.
- The CR 606.4 test in `forge_planeswalkers.rs` previously described an
  unrestricted doubler but specified `EffectOnly`. Exercise both forms,
  including that both affect starting loyalty. The precombat turn action
  has a separate check in `forge_sagas.rs`.

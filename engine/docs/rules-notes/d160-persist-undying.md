# D-160 — Persist and undying

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See also [zone changes](400-hidden-information.md), [leaving the
battlefield](d100-this-turn.md), [intervening conditions](d137-echo.md),
[counters](d153-counter-triggers.md), [state-based actions](704-sba.md),
[copies](707-copies.md) and [multiple instances](d151-exalted-first-life.md).
Tests in `crates/harness/tests/forge_persist_undying.rs`.

> 702.79a Persist is a triggered ability. […] if it had no -1/-1 counters on it, […]

> 702.93a Undying is a triggered ability. […] if it had no +1/+1 counters on it, […]

Both abilities watch their source moving from the battlefield to a
graveyard. Return the card under its owner's control with one counter of
the kind tested by the condition. Apply replacement effects to that entry.

> 603.4. […] When the trigger event occurs, the ability checks whether the stated condition is true. The ability triggers only if it is; otherwise it does nothing. If the ability triggers, it checks the stated condition again as it resolves. […]

> 603.10a Some zone-change triggers look back in time. These are leaves-the-battlefield abilities, abilities that trigger when a player sacrifices a permanent, abilities that trigger when a card leaves a graveyard, and abilities that trigger when an object that all players can see is put into a hand or library.

> 603.6c […] An ability that attempts to do something to the card that left the battlefield checks for it only in the first zone that it went to. […]

> 400.7e Abilities that trigger when an object moves from one zone to another (for example, “When this Aura is put into a graveyard from the battlefield”) can find the new object that it became in the zone it moved to when the ability triggered, if that zone is a public zone.

> 111.8. A token that has left the battlefield can’t move to another zone or come back onto the battlefield. […]

> 704.5q If a permanent has both a +1/+1 counter and a -1/-1 counter on it, N +1/+1 and N -1/-1 counters are removed from it, where N is the smaller of the number of +1/+1 and -1/-1 counters on it.

> 704.8. If a state-based action results in a permanent leaving the battlefield at the same time other state-based actions were performed, that permanent’s last known information is derived from the game state before any of those state-based actions were performed.

## Application

- The condition is about a fixed past event. At both trigger time and
  resolution it has the same truth value. Match the dying permanent's
  counter snapshot once and carry its graveyard object identity through
  the ordinary trigger and copy paths. A card that left the graveyard
  and came back has a new identity. Neither token cards that have ceased
  to exist nor commanders moved to the command zone can return this way.
- Multiple instances trigger independently. With both keywords, either
  or both may trigger. Once the first ability returns the card, the next
  cannot use the new permanent. Retain the former controller for the
  trigger, even when the returned permanent has a different controller.
- If the permanent dies in the same state-based action check in which
  opposite counters would cancel, both were present in the snapshot.
  When a permanent survives cancellation, a later death sees the
  remaining counters. Abilities granted by a permanent leaving at the
  same time are also evaluated on the snapshot.

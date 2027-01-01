# D-141 — The monarch

[Comprehensive Rules, November 6, 2026, section 726](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
governs this designation. Supporting text is in [603](603-triggered-abilities.md),
[608.2h](608.2h-its-controller-that-player.md), [800.4](800.4-leaving-the-game.md)
and [combat](506-511-combat-keywords.md). Tests in
`crates/harness/tests/forge_monarch.rs`.

> 726.2. […] These triggered abilities have no source and are controlled by the player who was the monarch at the time the abilities triggered. […]

> 603.2b When a phase or step begins, all abilities that trigger “at the beginning of” that phase or step trigger.

> 603.2g An ability triggers only if its trigger event actually occurs. An event that’s prevented or replaced won’t trigger anything.

> 603.4. […] When the trigger event occurs, the ability checks whether the stated condition is true. The ability triggers only if it is; otherwise it does nothing. If the ability triggers, it checks the stated condition again as it resolves. […]

> 608.2h […] If the effect requires information from a specific object, including the source of the ability itself, the effect uses the current information of that object if it’s in the public zone it was expected to be in; if it’s no longer in that zone, or if the effect has moved it from a public zone to a hidden zone, the effect uses the object’s last known information. […]

> 800.4d […] If a triggered ability that would be controlled by a player who has left the game would be put onto the stack, it isn’t put on the stack.

> 800.4j If a player leaves the game during their turn, that turn continues to its completion without an active player. […]

## Application

- 726.1, 726.3, 603.2e. There is initially no monarch. One designation
  belongs to a player and survives the removal of any card that granted it.
  Becoming monarch while already monarch gives no new trigger.
- 726.2, 603.3b, 608.2h. At the monarch's own end step a trigger draws a
  card for that player even if the designation changes in response. Each
  creature dealing actual combat damage to the monarch gives a separate
  trigger making that creature's controller monarch. Find that controller at
  resolution, using last known information after a zone change. Both abilities
  are ordinary triggered abilities on the stack, including ordering, responses
  and countering. Neither is a permanent's ability.
- 726.4, 800.4a, 800.4d, 800.4j. With the monarch's departure the active
  player takes the designation. If the active player is gone or also leaving,
  use the next eligible seat in turn order. Account for simultaneous losses.
  The departed monarch's abilities cannot survive on the stack.
- 726.5, 603.4. A static effect depending on the monarch has no player to use
  until a monarch exists. Check intervening conditions twice. Expressions
  in instructions use the designation when that instruction is reached.
- [605.4a and 106.12a](d102-what-mana-abilities-make.md). A triggered mana
  ability dependent on the designation checks it as the land produces mana,
  and resolves immediately. A check of who began the turn as monarch is
  historical (608.2i). Record it before any turn-based actions.

> 605.4a A triggered mana ability doesn’t go on the stack, so it can’t be targeted, countered, or otherwise responded to. Rather, it resolves immediately after the mana ability that triggered it, without waiting for priority.

## Choosing a graveyard return destination

From the checked-in [resolution rules](608-resolution.md).

> 608.2b If the spell or ability specifies targets, it checks whether the targets are still legal. […]

> 608.2c The controller of the spell or ability follows its instructions in the order written. […]

> 608.2h If an effect requires information from the game (such as the number of creatures on the battlefield), the answer is determined only once, when the effect is applied. […]

“Return target card to hand. If [condition], return it to the battlefield
instead” chooses one destination from the state at resolution. The card
is only one target. The conditional replacement cannot be evaluated after
moving the card (especially if it counts cards in that graveyard).

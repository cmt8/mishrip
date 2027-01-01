# D-122 — Investigate

The [Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
define the action and the token.

> 701.16a “Investigate” means “Create a Clue token.”

> 111.10f A Clue token is a colorless Clue artifact token with “{2}, Sacrifice this token: Draw a card.”

Related extracts for this edition and consequences for the engine

- [111.2, 614.5, 614.16 and 616.1g](614-doublers-603.2d-additional-triggers.md)
  make the investigating player the creator, owner and initial controller. Apply
  replacement effects to creation, then to entry. The Clue's draw ability
  [uses the stack and costs mana and a sacrifice](601-casting-602-activating-605-mana.md).
- [608.2b–c](608-resolution.md) and [608.2h](608.2h-its-controller-that-player.md)
  govern target legality, sequence and last known information. Find the player
  and the count once when the instruction is reached. If a previous instruction
  destroyed a legal target, its last controller can still investigate.
  [101.4](117-priority-101.4-apnap.md) applies when several players act together.
- [603.2, 603.3](603-triggered-abilities.md) apply to each performance of the
  keyword action. Investigating twice is two actions with separate creation
  events. Doubling one creation still gives only one investigation. Creating
  a Clue directly gives none. See the rulings on Academy Manufactor and Fae
  Offering in the [Modern Horizons 2 release notes](https://magic.wizards.com/en/news/feature/modern-horizons-2-release-notes-2021-06-04).
- [608.2i](d100-this-turn.md) and 603.2 require turn history for "the first
  time each turn". Track whether each player has investigated from the start
  of each turn, including actions before the triggered ability existed or
  changed controllers. Forge's Player.addInvestigatedThisTurn sets FirstTime
  for that player's first event. TriggerInvestigated tests it when requested.
  No matter how many first-time triggers exist, a further investigation
  from one of those triggers is a later event that same turn.
- Forge [effects §48 and §4](../forge/effects.md) and
  [Defined players](../forge/script-format.md) agree. InvestigateEffect
  evaluates Num once and gives each iteration its own batch. TokenEffect
  uses this link's player targets if TokenOwner is omitted. ThisTargetedPlayer
  likewise means only targets of this link, whereas TargetedPlayer can
  refer across the entire chain.

Tests in `crates/harness/tests/forge_investigate.rs`.

[CR 701.21a and 603.10a](603-triggered-abilities.md) define a sacrifice and
require looking back at the permanent. [Forge triggers §1.7.15](../forge/triggers-statics-replacements-keywords.md)
and the pinned TriggerSacrificed.performTest check the player, card, cause and
keyword. Trigger.looksBackInTime always returns true for this mode. The
Origin Any and Destination Battlefield pair in some sacrifice records is
unused in both methods. It does not ask for an entering token.

## Which players act

- [CR 121.2](d113-each-player-draws.md) and 121.2c in the linked rules say
  to draw one card at a time, with the active player completing their draws
  before the other players in turn order. "You and target opponent" instructs
  two players. Only the opponent is a target. The same pair can create tokens
  together (101.4, 111.2). If that opponent is the only target and becomes
  illegal, the entire spell or ability fails to resolve (608.2b).
- In Forge's [Defined language](../forge/script-format.md), TargetedAndYou
  adds the activating player to the target players. ParentTarget names the
  player target of the nearest previous link targeting a player. It does not
  acquire targets from later links. ThisTargetedPlayer and ThisTargetedCard
  name only this link's own targets. Draw uses Defined first and Destroy can
  name the very same target via ThisTargetedCard ([effects §§3 and 12](../forge/effects.md)).

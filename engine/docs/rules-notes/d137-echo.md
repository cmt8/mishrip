# D-137 — Echo and the beginning of upkeep

[Comprehensive Rules effective November 6, 2026, 702.30a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Time Spiral Remastered release notes, Echo](https://magic.wizards.com/en/news/feature/time-spiral-remastered-release-notes-2021-03-23).
Further excerpts below from the checked-in [trigger and sacrifice rules](603-triggered-abilities.md),
[costs](601-casting-602-activating-605-mana.md), [resolution](608-resolution.md),
[phasing](d108-phasing.md) and [replacement rules](614-616-replacement-prevention.md).
Tests in `crates/harness/tests/forge_echo.rs`.

> 702.30a […] At the beginning of your upkeep, if this permanent came under your control since the beginning of your last upkeep, […]

Echo's instruction is to sacrifice the permanent unless its controller pays
the echo cost. Entering under a player's control qualifies, as does gaining
control of a permanent already on the battlefield.

> 603.2b When a phase or step begins, all abilities that trigger “at the beginning of” that phase or step trigger.

> 603.3a A triggered ability is controlled by the player who controlled its source at the time it triggered, unless it’s a delayed triggered ability. […]

> 603.4. […] When the trigger event occurs, the ability checks whether the stated condition is true. The ability triggers only if it is; otherwise it does nothing. If the ability triggers, it checks the stated condition again as it resolves. […]

> 608.2i Some effects look back in time and require information about previous game states and actions rather than considering the current game state. […]

> 118.12a Some spells, activated abilities, and triggered abilities read, “[Do something] unless [a player does something else].” This means the same thing as “[A player may do something else]. If [that player doesn’t], [do something].”

> 701.21a […] A player can’t sacrifice something that isn’t a permanent, or something that’s a permanent they don’t control. […]

> 702.26d […] Effects that check a phased-in permanent’s history won’t treat the phasing event as having caused the permanent to leave or enter the battlefield or its controller’s control.

> 614.10a Anything scheduled for a skipped step, phase, or turn won’t happen. Anything scheduled for the “next” occurrence of something waits for the first occurrence that isn’t skipped. […]

## Application

- Track acquisition of control for every permanent independently of its
  abilities. The player may gain control of a permanent multiple times, and
  a permanent may gain or lose echo, become a copy or phase out. Only an
  entry or actual change of control starts the history.
- The boundary is the beginning of a real upkeep. A turn beginning or
  an untap step does not clear the history. A step skipped by a replacement
  has no beginning. Read all echo abilities before clearing the active
  player's history, including history on objects currently phased out.
- The intervening condition is a fact about the acquisition during the
  preceding interval. Once true for this trigger, it remains true when
  checked on resolution. Losing the source, changing its controller, or
  losing echo does not undo that past event. The original trigger controller
  may pay. On declining or inability to pay, only a source they still
  control on the battlefield can be sacrificed. The ordinary sacrifice
  procedure gives replacement effects a chance to apply.

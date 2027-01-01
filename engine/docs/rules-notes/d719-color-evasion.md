# D-719 — Choosing a color for hexproof and a blocking restriction

Read [CR 105.4](614.12a-607.2d-chosen-type-color.md),
[CR 608.2b–d](608-resolution.md),
[CR 702.11](d314-hexproof-from.md),
[CR 702.164](d096-player-counters.md) and
[CR 509.1b](702-evasion-protection-keywords-701-actions.md).

* Announce the creature target on activation. An instruction to
  choose a color happens on resolution, after target legality is
  checked. Losing the sole target prevents even that choice.
* Only opponents' spells of the specified color and abilities from
  sources of that color are barred by the corresponding hexproof
  ability. A multicolored source can have that color. The creature's
  controller can target it normally.
* Toxic adds to existing toxic values. Both granted keywords last
  until the turn ends. A separate restriction on blocking remains
  a rule about the same attacker for the turn. Check the possible
  blocker's current colors when blockers are declared.
* The choice belongs to this resolution only. The source may have
  left, and separate resolutions can choose different colors.

Forge uses ChooseColor, DefinedKW on Pump, a remembered target on
an Effect with CantBlockBy and a final ClearChosenColor.

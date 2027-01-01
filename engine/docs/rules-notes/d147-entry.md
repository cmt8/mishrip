# D-147 — Conditional entry counters and turn history

Use the [November 6, 2026 Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the linked extracts.

- [CR 614.1c, 614.12 and 603.6d](614.12-enters-tapped-unless.md)
  make "enters with" a replacement effect. When the condition is false,
  no such effect applies. It should give no choice of replacement and
  cause no replacement event. Recheck eligibility when another replacement
  changes the event ([CR 616.1](614-616-replacement-prevention.md)).
  The player this permanent will enter under the control of is "you"
  under 109.5. The permanent has yet to enter. A condition on permanents
  already controlled excludes both this permanent and simultaneous entrants.
- [CR 400.7d, 601.2a, 608.3f and 707.10](d111-trigger-zones.md)
  distinguish having cast the spell from hand from putting the card onto
  the battlefield, entering as a token copy, and casting from another
  zone. When a spell becomes a permanent, check who cast it and from
  which player's zone it came.
- [CR 603.6c, 603.10a](d112-zone-change-triggers.md) use the controller
  immediately before a permanent leaves. This includes a phased-in
  permanent leaving the game with its owner (800.4a), even if no zone
  change is recorded. [CR 702.26](d108-phasing.md) keeps phasing
  distinct. Control changing while a permanent remains on the battlefield
  is also insufficient. [CR 111.7 and 608.2i](d100-this-turn.md) keep
  the fact of leaving relevant even for a token which has since ceased
  to exist. Revolt checks for at least one departure under your control
  this turn. The fact of the departure is public.
- [CR 601.2 and 601.2i](601-casting-602-activating-605-mana.md)
  distinguish starting to cast from having cast. [CR 608.2i](d100-this-turn.md)
  uses the characteristics at that earlier event for a count of spells
  cast this turn. A spell still on the stack, a resolved spell and a
  countered spell all count. Copying a spell does not cast it. Include
  spells that entered the count before this ability existed. Count
  a spell once if it matches two filters. CR 205.2a distinguishes
  counting card types from the number of spells.

Forge CardFactoryUtil.makeEtbCounter puts a keyword's fourth field
on a replacement effect, unless absent or `no Condition`. The next
field describes the ability. AbilityUtils.xCount checks the caster
and the owner of the origin zone for wasCastFromYourHandByYou. See
the [Forge expression grammar](../forge/script-format.md) and
[replacement grammar](../forge/triggers-statics-replacements-keywords.md).

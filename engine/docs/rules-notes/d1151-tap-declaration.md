# D-1151 Separating the declaration tap from later taps

See [declarations](508.1-509.1-declarations.md), [tap costs](d239-tap-mana.md)
and [the Ravnica Allegiance release notes](https://magic.wizards.com/en/news/feature/ravnica-allegiance-release-notes-2019-01-16)
under Verity Circle.

* CR 603.2e, 701.26a. Only a change from untapped to tapped
  qualifies. Entering tapped and trying to tap an already
  tapped creature produce no event.
* CR 508.1f, 702.20b, 603.4 and 608.2a. The tap used to declare
  attackers fails the condition. A creature with vigilance
  can attack without tapping, then tap while attacking. A
  declaration cannot be in progress on resolution.
* CR 603.3, 603.5 and 605.3. The tap of a mana source can
  trigger the ability. Its controller can decide to draw as
  the trigger resolves.

Forge TriggerTaps also permits filter keys about the source,
the actor and the first tap. Keep them unsupported. Tests in
`forge_tap_declaration.rs` exercise attacks, costs and effects.

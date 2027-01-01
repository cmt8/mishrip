# Connive (D-162)

See [CR 701.50 and 701.9c, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Streets of New Capenna release notes](https://magic.wizards.com/en/news/feature/streets-new-capenna-release-notes-2022-04-20)
(Connive, Psychic Pickpocket, Raffine).

- [608.2b, 608.2h](608-resolution.md). Recheck targets and determine N.
  An invalid target supplies no information. A permanent identified by
  an event can still connive after leaving the battlefield. Use its
  last controller. A new object representing the same card gets no
  counters for it.
- [121.2](d113-each-player-draws.md) and
  [400.2, 402.3, 701.9](d117-hidden-choices.md). Finish all N draws
  before the controller chooses N cards from the whole hand in a single
  private decision. If necessary, discard the entire smaller hand.
- [614–616](614-616-replacement-prevention.md). Count actual nonland
  discards, including those redirected to exile. A discard redirected
  to a hidden zone without revealing the card has undefined
  characteristics. Apply the resulting +1/+1 counters together through
  their own replacements.
- [603](603-triggered-abilities.md). Each positive N gives a single
  completion, even with an empty hand and library. Zero gives none.
  A reflexive ability goes on the stack after the original ability
  finishes. A trigger for a creature conniving tests whether the
  permanent is a creature, using last known information if necessary.

Multiple permanents would require repeated choices in APNAP order
(701.50c). These scripts stay blocked. See
[Forge Connive](../forge/effects.md) and the invented games in
`crates/harness/tests/forge_connive.rs`.

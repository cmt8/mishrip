# D-175 — The zone a spell was cast from

Comprehensive Rules effective November 6, 2026. See
[casting](601-casting-602-activating-605-mana.md), [copies](707-spell-copies.md),
[main phases](603-triggered-abilities.md),
[CR 500.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[previous casting-zone counts](d140-attachment-counts.md) and
[Forge properties](../forge/script-format.md). Invented games in
`crates/harness/tests/forge_cast_zones.rs`.

> 601.2a To propose the casting of a spell, a player first moves that card (or that copy of a card) from where it is to the stack. […]

> 601.2i […] Any abilities that trigger when a spell is cast or put onto the stack trigger at this time. […]

> 707.10. […] a copy of a spell isn’t cast […]

> 505.1. […] The precombat and postcombat main phases are individually and collectively known as the main phase.

> 500.2. A phase or step in which players receive priority ends when the stack is empty and all players pass in succession. […]

- Evaluate the actual origin of each cast, independently of how its
  cost was paid. An opponent's graveyard is a graveyard but not your
  graveyard. A spell cast during resolution is still cast. A spell
  copy has no matching casting event.
- In a trigger use the controller of the ability for “your”. Compare
  each past spell of the caster against the same filter using its
  original casting data. Countering the spell leaves that history
  and the triggered ability intact.
- For a conditional instruction on a spell, use the casting event
  of the resolving object. Addendum also needs that player to have
  cast it in their own main phase. A spell that resolves has remained
  on the stack since the cast, so a normal phase boundary could not
  intervene. Ending the turn removes the spell instead.
- [CR 608.2b](608-resolution.md) requires checking legality again
  on resolution. For “target spell [you control] that was/wasn't
  cast” test the casting event of the targeted spell on the stack
  at selection and resolution. An ability on the stack cannot be
  such a target, even if it, too, was never cast.
- [CR 702.88a and 603.7a](d166-rebound.md) distinguish rebound's
  delayed trigger from an ability of a token made by the spell.
  That token can see the next casting from exile, while the spell's
  instruction restricted to a casting from hand no longer applies.

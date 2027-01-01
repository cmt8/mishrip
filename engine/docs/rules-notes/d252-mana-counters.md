# D-252 — Paying for mana with counters

Rules effective November 6, 2026. See [CR 107.14, 122.1, 601.2g–h and
605.3](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[mana abilities and costs](605-mana-abilities-costs-and-yields.md),
[counter events](d153-counter-triggers.md) and
[resolution](608-resolution.md).

> 118.3. A player can’t pay a cost without having the necessary resources to pay it fully. […]
>
> 605.3c Once a player begins to activate a mana ability, that ability can’t be activated again until it has resolved.

- Pay energy by removing energy counters from the activating player.
  All their sources share that supply. Removing counters from the source
  instead uses the specified kind and permanent. Two choices on the same
  permanent must share its counters. Repeatable abilities can be activated
  again once resolved, including while paying one spell.
- CR 601.2g–h. At every choice, enough counters must remain to pay the
  announced spell or other ability, whether that takes a specific kind from
  a single permanent, counters from several permanents or energy. Tapping
  the permanent for an ability that also removes counters is one activation.
- CR 302.6 and 605.3a–b. A counter-only activation has no tap symbol. It can
  be activated on a tapped permanent or a creature that just entered and
  resolves immediately. A tap symbol plus an energy payment still needs
  an untapped, eligible source.
- CR 704.3–4. A creature using its last +1/+1 counter can produce mana
  while a spell is being cast. Applying the cost does not check toughness
  halfway through casting. Later state-based actions use its new power
  and toughness.

Invented games in `crates/harness/tests/forge_mana_counters.rs`.

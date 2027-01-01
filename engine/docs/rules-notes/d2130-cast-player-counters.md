# D-2130 — Compare cast mana value with player counters

* CR 107.3, 202.3 and 601.2b,f separate the chosen X, the mana
  value of the spell and the amount of mana actually spent. Count the
  caster's counters when determining a generic reduction. This can
  cover generic X, never a colored symbol. Multiple reductions add.
* CR 601.2i and 603.2 compare mana value with the number of counters
  at the cast event. This is a strict comparison and has no intervening
  if. Counter changes or losing the permanent in response cannot undo
  it. The counter goes on the player on resolution. Copying a spell
  on the stack does not cast it (CR 707.10).
* [Commander Masters release notes](https://magic.wizards.com/en/news/feature/commander-masters-release-notes)
  for Mizzix of the Izmagnus confirm that counters from all sources
  count, each X is chosen before reductions, and the new counter comes
  before resolution of the spell that triggered the ability.

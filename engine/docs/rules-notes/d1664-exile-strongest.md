# D-1664. Greatest-power exile and damage to each exiler

See [CR 101.4, 107.1b, 120.8, 400.7j and 608.2c,h](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06) and the [Tales of Middle-earth release notes](https://magic.wizards.com/en/news/feature/the-lord-of-the-rings-tales-of-middle-earth-release-notes).

- Each opponent chooses one of their creatures with the greatest actual
  power. Compare signed values. Earlier choices are public. No choices
  are targets and no sacrifice restriction applies. Exile together once
  all players have chosen.
- At the next instruction, count the relevant cards in the controller's
  graveyard. The resolving spell is still on the stack.
- Use the power of the permanent immediately before it was exiled and
  assign damage to the player who exiled it, even if somebody else owned
  it. Damage from one instruction happens together. A zero or negative
  amount produces no event. A player who exiled nothing takes no damage.

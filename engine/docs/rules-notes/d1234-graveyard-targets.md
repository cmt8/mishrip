# D-1234 — A controlled return from each player's graveyard

Comprehensive Rules effective November 6, 2026.
See [CR 115.3, 601.2c and 608.2b](d552-opponent-targets.md),
[CR 601.2h and 702.66](d159-delve.md),
[CR 611.2e](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [CR 614.12](614.12-enters-tapped-unless.md).

- For each player, including the caster, choose zero or one target
  creature card in that player's graveyard. The cards are targets.
  The players are not. The seat constraint stays attached to each
  target through retargeting and resolution.
- Announce the targets before paying costs. Delve can exile a targeted
  card from your own graveyard to pay for generic mana. This makes
  that target illegal. With targets chosen but none still legal, the
  spell fails to resolve. Choosing no targets is legal.
- The remaining legal cards enter together under the caster's control.
  A characteristic the effect adds to them applies as each one enters.
  Entry replacements and triggered abilities can see the added creature
  type. The effect keeps applying to those objects after resolution.

Invented games in `tests/forge_graveyard_targets.rs`.

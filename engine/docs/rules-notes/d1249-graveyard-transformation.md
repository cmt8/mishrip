# D-1249. A graveyard arrival, a mill test and graveyard copies

[CR 111.12, 400.7d, 603.2c, 603.4, 608.2c, 614.6, 701.17c,
707.2, 707.9b–d, 712.11a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective November 6, 2026) and the
[Modern Horizons 3 release notes](https://magic.wizards.com/en/news/feature/modern-horizons-3-release-notes).
See also [D-1245](d1245-transformed-arrival.md).

- The source or each other creature entering under its controller
  qualifies separately. Check the entrant's owner for a direct move
  from that player's graveyard. For a spell, check the graveyard's
  owner and the caster. These are historical event facts. An optional
  payment on resolution cannot exile a source that has already left.
- Create the token first. If replacements make several, all belong
  to that creation. Then mill. Even one matching card in the actual
  public destination is sufficient. Give each of the tokens from the
  first instruction one counter. Neither its color nor a previous
  token's color can satisfy the mill test.
- Copy all creature cards in the controller's graveyard as one event.
  The original cards remain there. Specified base stats, colors and
  creature types replace those characteristics in the copiable values.
  Keep other abilities including entry replacements.

Two D-250 field corrections cover a single double-faced source.
The direct-arrival filter lacks the necessary owner test and the
back-face mill compares a count to exactly one instead of at least one.
Require the original complete source and both Oracle wordings for
each correction. Neither correction may change the opposite face.
The engine only accepts the resulting ordinary filters and count test.

Invented cases in `tests/forge_graveyard_transformation.rs`.

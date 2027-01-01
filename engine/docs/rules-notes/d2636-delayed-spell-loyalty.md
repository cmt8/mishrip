# D-2636. A delayed copy can watch both casts and loyalty activations

See [CR 603.2c, 603.7a,b, 606.2, 608.2h and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the rulings for Repeated Reverberation in the
[Core Set 2020 release notes](https://magic.wizards.com/en/news/feature/core-set-2020-release-notes-2019-06-25).

- Resolving the spell creates a single listener with two event
  alternatives. Its controller's next instant or sorcery cast or
  next loyalty activation consumes it. It expires at the end of
  the turn. A loyalty cost identifies the ability even if the
  source has other types.
- Put the delayed trigger above that object. Its controller makes
  two copies on resolution even if the original has been countered.
  Carry the original modes, costs paid and X across, and allow
  independent target changes. Copying pays no loyalty cost.
- Putting either copy on the stack is neither casting a spell nor
  activating an ability. Each resolution of a copy of the original
  setup spell creates its own independent listener.

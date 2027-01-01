# D-2393. A mana ability watching the next spell with X

- [CR 601.2g–i, 603.7a–b, 605.1a, 605.3b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
  An untargeted tap ability that produces mana and sets up a
  delayed trigger resolves immediately. The trigger exists
  before the spell being paid for becomes cast. The mana need
  not pay for that spell. A matching cast uses each one-shot
  registration, even for X equal to zero. Unused registrations
  expire at cleanup. Neither activating another ability nor
  copying a spell on the stack is casting a spell.
- CR 107.3e, 107.3i, 608.2c, 608.2h and the
  [Secrets of Strixhaven release notes](https://magic.wizards.com/en/news/feature/secrets-of-strixhaven-release-notes).
  Draw first. Calculate life from the triggering spell's X as
  the delayed ability resolves. If the spell has left the stack,
  use its last known value. In particular a change to X before
  a counter can affect that calculation. Repeated X symbols do
  not multiply the value used. Round down after dividing by two.

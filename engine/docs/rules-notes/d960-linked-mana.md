# D-960. Mana and return abilities linked to one entry

[CR 113.7a, 400.7, 605.3b, 607.2a, 607.3, 607.5](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06).

- An optional entry ability can exile a qualifying card from its
  controller's hand. Only cards still in exile due to that entry
  ability qualify for the linked mana and return activations.
- Check for at least one such card as the mana ability resolves. The
  amount changes once regardless of how many cards are linked. Gaining
  just the mana ability gives no access to linked cards.
- A return instruction referring to the exiled card applies to all
  linked cards if an entry ability was copied. They go to their owners'
  hands. Removing the source in response leaves the return ability on
  the stack. A new object from replaying that source has no access to
  the older link.

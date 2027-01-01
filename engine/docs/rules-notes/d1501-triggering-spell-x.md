# D-1501. Read X from the spell that triggered an ability

See [D-1271](d1271-changing-spell-x.md) and the [Modern Horizons release notes](https://magic.wizards.com/en/news/feature/modern-horizons-release-notes-2019-05-31) on Unbound Flourishing.

- CR 107.3, 601.2, 603.2. Check for an X mana symbol in the cast spell’s cost, including when zero is chosen. Count each spell once. Its X is independent of the amount paid or how many X symbols are in the cost.
- CR 608.2h. Read the current value when the instruction resolves. An earlier trigger can double the spell’s X. Use the last known value if the spell has left the stack. Countering it does not counter the ability.
- CR 608.2c, 704.4. Create the zero-toughness token and place counters as successive instructions. No state-based check intervenes. If X is zero, check the token’s toughness normally after the trigger resolves.

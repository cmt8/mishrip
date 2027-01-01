# D-2044 Choose a fixed group to exile face down

See [CR 106.6, 401.4, 406.3–4, 608.2c, 609.3 and 609.4b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [private play permissions](d874-private-library-dig.md).

- The controller privately looks at the specified top cards of
  the target opponent's library. Exile exactly the indicated
  number face down together, or all seen if there are fewer.
  Put the rest on the bottom in random order. This does not
  shuffle the library or reveal the individual cards.
- Permit the controller to inspect and play those cards only
  while they stay in exile. Each card's permission is independent.
  Playing a land still requires an available land play. Spending
  mana as any type includes colorless and preserves restrictions
  and the actual mana spent.

Tests in `crates/harness/tests/forge_private_exile_group.rs`.

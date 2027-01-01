# D-2482. Resolve an energy price before triggering a remembered action

See the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and [Behemoth of Vault 0 in the Fallout release notes](https://magic.wizards.com/en/news/feature/magic-the-gathering-fallout-release-notes).

- CR 603.3d, 608.2b, 608.2h, 202.3. The initial trigger targets exactly one nonland permanent. Choose the target irrespective of available energy. Check legality again at resolution, then use its current mana value as the price.
- CR 107.14, 118.3, 118.5, 118.12. The player may pay the full price. Lack of energy prevents payment, while a price of zero still permits declining or accepting. Reuse the ordinary payment planner and the public energy counter.
- CR 603.12, 115.10a, 400.7. Payment triggers a separate, untargeted ability remembering the object. It can be responded to. Gaining hexproof then cannot prevent the destruction, but a permanent leaving and returning becomes a new object. Declining or failing to pay creates no trigger.
- Restrict the price to a single permanent target and its consequent reflexive trigger. The importer requires the target’s mana value, the controller as payer and the exact remembered-object action.

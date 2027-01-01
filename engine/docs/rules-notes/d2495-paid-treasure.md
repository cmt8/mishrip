# D-2495. Treasure in a sacrifice payment

See the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), [D-1593](d1593-sacrifice-tests.md) and the [Evereth ruling dated 2024-11-08](https://mtg.wtf/card/j25/41/Evereth-Viceroy-of-Plunder).

- CR 205.3g, 601.2h, 602.2b, 608.2h and 707.10. Count each Treasure by its artifact subtype at payment. This includes nontoken Treasures and objects with additional subtypes. Only sacrifices paid for this cost qualify. Preserve those characteristics on the stack through copying and resolution.
- CR 603.12, 608.2h and 702.15c. Payment on resolution can create a separate reflexive ability. For damage from its departed source, consult the last battlefield power and lifelink. Include any granted lifelink still active when the permanent left the battlefield.
- Test both payment references, an unrelated sacrifice, a refused payment, both hybrid color choices and saved state in `forge_paid_treasure`.

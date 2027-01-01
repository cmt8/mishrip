# D-2469. Return a card from the graveyard on a specified draw

See the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), [Dogged Detective release notes](https://magic.wizards.com/en/news/feature/streets-new-capenna-release-notes-2022-04-20), [Wolfbat release notes](https://magic.wizards.com/en/news/feature/avatar-the-last-airbender-release-notes) and [Sneaky Snacker](https://mtg.wtf/card/mh3/205/Sneaky-Snacker).

- CR 108.4a, 113.6m, 603.2c. The ability on a card returning itself from the graveyard functions in that zone. Check that object at the triggering draw. Earlier draws can have happened before it entered the graveyard. Each opponent has a separate draw count.
- CR 121.1–2, 614.6. Multiple cards drawn in one instruction are separate draws. Use actual draw events and the same per-player ordinal as battlefield triggers. Replaced draws do not increment the count. Draws during another player’s turn still count.
- CR 400.7, 603.5. Choose whether to return the card or to pay on resolution. A card moved away and back is a new object and cannot be recovered by the original trigger. A mandatory return skips the choice.
- CR 122.1h, 122.6. Carry tapped status and any finality counter in the entry proposal itself. Existing replacement handling determines what happens if that permanent would later die.

# D-2484. Separate the private look and the free cast

Read [D-1286](d1286-cast-from-damaged-hand.md), the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and the [Ravnica Remastered notes](https://magic.wizards.com/en/news/feature/ravnica-remastered-release-notes) for Mindleech Mass.

- CR 108.4a and 400.3. A card in a player’s hand has no controller, so a script asking for that controller uses its owner. Bind the look to the combat damage recipient.
- CR 402.3, 603.5 and 701.20e. If looking is optional, the controller first decides on resolution whether to look. Declining gives no access to card identities. Accepting gives the controller a private look at the whole hand, including cards they cannot cast. The subsequent cast remains optional.
- CR 118.9a, 118.9d, 601.2, 608.2g and 712.8c. Cast one legal spell face now without paying its mana cost. Account for mandatory additional costs and restrictions. A land face cannot be played. The caster controls the spell and the card retains its owner.

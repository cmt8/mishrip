# D-2533 · Constructed name-sticker sheets

[CR 103.2b–d, 103.3, 123.1–3](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and the
[Unfinity release notes](https://magic.wizards.com/en/news/feature/unfinity-release-notes-2022-10-07).

In either supported constructed format a player may register no
sheets. Otherwise register at least ten distinct sheets before the
game. The name-sticker projection preserves each sheet's three
ordered, free names, including a multiple-word name in a single slot.
The cached Forge sheet scripts supply these names separately from
cards, tokens and decks. Treat the sheet definitions as trusted game
data like the card catalog. This is not a validator for tournament
lists, art, ticket costs, ability or power/toughness stickers.

After companions and commanders, before shuffling, each participating
seat reveals its registration and chooses three sheets at random
without replacement using the game RNG. Retain their registration
indices in the state, and expose the active sheets in the public view.
Each slot on each selected sheet is a distinct sticker even if the
same text occurs elsewhere. Never infer registrations from the cards
in a deck. No registration means no event, extra random draw or new
field in an old replay's hash.

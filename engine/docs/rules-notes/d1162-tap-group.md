# D-1162 One trigger for permanents tapped together

CR 603.2c, 603.2e, 603.10 and 701.26a (2026-11-06) distinguish the event a trigger looks for from the individual changes that compose it. Apply every tap first, then test the resulting objects. A permanent already tapped cannot become tapped again. Entering tapped never counts. A subsequent instruction or activation forms another event.

CR 508.1f and 702.20b tap the selected attackers together except those with vigilance. CR 601.2h and 702.122a likewise treat a single written tap cost as one instruction. The [Lost Caverns of Ixalan release notes](https://magic.wizards.com/en/news/feature/the-lost-caverns-of-ixalan-release-notes) confirm a single occurrence for several qualifying permanents tapped together to pay one ability cost. Separately activated mana abilities remain separate.

Forge TapAll provides a set of cards, not one triggered card. Keep individual references and additional unsupported conditions closed. Regression tests exercise attack, effect and cost groups, ordinary tap triggers, individual mana taps, controller and token restrictions, and restored games.

# D-2474. Repeating exile until a nonland goes to hand

Sources: [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and [Commander Masters release notes](https://magic.wizards.com/en/news/feature/commander-masters-release-notes) on Demonlord Belzenlok.

- CR 400.7j, 406.2–3, 608.2c, 609.3. Exile library cards face up one at a time. A replacement that sends a card elsewhere does not find the nonland, and an impossible unchanged move cannot loop forever. Lands stay in exile. Stop if no further nonland can be exiled.
- CR 202.3d–e, 608.2h. Use the nonland's mana value outside the stack, with X equal to zero and split costs combined. A qualifying mana value requires another iteration. The movement to hand is not a draw (CR 121.5).
- CR 113.7a, 120.3, 120.8, 608.2h. Count cards actually put into hand this way. The printed ability deals that much damage once, never one hit per iteration. Keep the original object as source even after it leaves, so damage replacement, prevention and source keywords apply. Zero causes no damage.

The Forge loop remembers each found nonland and also imprints it. Require the printed hand-result wording before using the actual hand arrivals as the damage count.

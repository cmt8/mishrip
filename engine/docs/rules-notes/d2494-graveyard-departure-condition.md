# D-2494. Check this turn’s graveyard departures for triggers and activations

Read the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), the [Gau ruling in the Final Fantasy release notes](https://magic.wizards.com/en/news/feature/final-fantasy-release-notes) and the [Bonecache Overseer ruling in the Bloomburrow release notes](https://magic.wizards.com/en/news/feature/bloomburrow-release-notes).

- CR 108.2, 111.6, 400.7, 404.1, 601.2a and 614.6. Count each actual card leaving a player’s graveyard, including casts, costs and redirected moves. A token or spell copy is not a card. Count the same physical card again if it returned and left again. A replacement that keeps a card in its original zone adds nothing.
- CR 602.5 and 603.4. The condition can use history from before its source entered. Check an activation restriction when announcing the ability. A distinct alternative can accept a Food sacrifice this turn. A turn restriction remains independent. An intervening condition must hold when the event occurs and again on resolution (CR 608.2a). The first qualifying departure after an end step starts cannot cause a missed trigger to fire.
- CR 608.2h. Read the source’s current power, using its last known value after departure. Clear each player’s count at the turn boundary, including extra turns.
- Store counts only in games with a relevant watcher and omit zero values from both saves and stable hashes. A private optimization based on a hidden card must not reveal that card through the public view.

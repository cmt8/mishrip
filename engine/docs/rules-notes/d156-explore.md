# Explore and Map tokens (D-156)

- [CR 701.44a–d, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
  and the [Lost Caverns of Ixalan release notes](https://magic.wizards.com/en/news/feature/the-lost-caverns-of-ixalan-release-notes)
  (Explore, Map tokens, Merfolk Cave-Diver and Nicanzil).
- The exploring permanent's controller reveals their top card. A land
  goes to hand. Otherwise the permanent gets a +1/+1 counter, even with
  an empty library. The player may move a revealed nonland to the
  graveyard. Keeping it leaves the same card on top. Putting a land
  into hand this way isn't a draw.
- [608.2b, 608.2h](608-resolution.md). An illegal target can't explore.
  A specific permanent can still explore after leaving the battlefield,
  using its last controller and characteristics. It can't get counters
  there. A permanent that stops being a creature can still explore.
- [101.4](117-priority-101.4-apnap.md) and 701.44d. For simultaneous
  instructions, the first player in APNAP order with remaining explorers
  chooses one. Finish its exploration and repeat. Each choice can use
  what earlier explorations revealed.
- [614–616](614-616-replacement-prevention.md) and
  [603](603-triggered-abilities.md). Finish counter and zone change
  replacements before announcing completion. Explorer triggers can fire
  even if no card was revealed. A land or nonland qualifier checks what
  was actually revealed, regardless of the card's destination.
- A Map is an artifact with a sorcery-speed activation. Its controller
  pays one mana, taps it and sacrifices it for a target creature they
  control to explore.

See [Forge Explore](../forge/effects.md) and the invented games in
`crates/harness/tests/forge_explore.rs`.

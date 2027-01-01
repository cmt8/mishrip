# D-180. Flipping coins

Current [Comprehensive Rules (2026-11-06)](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
lines 4545–4549, read with the extracts in
[603](603-triggered-abilities.md) and [608](608-resolution.md).

* **705.1** requires “equal likelihood that either side lands face up”.
  Use a uniform two-way draw from the game's replayable generator.
* **705.2** has two distinct procedures. For effects asking about heads
  or tails, “No player wins or loses a coin flip”. Otherwise the actual
  flipper makes the call. They win on a match and lose on a mismatch.
  There is no complementary result for another player.
* **705.3** allows a prescribed outcome to override the physical result.
  Fixed results and effects replacing a flip need their own machinery.
  Do not compile them as ordinary flips.
* **603.2, 603.2c, 603.3, 608.2b–d**. A win triggers once per matching
  flip as it happens. Those triggers wait to go onto the stack until the
  current object has finished resolving. Pick all targets when putting
  the object on the stack. If all are illegal at resolution there is no
  call or draw. Resolve the chosen instructions in the same resolution.

Forge evidence: docs/forge/effects.md § FlipCoin, and cached
FlipCoinEffect.resolve and flipCoins. A fixed batch calls each flip
individually. Apply each nonempty side's subability once with its own
tally. A called batch may instead stop at the first loss. Keep the
ordinary continuation separate from both branches.

Tests in forge_flip_coin.rs use invented spells and abilities to
exercise matching and mismatching calls, seed replay, public visibility,
no-call flips, repeated flips and triggered abilities. Block replacement
effects, hidden result storage, unsupported caller and player sets,
new branch targets and incompatible modes.

# D-794 — Shuffle the source and the controller's graveyard

See [CR 400.3, 400.7, 608.2c and commander replacement](d452-shuffle-zones.md),
[CR 701.24a,c–e](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Elixir of Immortality rulings](https://mtg.wtf/card/m12/208/Elixir-of-Immortality).

* The life gain happens before the shuffle instruction. Use the
  activated ability's controller to find the graveyard. Include
  the source only if it is still the original permanent on the
  battlefield. A new object in that graveyard qualifies as one of
  its cards independently.
* Each object moves to its owner's library. If the source belonged
  to another player the two libraries are different. Capture that
  owner at activation, even if the source leaves. Each affected
  library is shuffled once after the moves, including if the
  graveyard is empty or moves were replaced.
* Forge uses two remembered moves and ShuffleEffect with
  RememberedOwner. Compile that linked sequence as a group and
  deduplicate the owner list. The shuffle event names the affected
  library, as for other shuffles.

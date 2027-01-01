# D-709 — Sacrificing after a private look

Read [the Modern Horizons 3 release notes on Birthing Ritual](https://magic.wizards.com/en/news/feature/modern-horizons-3-release-notes),
[CR 608.2c–h](608-resolution.md), [CR 701.20e](400-hidden-information.md)
and [the sacrifice rules](d176-sacrifice.md).

* The intervening condition is checked both when the end step
  begins and when the ability resolves. If it fails at either
  time no cards are inspected.
* The controller looks before choosing whether to sacrifice a
  creature. Keep the original cards distinct through that choice
  and any replacement decisions. Even an empty library does not
  prevent a sacrifice.
* Use the mana value the sacrificed creature had on the battlefield.
  Count an actual sacrifice even if a replacement sent it to exile.
  The move onto the battlefield is also optional.
* Randomize the remaining cards onto the bottom even if neither
  optional action occurred. Neither option is a search or a cast.

Forge uses a PeekAndReveal, optional Sacrifice and two conditional
Dig records. They operate on the same group.

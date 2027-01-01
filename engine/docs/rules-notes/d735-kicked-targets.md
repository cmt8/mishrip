# D-735 — One more recipient per multikicker payment

[CR 601.2b–c, 702.33c, 115.3 and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[the repeated additional cost](d323-multikicker.md) and
[variable target groups](d192-variable-targets.md).

* Announce the number of multikicker payments before choosing
  targets. The extra targets are mandatory and distinct from each
  other and the first. Limit the offered count to both a legal
  target set and the payable cost, including life taxes for choosing
  those targets.
* X determines damage independently of the mana spent on kicks. A
  spell with X equal to zero still requires the full target set.
  Do not divide X. Each remaining legal target receives its own
  X damage (CR 608.2b). Copies retain X, kicks and target count.
* Forge's AbilityUtils counts the kicks from the spell. Match a
  single target group with both limits set to the same count plus
  one. Additional mode choices and fixed damage against optional
  extra targets retain their separate [D-484](d484-repeat-modes.md)
  and D-486 handling.

# D-1115 — Pay a self-sacrifice cost written with a short name

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
201.5, 201.5c, 302.6, 601.2h, 602.2b, 608.2h, 701.21a.
See [D-164](d164-sacrifice-amounts.md) and the
[Forge cost grammar](../forge/script-format.md#3-the-cost-sub-language).

* The cost's host is the only object identified by `NICKNAME`, just
  as for `CARDNAME`. A short name does not give a choice of another
  permanent that shares a name. Reject a cost that asks for the
  same permanent to be sacrificed twice.
* A tap symbol still requires an untapped source and, for a creature,
  either continuous control since the turn began or haste. Sacrificing
  without a tap symbol has neither restriction.
* Pay before resolution. The sacrificed object's recorded power
  includes modifications and is still available after a zone change.

Invented games in `tests/forge_nickname_sacrifice.rs`.

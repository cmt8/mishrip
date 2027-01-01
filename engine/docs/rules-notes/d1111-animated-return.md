# D-1111 — Return up to X cards with conditional animation on entry

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
107.3a–b, 115.3, 202.3e, 601.2b–c, 608.2b, 611.2e, 613.1d,
613.4b, 614.12. See [entry characteristics](d158-entry-characteristics.md)
and [Throne of Eldraine release notes](https://magic.wizards.com/en/news/feature/throne-eldraine-release-notes-2019-09-20)
for Dance of the Manse.

* Announce X before selecting targets. Allow zero to X distinct
  eligible cards in your graveyard. Each card has a mana value limit
  of X. The sum of the mana values has no limit. An Aura is excluded
  from the enchantment alternative. An artifact can qualify in its
  own right. The chosen X stays fixed even if fewer cards return.
* Recheck each target as resolution begins. If every chosen target is
  illegal the spell does not resolve. Zero chosen targets is legal.
* Return all surviving targets together. At the announced threshold
  they enter as creatures with specified base power and toughness
  in addition to their other types. Entry replacements and triggered
  abilities see the change. Existing creatures also have their base
  stats set. No duration is stated. Counters and other continuous
  effects apply in the usual layers. Copies do not inherit the
  animation, and a new zone change makes a different object.

Invented cases in `tests/forge_animated_return.rs`.

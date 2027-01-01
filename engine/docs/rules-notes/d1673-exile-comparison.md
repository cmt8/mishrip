# D-1673. Play an exiled card and cards of lesser mana value

Checked 2026-12-28 against the [2026-11-06 Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), CR 107.3b, 118.9, 202.3, 305.2, 400.7, 406.3, 601.3e, 608.2h, 611.2a–d, 709.4b and 712.8–9, and the [Final Fantasy release notes](https://magic.wizards.com/en/news/feature/final-fantasy-release-notes).

- Exile the top card from each nonempty library in one batch. The following permission tracks only the new exiled objects from that batch. If the controller has no card exiled this way, there is no reference card.
- Use the mana value in exile of the card that player owns. Count both halves of a split card, the front of a double-faced card and zero for X. Fix that comparison value on resolution so playing or moving the reference card does not erase the permission for the other cards.
- For another card compare the characteristics that would be used to play it, with a strict upper bound. The price is an alternative cost with no mana payment. Timing, land limits, additional costs and prohibitions still apply. The permission ends at cleanup and never follows a card that leaves exile.

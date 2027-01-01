# D-2723. Collect evidence X on resolution

- [CR 107.3f, 608.2d, 701.59a–b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
  On resolving the combat damage trigger, its controller may decline.
  Otherwise they choose an X they can cover from their current graveyard.
  Exile the chosen cards together. Their combined mana value is a
  minimum check, so exceeding it does not increase X.
- [Murders at Karlov Manor release notes](https://magic.wizards.com/en/news/feature/murders-at-karlov-manor-release-notes),
  Incinerator of the Guilty. Collecting zero is legal, including with
  no cards. It still satisfies the reflexive condition. Declining
  does not. Generic abilities watching evidence collection remain
  unsupported, as they are for evidence collected as a casting cost.
- CR 113.7a, 603.3, 603.12 and 608.2h. The reflexive trigger goes
  onto the stack after the parent ability finishes. It keeps the player
  dealt combat damage and the chosen X. Use the source's last known
  characteristics if it has left. Check the player's current creatures
  and planeswalkers on resolution. Each matching permanent is dealt
  damage once, even if it has both types. Under CR 120.8, zero damage
  generates no damage event.

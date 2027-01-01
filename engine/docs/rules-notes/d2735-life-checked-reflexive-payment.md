# Life check before a reflexive payment (D-2735)

The [Assassin's Creed release notes](https://magic.wizards.com/en/news/feature/assassins-creed-release-notes)
clarify the order of Ezio Auditore da Firenze's damage ability.

1. Combat damage to a player triggers the ability even if that player's
   life is above the threshold. The condition belongs to the payment
   instruction. It is outside the intervening-if position (CR 603.2,
   603.4). The ability is independent of its source (CR 113.7a).
2. On resolution, check the damaged player's life total (CR 608.2h).
   If it qualifies, the ability's controller may pay, including by
   activating mana abilities during resolution (CR 608.2g). Damage to
   a planeswalker, or damage prevented in full, doesn't qualify.
3. Actual payment triggers a separate reflexive ability (CR 603.12).
   Remember the player from the first trigger. There is no target.
   Players can respond normally once the second ability goes onto
   the stack (CR 603.3, 117.3b). Changing that player's life at this
   point doesn't undo the trigger. On resolution the loss instruction
   applies to that player, subject to effects prohibiting loss
   (CR 104.3e, 101.2). A departed player can't lose again (CR 800.4).

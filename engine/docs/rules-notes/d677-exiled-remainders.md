# D-677. Delayed triggers for unplayed cards

[CR 400.7, 603.4, 603.7b–c, 608.2a, 608.2c, 614.6](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)

* The end step is the next one. Test whether any of the remembered
  objects remain in exile both at that step and on resolution.
  Consume the one-shot listener at that step even when none remain.
* The permission to play a card is independent of the delayed trigger.
  Casting an instant with the trigger on the stack changes which cards
  remain. Returning a card to exile never revives its old identity.
* Move those still present together. A count of cards put into a
  graveyard this way includes only actual graveyard arrivals after
  replacement effects. Create the resulting tokens in one instruction.

# D-2173 — Remember the player enchanted at draw time

[CR 121.1–2](d113-each-player-draws.md), 303.4, 603.2c and
614.6. The player attached to the Aura must actually draw a card.
Each draw is a separate occurrence, even when a single instruction
draws several cards. Replacement events that do not draw are
ineligible. The ability does not target the player or reveal the card.

CR 109.5, 113.7a and 608.2c. Store the drawing player in the trigger.
Keep that player distinct from the trigger's controller. If the Aura
leaves or changes attachments before resolution, the trigger still
uses the original player. When that player also controls the Aura,
the loss and gain are separate events in the prescribed order.
See [the August 2019 rulings](https://mtg.wtf/card/c19/16/Curse-of-Fools-Wisdom).

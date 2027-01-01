# D-1193 Return the permanent that dealt damage

See CR 109.2, 113.7a, 120.9, 400.3, 400.7, 603.2c and 608.2h, [D-597](d597-destroy-dealer.md) and [the damage trigger notes](d121-damage.md).

- Actual combat and noncombat damage to the controller can trigger an ability for each source. A permanent's ability may still deal damage after that permanent has left. A snapshot of its battlefield characteristics permits this test. A spell on the stack or a card in a hand does not qualify.
- Identify the source by the permanent's identity at the damage event. The instruction has no target, so shroud cannot prevent a return. A change of control does not change the owner who receives the card.
- A source that has left before resolution cannot be returned. A new permanent represented by the same card is a different object. Normal zone-change replacements and triggers still apply.

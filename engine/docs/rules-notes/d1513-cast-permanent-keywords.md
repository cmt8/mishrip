# D-1513. Static keyword grants if a permanent was cast

See CR 400.7d, 509.1, 613.1f, 702.10, 702.21, 701.14 and [D-125](d125-qualified-statics.md).

- When a permanent's own continuous ability grants keywords if it was cast, use the casting information of the spell that became that permanent. A change of controller does not change the answer. Returning to the battlefield without casting makes a new object with no such information. A copy put on the stack without being cast does not inherit the grant.
- Evaluate the grant in the normal layer walk. Haste and the granted ward ability disappear if the grant no longer applies. Ward uses its ordinary targeting trigger.
- An independent attack trigger can have the creature fight one target creature controlled by the defending player. The same defender applies to attacks on that player's planeswalker. Only accept repeated target counts on the trigger when they agree with the single mandatory target on the fight instruction.

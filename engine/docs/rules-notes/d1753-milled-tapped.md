# D-1753 — Count players who lost and put any number of milled cards onto the battlefield tapped

CR 104.3–5, 613.4c and 800.4. A permanent's current power and
toughness bonus counts every player who has lost this game, including
those who left before it entered. The game retains each seat's loss
status. Unlike D-1618, losing life alone has no effect on this count.

CR 603.2, 608.2c–d and 701.17. Combat damage supplies the actual damage
amount, including if power changes or the damaged player leaves before
resolution. The optional instruction requires milling the full amount
(D-286). If skipped, there are no milled cards to select. Otherwise choose
any number from the qualifying cards, including zero or more than 255.
Older cards never qualify. Use the public destinations after replacements
(D-1366) and put the chosen group onto the battlefield tapped in one
batch under the resolving controller, without consuming a land play.

D-250 correction for Rampant Frogantua. At pinned Forge revision 3d5c95b,
ChangeZoneEffect.java lines 997, 1157 and 1165 use ChangeNum as the maximum
even with AnyNumber. Counting only lands in the graveyard would exclude
lands milled into exile. Bound the choice by the number remembered and
retain the type and identity filters. Review again if either input changes.

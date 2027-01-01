# D-1168 Count remembered cards that reached a graveyard

CR 400.7, 400.7j, 608.2h, 701.17a–c and 614.6 (2026-11-06). Mill as many cards as possible and follow the new objects, including cards whose moves were redirected. For “creature cards put into a graveyard this way”, check the new objects’ actual zones and their current characteristics there. Tokens are not cards (CR 111.6). Cards already in the graveyard contribute nothing. The check applies to the complete group, even when several players mill at once.

Forge uses `Remembered$Valid Creature.inZoneGraveyard`. Allow the unmodified Card or one card type in a chain that remembers and clears its own results. Unsupported conjunctions, mixed destinations and new filter vocabulary remain blocked. See `forge_graveyard_count`.

# D-1849 Returning commanders from the command zone and graveyard

CR 400.3, 608.2c and 903.3. One instruction can move a player’s commanders from two public zones. Read the physical commander designation and owner on each object. This includes both partners, and excludes other players’ commanders and undesignated cards.

CR 903.9b. Each commander moving into its owner’s hand has a separate replacement choice. Collect the choices before completing the group move. A subsequent shuffle includes the cards still in that player’s graveyard and takes place even if no cards remain (CR 701.24d).

`forge_commanders_to_hand` exercises every combination of two replacement choices, saving between them, owner and zone exclusions, an empty shuffle, and unsupported origin or destination changes.

# D-1459. Search for an artifact, shuffle, then determine its destination

CR 603.5, 701.23. The controller decides whether to search as the
trigger resolves. They can fail to find a card with the specified
quality. A found card is revealed. Declining the search skips the
shuffle, while searching and not finding an artifact still shuffles.

CR 701.24b, 701.20, 608.2h. Exclude the found card from the shuffle
and then check if the trigger controller controls a permanent with
the stated creature type. Include a noncreature Kindred with that
subtype. Use the current battlefield, including any type changes or
lost permanents since the trigger. The found card goes into hand
when the condition holds. Otherwise place it on top without a zone
change. A search replacement may leave no card to place.

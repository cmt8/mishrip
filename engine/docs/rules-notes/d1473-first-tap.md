# D-1473. The first time each permanent becomes tapped this turn

CR 603.2c, 603.2e, 701.26a. Entry tapped is a status. Only a
change from untapped to tapped is a tap event. Track each object
separately, including simultaneous taps, attack declarations,
costs, mana abilities and effects. Clear the history at the start
of every turn, including on phased-out permanents.

CR 603.4, 603.10. Test the trigger and the controller of that
object at the event. Whether that event was its first tap is a
historical fact. An intervening untap or a new controller does
not make some later tap the first. Track it even if no creature or
ability is present yet. See the [Marvel Super Heroes release notes](https://magic.wizards.com/en/news/feature/marvel-super-heroes-release-notes)
on Captain America, Living Legend.

CR 400.7, 611.3a. A zone change creates a new permanent. A
reference to the old one does not follow it back. A granted
ability belongs to the permanent receiving it.

# D-703 — Choose a permanent of each type, then sacrifice the rest

See [CR 101.4, 205.2, 608.2d, 701.21](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [War of the Spark release notes](https://magic.wizards.com/en/news/feature/war-spark-release-notes-2019-04-19)
for Liliana, Dreadhorde General.

* When each player chooses, handle players in APNAP order. Finish
  all choices by one before asking the next. The permanents are
  public, so later choosers can see the earlier choices.
* A choice is mandatory for every applicable type represented.
  One permanent can be chosen for multiple types. It can also be
  chosen for only one, keeping a different permanent for another.
  A permanent counts once when determining which ones survive.
* Check the scope of a choice separately from the scope of the
  sacrifice. An artifact land can be chosen as the artifact if
  the choice covers all permanents, even when only nonlands can be
  sacrificed. A nonland choice excludes that same artifact land.
* Sacrifice all unchosen permanents in scope simultaneously. The
  instructions do not target the permanents.

Forge ChooseCardEffect uses ChooseEach and ControlledByPlayer.
RepeatEach can instead make the spell controller choose for
each player. SacrificeAll uses nonChosenCard or !IsRemembered.

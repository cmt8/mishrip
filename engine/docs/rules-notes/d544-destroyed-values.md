# D-544 — Copying or counting a destroyed creature

Rules effective November 6, 2026. See
[CR 107.1, 700.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[destruction](701-regenerate.md), [copying a departed object](d229-copy-departed.md),
[the destruction ruling](https://mtg.wtf/card/klr/104/Noxious-Gearhulk)
and [the death ruling](https://mtg.wtf/card/sld/1755/Saw-in-Half).

* CR 701.8, 614.6. Track the target's actual move through
  replacements. An indestructible or regenerated creature was
  not destroyed. A creature destroyed but moved to exile instead
  was destroyed. It did not die under CR 700.4.
* CR 608.2h, 707.2, 707.9. Record both the layered characteristics
  of that object and its copiable values immediately before the
  move. Its last controller creates the copies. Base power and
  toughness use the creature's final power and toughness, including
  counters and temporary modifiers. These counters and modifiers
  are not themselves copied. An exception setting base power and
  toughness displaces an ability defining them.
* CR 107.1a–b. Round each half upward separately. Preserve signed
  results when setting power and toughness. For example, half
  of −3 rounded upward is −1. Life gain cannot be negative.
* CR 111.7, 704.4. A token that dies can still supply last known
  values during resolution before it ceases to exist.

Forge DestroyEffect.java remembers the previous characteristics
only when destruction succeeds. A death condition additionally
requires the graveyard destination of the actual move.

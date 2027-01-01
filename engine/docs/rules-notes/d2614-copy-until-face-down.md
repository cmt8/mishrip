# D-2614. Copying another creature until this permanent turns face down

[CR 110.5, 400.7, 504.1, 611.2a, 613.2, 614.12, 616.1c, 702.37, 707.2–5, 707.9a, 708.8, 708.11](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Vesuvan Shapeshifter rulings](https://mtg.wtf/card/c19/101/Vesuvan-Shapeshifter).

- Choosing a model on entry or while turning face up is optional,
  happens during that event and does not target. Other creature
  permanents are eligible regardless of controller. Copy the object's
  current copiable values. Subsequent changes to the model are irrelevant.
- On entry, apply relevant replacement effects of the chosen model and
  detect enters triggers using the resulting permanent. Turning face up
  is a status change on the same object. Apply any as-turned-up effects
  of the model, then detect turn-up triggers. Entry effects and triggers
  do not repeat.
- The additional optional upkeep trigger is part of the copy's copiable
  values. The duration of this copy effect is separate. A later copy
  of this permanent receives the trigger, but gains no independent
  permission to turn face up. Determine its actual turn-up options from
  its own restored face.
- The original copy effect ends when that permanent turns face down.
  Preserve unrelated effects still within their duration, even if a
  newer copy hides the one that just expired. Keep counters, attachments
  and the object's identity. A later zone change creates a new object.

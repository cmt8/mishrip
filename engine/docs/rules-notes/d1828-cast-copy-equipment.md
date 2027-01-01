# D-1828 Copy a cast spell once and count Equipment on its host

[CR 301.5, 608.2h, 613.1, 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[D-125](d125-qualified-statics.md) and [copies](707-copies.md).

- The triggered ability refers to its source spell. A copy put onto the
  stack is not cast. A copy of a permanent spell becomes a token on
  resolution. Countering the original after casting it leaves the trigger
  and its copy of the last known spell independent of that original.
- Count each permanent that is Equipment in the current layer view and is
  attached to this same creature. The granting Equipment counts if it
  still qualifies. Ownership and control do not matter. Ordinary Auras
  and Equipment on other permanents do not count. Re-evaluate after an
  attachment changes.
- `forge_equipment_cast_copy` covers both routes to the battlefield,
  countering the original, save/resume, moving the attachments and
  unsupported counts and contexts.
  The optional copy also supports a new target after another creature
  dies. Direct creation of a token copy remains a separate instruction.

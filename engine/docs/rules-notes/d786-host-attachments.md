# D-786 — Bonuses for attachments on the same creature

[CR 301.5, 303.4 and 613.4c](d140-attachment-counts.md),
[counts for each recipient](d392-affected-counts.md) and
[ward](d089-ward-dig-until.md).

* Identify the equipped or enchanted creature as the affected
  object. Count matching Auras and Equipment currently attached to
  that creature, regardless of controller. Include the source itself
  when it matches. A single object satisfying the alternatives still
  counts once.
* Use current subtypes at layer 7c. Recompute after an attachment
  moves. A granted ward ability in layer 6 belongs to the same
  recipient and follows changes of host independently.
* Forge CardProperty interprets AttachedTo by checking a property
  of the host. For a bonus granted to that same creature, lower
  EquippedBy or EnchantedBy to a count for each recipient. Reject
  a mismatched relationship, a restricted attachment, or extra
  arithmetic. When the script adds two counts, require the text
  to describe a single bonus per Aura and Equipment.

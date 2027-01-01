# D-1601 Attach one Equipment after one or more enter

See [private looks and attachment](d1048-attachment-dig.md) and
[CR 109.2, 301.5, 400.7, 603.12, 608.2c–d, 614.6, 701.3 and 702.16](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
effective 2026-11-06.

- Only the resolving ability’s controller looks. Unchosen cards stay
  private and go to the bottom in random order. Check which of the
  chosen cards actually entered as Equipment after replacements.
- One or more such entrants cause one reflexive trigger. Finish the
  original resolution before that trigger goes on the stack. Other
  triggers can be ordered with it and players may respond.
- The controller of the reflexive trigger may attach one of the same
  objects to a creature of the stated type they currently control.
  The words “one of them” do not require continued control of the
  Equipment. Forge adds a YouCtrl filter for that choice, so require
  Oracle confirmation of this wording. Reentry makes a new object.
- Neither choice targets. Protection can prevent attachment, shroud
  cannot. No equip ability is activated or equip cost paid.

Tests in `crates/harness/tests/forge_reflexive_equipment.rs`.

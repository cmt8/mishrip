# D-1614 Resolve optional behold costs on entry triggers

See [CR 701.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
CR 111.2, 113.7a, 205.3, 603.3a, 603.5, 608.2c–d, 614.16, 701.20
and [behold with exile](d1558-behold-exile.md).

- An optional cost on a triggered ability is paid when it resolves.
  Use the trigger’s controller even if its source has since moved.
- To behold a particular creature type, the player may reveal a
  matching card from their hand or choose a matching permanent they
  control. Use current characteristics including changeling. These
  choices do not target, tap or move anything.
- Only the controller sees the available choices. Reveal only the
  chosen hand card. A battlefield choice needs no reveal.
- Declining, including when nothing qualifies, creates nothing.
  Successful payment uses the normal token creation and entry rules.
  Further changes to the source on a different entry trigger follow
  the printed duration, including a temporary additional subtype.

Tests in `crates/harness/tests/forge_behold_for_token.rs`.

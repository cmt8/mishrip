# D-2240 — Casting the first exiled nonland below a land count

Use the [November 6, 2026 Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Avatar release notes for Solstice Revelations](https://magic.wizards.com/en/news/feature/avatar-the-last-airbender-release-notes).

* Exile from the library one card at a time (CR 406.3, 608.2c). Only
  an actual nonland arrival in exile stops the search. Earlier lands
  remain there. The hand fallback follows that one object, not any
  later incarnation (CR 400.7). Exhausting the library produces no
  match (CR 609.3).
* The official text compares the proposed spell's mana value strictly
  against the number of Mountains. The source script instead uses an
  inclusive comparison. Require matching rules text for the strict
  bound and a complete, matching play and fallback sequence. Count
  current subtypes under the caster's control, including nonbasic
  lands (CR 205.3i, 305.6, 613.1d). A zero count permits no cast, even
  of a spell with mana value zero.
* Test the proposed spell face (CR 202.3, 601.3e, 712.8b). Cast during
  resolution without priority (CR 608.2g). Normal prohibitions and
  mandatory additional costs still apply, and a free X is zero
  (CR 101.2, 118.9, 107.3b). A decline or an ineligible spell puts
  the still-exiled match in hand. Flashback on the source spell uses
  its ordinary independent resolution and exile path (CR 702.34).

The pinned Forge input and bulk Oracle wording were checked together.
Only that exact pair corrects the one comparison from inclusive to
strict through the D-250 reviewed import path. Changed inputs and an
uncorrected ordinary import must remain blocked.

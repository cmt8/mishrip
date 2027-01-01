# D-617 — Which player controls a returning card

Comprehensive Rules effective November 6, 2026.
[CR 108.1, 108.3, 110.2](d250-reviewed-imports.md),
[CR 110.2a, 608.2h](608.2h-its-controller-that-player.md),
[CR 400.7, 603.7c](d589-exile-return.md).

- Controlling a permanent does not make that player its owner.
  A return explicitly under its owner's control can give an
  opponent back a stolen permanent. Returning under your control
  instead uses the returning ability's controller.
- A target limited to another creature you own can include a
  stolen creature. A card from your graveyard belongs to you.
  Check ownership when selecting targets and again on resolution.
- A creature card's mana value in the graveyard is public and
  can supply the later life-loss instruction on return.
- The D-250 importer requires the exact reviewed source and
  independently checked Oracle wording for a field correction.
  Changed input or absent wording keeps the script blocked.

Invented games in the harness test forge_return_control.rs.

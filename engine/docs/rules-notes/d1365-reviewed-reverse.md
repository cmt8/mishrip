# D-1365 — Reviewed returns from a transforming Saga

[CR 108.1, 110.2a, 113.7a, 400.7j, 603.3a, 608.2c, 707.10, 712.11, 715.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [D-250](d250-reviewed-imports.md) and [D-1129](d1129-implicit-return-control.md).

- The final chapter instructs its controller to exile this Saga,
  then return that card. With no explicit controller clause it
  returns under the chapter controller's control. A later change
  of control of the Saga cannot change who performs this action.
  Use the new object in exile and return its front face by default.
- The activation on the other face specifies the owner's control
  and a transformed return. Preserve both instructions and the
  front of the original script.
- For an exact D-250 back-face correction, verify the whole script
  and both Oracle texts, with a single NUL separator to distinguish
  the two faces. Reject embedded NULs or changes to the front
  definition. All other checks still run on both faces.
- A spell that copies itself for prior commander casts without an
  instruction to retarget has no new target choice. D-1022 applies
  to the newly supported reveal instruction as well.

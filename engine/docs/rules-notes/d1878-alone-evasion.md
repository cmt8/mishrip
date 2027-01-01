# D-1878 Check the attached creature's companion attackers at block time

CR 506.5, 509.1b, 611.3b, 701.50 (2026-11-06).

The restriction is considered for an attacker. If it is the current attached
creature, checking that no other creature is attacking is equivalent to counting
exactly one attacking creature. This includes attackers against other players
and covers creatures that leave combat after declaration.

The paired filters must agree on the attachment and require zero other
attackers. A separately granted combat-damage trigger still belongs to the
creature. Its controller connives even if someone else controls the Aura.

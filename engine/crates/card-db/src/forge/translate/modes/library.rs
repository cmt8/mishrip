//! Looking at cards with a single Dig instruction.

use super::super::{ExileChoice, Tx};
use super::{ModeInput, ModeMatch};
use card_model::{Effect, Mode, TargetFilter};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn initial_library(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        self.private_link_mode(input)?;
        self.marked_exile_mode(input)?;
        let record = |name: &str| self.records.iter().find(|(n, _)| n == name).map(|(_, r)| r);
        if triggered
            && !priced_mode
            && root == "DB"
            && !self.in_delayed
            && !self.in_effect
            && self.granting == 0
            && first.head() == Some(("DB", "Dig"))
            && first.get("DestinationZone") == Some("Exile")
            && let Some((_, link)) = first
                .get("SubAbility")
                .and_then(record)
                .and_then(|r| r.get("StaticAbilities"))
                .and_then(|v| v.split_once(','))
            && record(link.trim())
                .and_then(|a| a.get("AddKeyword"))
                .is_some_and(|k| k.starts_with("Affinity:"))
        {
            let mode = self.exile_with_affinity(first);
            if mode.is_none() {
                self.block("Dig:unsupported linked affinity permission");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "Dig"))
            && first.get("ExileFaceDown").is_none()
            && first.get("Defined") == Some("TriggeredTarget")
            && first.get("DestinationZone") == Some("Exile")
            && first
                .get("SubAbility")
                .and_then(record)
                .and_then(|r| r.get("EffectOwner"))
                == Some("TriggeredSourceController")
        {
            let mode = self.dealer_exile_play(first);
            if mode.is_none() {
                self.block("Dig:unsupported permission for the damage source's controller");
            }
            return Break(mode);
        }
        // CR 608.2d. The caster chooses among the actual cards
        // exiled by this targeted mode, independent of their owner.
        if !triggered
            && !priced_mode
            && root == "DB"
            && self.in_spell
            && first.head() == Some(("DB", "Dig"))
            && first.get("ValidTgts") == Some("Opponent")
            && first.get("DestinationZone") == Some("Exile")
            && first.get("SubAbility").is_some_and(|k| {
                self.records.iter().any(|(key, r)| {
                    key == k
                        && r.head() == Some(("DB", "ChooseCard"))
                        && r.get("ChoiceZone") == Some("Exile")
                })
            })
        {
            let Some(effects) = self.one_exiled_permission(first, ExileChoice::Opponent) else {
                self.block("Dig:unsupported choice from an opponent's exiled cards");
                return Break(None);
            };
            return Break(Some(Mode {
                targets: vec![TargetFilter::Opponent],
                groups: Vec::new(),
                effect: Effect::Seq(effects),
            }));
        }
        Continue(())
    }

    pub(super) fn linked_library(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "Dig"))
            && first.get("Defined") == Some("TriggeredTargets")
        {
            let result = self.damaged_opponent_exiles(first);
            if result.is_none() {
                self.block("Dig:unsupported damaged player group");
            }
            return Break(result);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "Dig"))
            && first.get("Defined") == Some("Targeted")
            && first.get("ValidTgts") == Some("Opponent")
            && first.get("DestinationZone") == Some("Exile")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.get("RememberObjects") == Some("RememberedCard"))
            })
        {
            let result = self.free_linked_spell(first);
            if result.is_none() {
                self.block("Dig:unsupported linked spell permission");
            }
            return Break(result);
        }
        Continue(())
    }

    pub(super) fn remaining_library(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !triggered
            && !priced_mode
            && self.in_spell
            && root == "SP"
            && first.head() == Some(("SP", "Dig"))
            && first.get("DestinationZone") == Some("Exile")
            && first.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(key, r)| {
                    key == next
                        && r.head() == Some(("DB", "ChangeZone"))
                        && r.get("ChangeType") == Some("Land.IsRemembered")
                        && r.get("SubAbility").is_some()
                })
            })
        {
            let mode = self.exiled_spell_types(first);
            if mode.is_none() {
                self.block("Dig:unsupported type-limited play permissions");
            }
            return Break(mode);
        }
        if !priced_mode
            && ((triggered && root == "DB") || (!triggered && root == "AB"))
            && first.head() == Some((root, "Dig"))
            && first.get("DestinationZone") == Some("Exile")
            && first.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(key, r)| {
                    key == next
                        && r.head() == Some(("DB", "Effect"))
                        && r.get("Triggers").is_some()
                        && r.get("StaticAbilities").is_some()
                })
            })
        {
            let mode = self.exile_choice(first);
            if mode.is_none() {
                self.block("Dig:unsupported single-use play permission");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && self.trig.is_player("TriggeredTarget")
            && first.head() == Some(("DB", "Dig"))
            && first.get("Defined") == Some("TriggeredTarget")
            && first.get("DestinationZone") == Some("Exile")
            && first.get("SubAbility").is_some_and(|sub| {
                self.records.iter().any(|(name, r)| {
                    name == sub
                        && r.head() == Some(("DB", "Play"))
                        && r.get("ForgetPlayed").is_some()
                })
            })
        {
            let mode = self.cast_or_token(first);
            if mode.is_none() {
                self.block("Dig:unsupported cast and token condition");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && self.trig.is_player("TriggeredTarget")
            && first.head() == Some(("DB", "Dig"))
            && first.get("Defined") == Some("TriggeredTarget")
            && first.get("DestinationZone") == Some("Exile")
            && first.get("SubAbility").is_some_and(|sub| {
                self.records
                    .iter()
                    .any(|(name, r)| name == sub && r.head() == Some(("DB", "ChooseCard")))
            })
        {
            let mode = self.entry_from_exiled_top(first);
            if mode.is_none() {
                self.block("Dig:unsupported permanent choice from the exiled group");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "Dig"))
            && first.get("Defined") == Some("Opponent.IsCorrupted")
        {
            let mode = self.corrupted_private_exile(first);
            if mode.is_none() {
                self.block("Dig:unsupported corrupted exile permission");
            }
            return Break(mode);
        }
        self.combat_dig_mode(input)?;
        if triggered
            && !priced_mode
            && root == "DB"
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && self.granting == 0
            && !self.optional_trigger
            && first.head() == Some(("DB", "Dig"))
            && first.get("DestinationZone") == Some("Library")
            && first.get("RememberChanged") == Some("True")
            && first.get("SubAbility").is_some_and(|key| {
                self.records
                    .iter()
                    .any(|(name, r)| name == key && r.head() == Some(("DB", "GainLife")))
            })
        {
            let mode = self.revealed_creature_life(first);
            if mode.is_none() {
                self.block("Dig:unsupported reveal and life instructions");
            }
            return Break(mode);
        }
        if !priced_mode
            && ((triggered
                && root == "DB"
                && first.head() == Some(("DB", "Dig"))
                && first.get("DestinationZone") == Some("Battlefield"))
                || (!triggered
                    && root == "AB"
                    && first.head() == Some(("AB", "Dig"))
                    && first.get("DestinationZone") == Some("Hand")
                    && first.get("Planeswalker") == Some("True")))
            && first.get("RememberChanged") == Some("True")
            && first.get("SubAbility").is_some_and(|key| {
                self.records.iter().any(|(name, r)| {
                    name == key
                        && r.get("DB") == Some("Dig")
                        && r.get("DestinationZone") == Some("Library")
                })
            })
        {
            let mode = self.reveal_or_bottom(first);
            if mode.is_none() {
                self.block("Dig:unsupported optional bottom after a reveal");
            }
            return Break(mode);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "Dig"))
            && first.get("ValidTgts") == Some("Opponent")
            && first.get("DestinationZone") == Some("Exile")
            && first.get("SubAbility").is_some_and(|key| {
                self.records
                    .iter()
                    .any(|(name, r)| name == key && r.get("AtRandom") == Some("True"))
            })
        {
            let mode = self.exile_top_and_random(first);
            if mode.is_none() {
                self.block("Dig:unsupported top and random exile");
            }
            return Break(mode);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "Dig"))
            && first.get("ChangeValid") == Some("Equipment")
            && first.get("SubAbility").is_some_and(|key| {
                self.records
                    .iter()
                    .any(|(name, r)| name == key && r.get("DB") == Some("ImmediateTrigger"))
            })
        {
            let mode = self.dig_reflexive_equipment(first);
            if mode.is_none() {
                self.block("Dig:unsupported reflexive Equipment attachment");
            }
            return Break(mode);
        }
        if !priced_mode
            && ((triggered && root == "DB") || (!triggered && self.in_spell && root == "SP"))
            && first.head() == Some((root, "Dig"))
            && first.get("DestinationZone") == Some("Battlefield")
            && first.get("SubAbility").is_some_and(|key| {
                self.records
                    .iter()
                    .any(|(name, r)| name == key && r.get("DB") == Some("ChooseCard"))
            })
        {
            let mode = self.dig_attachment(first);
            if mode.is_none() {
                self.block("Dig:unsupported follow-up creature choice");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && self.in_spell
            && root == "SP"
            && first.head() == Some(("SP", "Dig"))
            && first.get("PrimaryPrompt").is_some()
            && first.get("DestinationZone") == Some("Library")
        {
            let mode = self.dig_entry_counters(first);
            if mode.is_none() {
                self.block("Dig:unsupported conditional entry counters");
            }
            return Break(mode);
        }
        if !priced_mode
            && ((triggered && root == "DB") || (!triggered && self.in_spell && root == "SP"))
            && first.head() == Some((root, "Dig"))
            && first.get("ExileFaceDown") == Some("True")
            && first.get("WithMayLook").is_some()
            && (first.get("ValidTgts").is_some()
                || triggered && first.get("Defined") == Some("ActivePlayer"))
        {
            let mode = self.private_dig(first);
            if mode.is_none() {
                self.block("Dig:unsupported private exile and play");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "AB"
            && first.head() == Some(("AB", "Dig"))
            && first.get("DestinationZone") == Some("Exile")
            && first.get("RememberChanged") == Some("True")
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(key, r)| {
                    key == name
                        && r.head() == Some(("DB", "ChangeZone"))
                        && r.get("Origin") == Some("Exile")
                        && r.get("Destination") == Some("Battlefield")
                        && r.get("ChangeNum").is_some_and(|n| {
                            self.face
                                .svars
                                .get(n)
                                .is_some_and(|v| v.starts_with("Count$ValidExile "))
                        })
                })
            })
        {
            let mode = self.put_any_exiled(first);
            if mode.is_none() {
                self.block("Dig:unsupported optional entry from exiled group");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && self.in_spell
            && root == "SP"
            && first.head() == Some(("SP", "Dig"))
            && first.get("Defined").is_none()
            && first.get("ValidTgts").is_none()
            && first.get("ExileFaceDown") == Some("True")
            && first.get("WithMayLook") == Some("True")
            && first.get("ChangeNum") == Some("All")
        {
            let mode = self.controlled_private_dig(first);
            if mode.is_none() {
                self.block("Dig:unsupported conditional private play grant");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "AB"
            && first.head() == Some(("AB", "Dig"))
            && first.get("Defined") == Some("You")
            && first.get("ExileFaceDown") == Some("True")
            && first.get("WithMayLook").is_some()
        {
            let mode = self.own_private_dig(first);
            if mode.is_none() {
                self.block("Dig:unsupported private creature spell permission");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "AB"
            && first.head() == Some(("AB", "Dig"))
            && first.get("Imprint") == Some("True")
            && first.get("SubAbility").is_some_and(|s| {
                self.records
                    .iter()
                    .any(|(key, r)| key == s && r.get("RememberPlayed").is_some())
            })
        {
            let parsed = self.cast_or_damage(first);
            if parsed.is_none() {
                self.block("Dig:unsupported cast or damage chain");
            }
            return Break(parsed);
        }
        if !triggered
            && root == "SP"
            && !priced_mode
            && first.head() == Some(("SP", "Dig"))
            && first.get("ExileFaceDown") == Some("True")
            && self
                .records
                .iter()
                .any(|(_, r)| r.head() == Some(("DB", "TwoPiles")))
        {
            let mode = self.fixed_exile_piles(first);
            if mode.is_none() {
                self.block("TwoPiles:unsupported face-down exile groups");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "Dig"))
            && first.get("SkipReorder") == Some("True")
            && first.get("RememberChanged") == Some("True")
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "Dig"))
                        && r.get("ChangeValid") == Some("Land")
                })
            })
        {
            let mode = self.look_then_lands(first);
            if mode.is_none() {
                self.block("Dig:unsupported hand then land selection");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn combat_dig_mode(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if triggered
            && !priced_mode
            && root == "DB"
            && self.trig.combat_source
            && ((first.head() == Some(("DB", "Dig")) && first.get("ExileFaceDown") == Some("True"))
                || first.head() == Some(("DB", "Token"))
                    && first.get("SubAbility").is_some_and(|sub| {
                        self.records.iter().any(|(key, r)| {
                            key == sub
                                && r.head() == Some(("DB", "Dig"))
                                && r.get("ExileFaceDown") == Some("True")
                        })
                    }))
        {
            let mode = self.combat_private_dig(first);
            if mode.is_none() {
                self.block("Dig:unsupported private combat exile");
            }
            return Break(mode);
        }
        Continue(())
    }
}

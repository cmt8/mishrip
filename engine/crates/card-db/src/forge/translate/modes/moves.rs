//! Zone changes, including returns, linked cards, permissions and searches.

use super::super::{Record, Tx, require_fields};
use super::{ModeInput, ModeMatch};
use card_model::{
    ActivationZone, Amount, CardDest, CardType, CardZone, Effect, Mode, ObjRef, Picker, PlayerRef,
    Selector, TargetFilter, Who,
};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn initial_moves(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && !self.in_trigger
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && first.head() == Some(("SP", "ChangeZone"))
            && first.get("ValidTgts") == Some("Creature")
            && first.get("TargetMin") == Some("0")
            && first
                .get("TargetMax")
                .is_some_and(|name| self.svar(name) == Some("Count$Valid Creature"))
            && first.get("Destination") == Some("Exile")
            && first.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(key, r)| {
                    key == next
                        && r.head() == Some(("DB", "DelayedTrigger"))
                        && r.get("RememberObjects") == Some("RememberedLKI")
                })
            })
        {
            let mode = self.group_return_and_prevent(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported delayed creature group");
            }
            return Break(mode);
        }
        if triggered
            && self.in_trigger
            && !priced_mode
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && root == "DB"
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("ValidTgts") == Some("Card.OwnedBy TriggeredTarget")
            && first.get("TargetMax").is_some()
            && first.get("RememberChanged") == Some("True")
        {
            let mode = self.damaged_graveyard(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported exile after damage");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && !self.in_trigger
            && !self.in_effect
            && self.granting == 0
            && !self.in_delayed
            && first.head() == Some(("SP", "ChangeZone"))
            && self.has_mana_conversion(first)
        {
            let mode = self.exile_with_conversion(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported exile spending permission");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "AB"
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.permanent()
            && self.from_zone == ActivationZone::Battlefield
            && first.head() == Some(("AB", "ChangeZone"))
            && first.get("Origin") == Some("Graveyard")
            && first.get("Destination") == Some("Exile")
            && first.get("TargetMax").is_some()
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "Mana")))
            })
        {
            let mode = self.exile_targets_for_mana(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported graveyard exile for mana");
            }
            return Break(mode);
        }
        self.marked_exile_mode(input)?;
        if triggered
            && root == "DB"
            && !priced_mode
            && !self.in_effect
            && !self.in_delayed
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("Origin") == Some("Library")
            && first.get("Destination") == Some("Library")
            && first.get("ChangeType") == Some("Artifact")
            && first.get("RememberChanged") == Some("True")
        {
            let mode = self.artifact_then_check_control(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported artifact search branches");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn linked_moves(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !triggered
            && !priced_mode
            && !self.in_effect
            && !self.in_delayed
            && root == "SP"
            && first.head() == Some(("SP", "ChangeZone"))
            && matches!(
                first.get("Origin"),
                Some("Graveyard,Library" | "Library,Graveyard")
            )
            && first.get("Destination") == Some("Library")
            && first.get("ChangeType") == Some("Card")
        {
            let result = self.search_exile_rest(first);
            if result.is_none() {
                self.block("ChangeZone:unsupported combined search and exile");
            }
            return Break(result);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "ChangeZone"))
            && first.get("Origin") == Some("Graveyard")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(key, r)| key == name && r.get("AttachedTo") == Some("ParentTarget"))
            })
        {
            let result = self.return_with_attachments(first);
            if result.is_none() {
                self.block("ChangeZone:unsupported attachment targets");
            }
            return Break(result);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("Duration") == Some("UntilHostLeavesPlay")
            && first.get("ChangeType").is_some()
            && first.get("ChangeNum").is_some()
        {
            let mode = self.exile_entry_group(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported temporary exile group");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && first.head() == Some(("SP", "ChangeZone"))
            && first.get("ValidTgts") == Some("Creature.YouCtrl")
            && first.get("RememberTargets") == Some("True")
            && first.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(n, r)| {
                    n == next
                        && r.get("ForgetOtherRemembered") == Some("True")
                        && r.get("RememberChanged") == Some("True")
                        && r.get("Origin") == Some("Exile")
                        && r.get("Destination") == Some("Battlefield")
                })
            })
        {
            let result = self.return_type_draw(first);
            if result.is_none() {
                self.block("ChangeZone:unsupported return condition");
            }
            return Break(result);
        }
        if !priced_mode
            && !triggered
            && root == "AB"
            && self.granting == 0
            && !self.in_effect
            && !self.in_delayed
            && first.head() == Some(("AB", "ChangeZone"))
            && first.get("Chooser") == Some("Targeted")
            && first.get("Planeswalker") == Some("True")
            && first.get("ChangeType") == Some("Permanent.TargetedPlayerCtrl")
        {
            let mode = self.return_then_shuffle(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported return or subsequent shuffle");
            }
            return Break(mode);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && self.permanent()
            && self.granting == 0
            && !self.in_delayed
            && !self.in_effect
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("RememberChanged") == Some("True")
            && first.get("Defined") == Some("Self")
            && first.get("SubAbility").is_some_and(|key| {
                self.records.iter().any(|(name, r)| {
                    name == key
                        && r.head() == Some(("DB", "GainLife"))
                        && r.get("ConditionPresent") == Some("Card.Self")
                })
            })
        {
            let mode = self.exile_self_for_life(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported self-exile life condition");
            }
            return Break(mode);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && self.trig.entered
            && self.trig.it_is_this
            && self.granting == 0
            && !self.in_effect
            && !self.in_delayed
            && first.head() == Some(("DB", "ChangeZone"))
            && first
                .get("ValidTgts")
                .is_some_and(|s| s.starts_with("Creature.OppCtrl+powerGT"))
            && first
                .get("SubAbility")
                .and_then(|k| self.sub(k))
                .and_then(|r| r.get("Gains"))
                == Some("TargetedCardColor")
        {
            let result = self.exile_then_protect(first);
            if result.is_none() {
                self.block("Protection:unsupported target colors");
            }
            return Break(result);
        }
        if !priced_mode
            && !self.in_effect
            && !self.in_delayed
            && self.permanent()
            && triggered
            && root == "DB"
            && self.granting == 0
            && self.trig.died
            && self.optional_trigger
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("Defined") == Some("Imprinted")
            && first.get("Origin") == Some("Exile")
            && first.get("Destination") == Some("Graveyard")
        {
            let mode = self.replace_death_link(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported death link replacement");
            }
            return Break(mode);
        }
        if !priced_mode
            && !self.in_effect
            && !self.in_delayed
            && self.permanent()
            && !triggered
            && root == "AB"
            && self.from_zone == ActivationZone::Battlefield
            && self.granting == 0
            && Self::previous_play_effect(first)
        {
            let mode = self.play_latest_exile(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported duration on the last exile");
            }
            return Break(mode);
        }
        if !priced_mode
            && !self.in_effect
            && !self.in_delayed
            && self.permanent()
            && !triggered
            && root == "AB"
            && self.from_zone == ActivationZone::Battlefield
            && self.granting == 0
            && Self::linked_token_choice(first)
        {
            let mode = self.linked_tokens(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported linked token choice");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && self.trig.died
            && self.trig.host_left
            && self.enchant.is_some()
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("ForgetOtherRemembered") == Some("True")
            && first.get("Defined") == Some("TriggeredNewCardLKICopy")
        {
            let mode = self.delayed_aura_return(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported delayed Aura return");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "AB"
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.permanent()
            && self.from_zone == ActivationZone::Battlefield
            && first.head() == Some(("AB", "ChangeZone"))
            && let Some(name) = first.get("SubAbility")
            && self.records.iter().any(|(n, effect)| {
                n == name
                    && effect.head() == Some(("DB", "Effect"))
                    && effect.get("ImprintCards") == Some("ThisTargetedCard")
                    && effect.get("Triggers").is_some()
            })
        {
            let Some(effect) = self.sub(name) else {
                return Break(None);
            };
            let result = self.exile_until_target_leaves(first, effect);
            if result.is_none() {
                self.block("ChangeZone:unsupported duration on another target");
            }
            return Break(result);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("Origin") == Some("Battlefield")
            && first.get("Destination") == Some("Exile")
            && let Some(name) = first.get("SubAbility")
            && self.records.iter().any(|(n, effect)| {
                n == name
                    && effect.get("EffectOwner") == Some("TargetedOwner")
                    && (effect.get("StaticAbilities").is_some() || effect.get("Triggers").is_some())
            })
        {
            let Some(effect) = self.sub(name) else {
                return Break(None);
            };
            if effect.get("Triggers").is_some() {
                let result = self.exile_until_monarch(first, effect);
                if result.is_none() {
                    self.block("ChangeZone:unsupported exile duration");
                }
                return Break(result);
            }
            let result = self.exile_for_owner_cast(first, effect);
            if result.is_none() {
                self.block("ChangeZone:unsupported owner cast permission");
            }
            return Break(result);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("Origin") == Some("Graveyard")
            && first.get("Destination") == Some("Exile")
            && first.get("ValidTgts").is_some()
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.get("ExileOnMoved") == Some("Exile"))
            })
        {
            let result = self.cast_exiled_with_replacement(first);
            if result.is_none() {
                self.block("ChangeZone:unsupported exiled spell replacement");
            }
            return Break(result);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("Origin") == Some("Graveyard")
            && first.get("Destination") == Some("Exile")
            && first.get("ValidTgts").is_some()
            && first.get("Imprint") == Some("True")
            && first.get("SubAbility").is_some()
        {
            let result = if first.get("TargetMin") == Some("0") {
                self.exile_for_paid_copy(first)
            } else {
                self.exile_graveyard_to_play(first)
            };
            if result.is_none() {
                self.block("ChangeZone:unsupported imprinted graveyard permission");
            }
            return Break(result);
        }
        Continue(())
    }

    pub(super) fn remaining_moves(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && matches!((triggered, root), (true, "DB") | (false, "SP"))
            && first.head() == Some((root, "ChangeZone"))
            && (first.get("MaxTotalTargetCMC").is_some()
                || first.get("MaxTotalTargetPower").is_some())
            && first.get("Origin") == Some("Graveyard")
        {
            let mode = self.graveyard_total_limit(first, root);
            if mode.is_none() {
                self.block(if first.get("MaxTotalTargetPower").is_some() {
                    "ChangeZone:unsupported total power limit"
                } else {
                    "ChangeZone:unsupported total mana value limit"
                });
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && self.in_spell
            && root == "SP"
            && first.head() == Some(("SP", "ChangeZone"))
            && first.get("DefinedPlayer") == Some("Targeted")
            && first.get("ValidTgts") == Some("Player")
            && first.get("Origin") == Some("Library")
            && first.get("TargetMax").is_some()
        {
            let mode = self.targeted_searches(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported targeted library searches");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "AB"
            && first.head() == Some(("AB", "ChangeZone"))
            && first.get("Origin") == Some("Library")
            && first.get("DefinedPlayer") == Some("Player")
            && first.get("Imprint").is_some()
        {
            let mode = self.search_each_and_cast(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported multi-library cast");
            }
            return Break(mode);
        }
        if !priced_mode
            && ((triggered && root == "DB") || (!triggered && self.in_spell && root == "SP"))
            && first.head() == Some((root, "ChangeZone"))
            && first.get("Origin") == Some("Library")
            && first.get("ExileFaceDown") == Some("True")
            && first.get("SubAbility").is_some_and(|key| {
                self.records
                    .iter()
                    .any(|(n, r)| n == key && r.head() == Some(("DB", "Effect")))
            })
        {
            let mode = self.search_exile_play(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported face-down search permission");
            }
            return Break(mode);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("Origin") == Some("Graveyard")
            && first.get("Attacking").is_some()
            && first.get("RememberChanged").is_some()
        {
            let mode = self.returning_attacker(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported attacking return or granted ability");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("RememberLKI") == Some("True")
            && first.get("SubAbility").is_some_and(|key| {
                self.records.iter().any(|(n, r)| {
                    n == key && r.get("RememberObjects") == Some("RememberedLKI & RememberedOwner")
                })
            })
        {
            let mode = self.returned_name_restriction(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported returned name restriction");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && self.in_spell
            && first.head() == Some(("SP", "ChangeZone"))
            && first.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(key, r)| {
                    key == next
                        && r.head() == Some(("DB", "CopyPermanent"))
                        && r.get("Controller") == Some("NonRememberedController")
                })
            })
        {
            let mode = self.exile_then_copies(first);
            if mode.is_none() {
                self.block("CopyPermanent:missing last controller or unsupported exile chain");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && self.in_spell
            && first.head() == Some(("SP", "ChangeZone"))
            && first.get("RememberLKI") == Some("True")
            && first.get("Imprint") == Some("True")
            && let Some(mode) = self.return_and_draw_for_subtype(first)
        {
            return Break(Some(mode));
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && self.in_spell
            && first.head() == Some(("SP", "ChangeZone"))
            && first.get("RememberLKI") == Some("True")
            && first.get("ValidTgts") == Some("Creature.YouDontCtrl")
            && let Some(mode) = self.lands_after_exile(first, false)
        {
            return Break(Some(mode));
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && self.in_spell
            && first.head() == Some(("SP", "ChangeZone"))
            && first.get("Origin") == Some("Graveyard")
            && first.get("Destination") == Some("Exile")
            && first.get("RememberChanged") == Some("True")
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "PumpAll"))
                        && r.get("SubAbility").is_some_and(|effect| {
                            self.records
                                .iter()
                                .any(|(n, r)| n == effect && r.get("Triggers").is_some())
                        })
                })
            })
        {
            let mode = self.combat_exile_copies(first);
            if mode.is_none() {
                self.block("Play:unsupported combat copy trigger");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && self.in_spell
            && self.copies_exiled_targets(first)
        {
            let mode = self.graveyard_copies(first, false);
            if mode.is_none() {
                self.block("Play:unsupported copies of exiled graveyard cards");
            }
            return Break(mode);
        }
        self.moved_target_mode(input)?;
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && first.head() == Some(("SP", "ChangeZone"))
            && first.get("TargetsForEachPlayer").is_some()
            && first.get("Destination") == Some("Exile")
            && first.get("RememberLKI").is_some()
        {
            let mode = self.cloak_for_exile(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported compensation for exiled permanents");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && first.head() == Some(("SP", "ChangeZone"))
            && first.get("TargetsForEachPlayer").is_some()
            && first.get("Destination") == Some("Library")
            && first.get("RememberLKI").is_some()
        {
            let mode = self.shuffle_each_then_cast(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported per-player shuffle and cast");
            }
            return Break(mode);
        }
        if root == "SP"
            && !triggered
            && !priced_mode
            && first.head() == Some(("SP", "ChangeZone"))
            && first.get("Origin") == Some("Library")
            && first.get("Destination") == Some("Library")
            && first.get("SubAbility").is_some_and(|key| {
                self.records.iter().any(|(name, r)| {
                    name == key && matches!(r.get("Chooser"), Some("Targeted" | "Opponent"))
                })
            })
        {
            let mode = self.divide_search(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported division of search results");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("Destination") == Some("Exile")
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "DelayedTrigger"))
                        && r.get("Execute").is_some_and(|exec| {
                            self.records
                                .iter()
                                .any(|(key, body)| key == exec && body.get("Imprint").is_some())
                        })
                })
            })
        {
            let parsed = self.delayed_entry_counter(first);
            if parsed.is_none() {
                self.block("DelayedTrigger:unsupported use of returned card");
            }
            return Break(parsed);
        }
        if triggered
            && root == "DB"
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("Origin") == Some("Battlefield")
            && first.get("Destination") == Some("Exile")
            && first.get("RememberChanged") == Some("True")
            && self
                .oracle_says("put both cards onto the battlefield under your control, then shuffle")
        {
            let parsed = self.exile_and_search(first);
            if parsed.is_none() {
                self.block("ChangeZone:unsupported linked exile and search");
            }
            return Break(parsed);
        }
        self.suspend_mode(input)?;
        if triggered
            && self.trig.spell
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("Defined") == Some("TriggeredCardLKICopy")
            && first.get("Origin") == Some("Stack")
            && first.get("Imprint").is_some()
        {
            let mode = self.exile_spell_for_shared_type(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported exile and spell-type search");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "ChangeZone"))
            && first.get("RememberSearcher").is_some()
        {
            let mode = self.own_search_trigger(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported search trigger");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "ChangeZone"))
            && first.get("Origin") == Some("Library")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.get("RememberSearcher").is_some())
            })
        {
            let mode = self.offer_land_search(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported search offer");
            }
            return Break(mode);
        }
        // D-1870. The only reader of this search is the copy
        // instruction immediately following it, on this activation.
        if root == "AB"
            && !triggered
            && !priced_mode
            && first.head() == Some(("AB", "ChangeZone"))
            && first.get("Origin") == Some("Library")
            && first.get("RememberChanged") == Some("True")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "Clone")))
            })
        {
            let result = self.copy_found_card(first);
            if result.is_none() {
                self.block("ChangeZone:unsupported copy of a searched card");
            }
            return Break(result);
        }
        Continue(())
    }

    pub(super) fn marked_exile_mode(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !triggered
            && !priced_mode
            && root == "AB"
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.permanent()
            && self.from_zone == ActivationZone::Battlefield
            && (first.head() == Some(("AB", "Dig")) && first.get("ExileWithCounters").is_some()
                || first.head() == Some(("AB", "ChangeZone"))
                    && first.get("Origin") == Some("Exile")
                    && first
                        .get("ChangeType")
                        .is_some_and(|s| s.starts_with("Card.YouOwn+counters_GE1_")))
        {
            let mode = self.marked_exile_activation(first);
            if mode.is_none() {
                self.block("exile:unsupported marked-card instruction");
            }
            return Break(mode);
        }
        Continue(())
    }

    /// D-649. A search for each of the affected player's exiled
    /// creatures. Forge allows failure to find via Optional here, but
    /// the search itself and the shuffle are mandatory.
    pub(in super::super) fn lands_after_exile(
        &mut self,
        first: &'a Record,
        all: bool,
    ) -> Option<Mode> {
        use card_model::{CardDest, CardZone};
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("ValidTgts", "Creature.YouDontCtrl"),
                ("RememberLKI", "True"),
                ("SubAbility", next),
            ],
        )?;
        let repeat = self.sub(next)?;
        let step = repeat.get("RepeatSubAbility")?;
        let finish = repeat.get("SubAbility")?;
        require_fields(
            repeat,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("RepeatSubAbility", step),
                ("SubAbility", finish),
            ],
        )?;
        let find = self.sub(step)?;
        let count = find.get("ChangeNum")?;
        require_fields(
            find,
            &[
                ("DB", "ChangeZone"),
                ("Optional", "True"),
                ("Origin", "Library"),
                ("Destination", "Battlefield"),
                ("Tapped", "True"),
                ("ChangeType", "Land.Basic"),
                ("ChangeNum", count),
                ("DefinedPlayer", "Player.IsRemembered"),
                ("ConditionCheckSVar", count),
                ("ConditionSVarCompare", "GE1"),
            ],
        )?;
        if self.svar(count)? != "RememberedLKI$Valid Card.RememberedPlayerCtrl" {
            return None;
        }
        require_fields(
            self.sub(finish)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let cards = vec![Selector {
            types: vec![CardType::Creature],
            controller: Who::Opponent,
            ..Selector::default()
        }];
        let (targets, moved) = if all {
            (
                Vec::new(),
                Effect::MoveAll {
                    stat: None,
                    from: CardZone::Battlefield,
                    whose: PlayerRef::Each,
                    cards,
                    to: CardDest::Exile,
                    shuffle: false,
                    random_bottom: false,
                    controller: None,
                },
            )
        } else {
            (
                vec![TargetFilter::Permanent(cards)],
                Effect::Exile {
                    what: ObjRef::Target(0),
                },
            )
        };
        Some(Mode {
            targets,
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(moved)),
                Effect::SearchForExiledCreatures,
            ]),
        })
    }

    /// D-962. Forge clears its list before inserting the newly exiled
    /// card. Check both guards but perform the rules-text order so a
    /// replacement or trigger sees the old cards leave second.
    fn replace_death_link(&mut self, first: &'a Record) -> Option<Mode> {
        let clean = first.get("SubAbility")?;
        let guard = [
            ("ConditionPresent", "Card.inRealZone Graveyard"),
            ("ConditionDefined", "TriggeredNewCardLKICopy"),
            ("ConditionCompare", "EQ1"),
        ];
        let mut fields = vec![
            ("DB", "ChangeZone"),
            ("Origin", "Exile"),
            ("Destination", "Graveyard"),
            ("Defined", "Imprinted"),
            ("SubAbility", clean),
        ];
        fields.extend(guard);
        require_fields(first, &fields)?;
        let clean = self.sub(clean)?;
        let exile = clean.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "Cleanup"),
            ("ClearImprinted", "True"),
            ("SubAbility", exile),
        ];
        fields.extend(guard);
        require_fields(clean, &fields)?;
        require_fields(
            self.sub(exile)?,
            &[
                ("DB", "ChangeZone"),
                ("Imprint", "True"),
                ("Origin", "Graveyard"),
                ("Destination", "Exile"),
                ("Defined", "TriggeredNewCardLKICopy"),
            ],
        )?;
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::IfDone {
                first: Box::new(Effect::Imprint(Box::new(Effect::Exile {
                    what: ObjRef::EventGraveyardCard,
                }))),
                then: Box::new(Effect::LinkedOthersToGraveyards),
            },
        })
    }

    /// CR 608.2b,h. The first target supplies colors after the exile.
    fn exile_then_protect(&mut self, first: &'a Record) -> Option<Mode> {
        let targets = first.get("ValidTgts")?;
        let x = targets.strip_prefix("Creature.OppCtrl+powerGT")?;
        if self.svar(x) != Some("Count$CardPower") {
            return None;
        }
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("ValidTgts", targets),
                ("SubAbility", next),
            ],
        )?;
        let protection = self.sub(next)?;
        let valid = protection.get("ValidCards")?;
        require_fields(
            protection,
            &[
                ("DB", "ProtectionAll"),
                ("ValidCards", valid),
                ("Gains", "TargetedCardColor"),
            ],
        )?;
        let affected = self.permanent_selector(valid)?;
        if !affected.simple_branch() {
            return None;
        }
        Some(Mode {
            targets: vec![TargetFilter::OpposingCreatureWithGreaterPower],
            groups: Vec::new(),
            effect: Effect::ExileThenProtect(affected),
        })
    }

    // D-1293. Choose any number of other permanents on resolution.
    fn exile_entry_group(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.trig.entered
            || !self.trig.it_is_this
            || self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.permanent()
        {
            return None;
        }
        let filter = first.get("ChangeType")?;
        let max = first.get("ChangeNum")?;
        if self.svar(max)? != format!("Count$Valid {filter}") {
            return None;
        }
        let mut fields = vec![
            ("DB", "ChangeZone"),
            ("Origin", "Battlefield"),
            ("Destination", "Exile"),
            ("Hidden", "True"),
            ("ChangeType", filter),
            ("ChangeNum", max),
            ("Duration", "UntilHostLeavesPlay"),
        ];
        let (sel, reward) = match filter {
            "Permanent.Other+nonLand+YouCtrl" => {
                let next = first.get("SubAbility")?;
                fields.extend([("RememberLKI", "True"), ("SubAbility", next)]);
                let make = self.sub(next)?;
                let key = make.get("TokenScript")?;
                let n = make.get("TokenAmount")?;
                let clear = make.get("SubAbility")?;
                require_fields(
                    make,
                    &[
                        ("DB", "Token"),
                        ("TokenAmount", n),
                        ("TokenScript", key),
                        ("SubAbility", clear),
                    ],
                )?;
                if self.svar(n)? != "Remembered$Amount" {
                    return None;
                }
                require_fields(
                    self.sub(clear)?,
                    &[("DB", "Cleanup"), ("ClearRemembered", "True")],
                )?;
                self.ordinary_token(key);
                (
                    Selector {
                        controller: Who::You,
                        other: true,
                        not_types: vec![CardType::Land],
                        ..Selector::default()
                    },
                    Some(key),
                )
            }
            "Creature.nonAngel+YouCtrl" => (
                Selector {
                    controller: Who::You,
                    types: vec![CardType::Creature],
                    not_subtypes: vec!["Angel".into()],
                    ..Selector::default()
                },
                None,
            ),
            "Creature.!token+Other+YouCtrl" => (
                Selector {
                    controller: Who::You,
                    other: true,
                    types: vec![CardType::Creature],
                    token: Some(false),
                    ..Selector::default()
                },
                None,
            ),
            _ => return None,
        };
        require_fields(first, &fields)?;
        let choose = Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Battlefield,
            cards: vec![sel.clone()],
            count: Amount::Count(sel),
            must: false,
            to: CardDest::Exile,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: Some(card_model::CardSelectionRule::ExileUntilSourceLeaves),
            by: card_model::Picker::Owner,
            shown: card_model::HandShown::No,
            from_all: false,
            gain_control: false,
            search_also: Vec::new(),
        };
        let effect = if let Some(token) = reward {
            Effect::Seq(vec![
                Effect::Note(Box::new(choose)),
                Effect::CreateToken {
                    token: token.into(),
                    count: Amount::Noted(Vec::new()),
                    who: PlayerRef::You,
                },
            ])
        } else {
            choose
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        })
    }

    /// D-1459. Two complementary branches consume the same find.
    fn artifact_then_check_control(&mut self, first: &'a Record) -> Option<Mode> {
        let check = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Library"),
                ("ChangeType", "Artifact"),
                ("ChangeNum", "1"),
                ("Reveal", "True"),
                ("RememberChanged", "True"),
                ("SubAbility", check),
            ],
        )?;
        let hand = self.sub(check)?;
        let expr = hand.get("ConditionCheckSVar")?;
        let other = hand.get("SubAbility")?;
        require_fields(
            hand,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Hand"),
                ("Defined", "Remembered"),
                ("ConditionCheckSVar", expr),
                ("SubAbility", other),
            ],
        )?;
        let top = self.sub(other)?;
        let done = top.get("SubAbility")?;
        require_fields(
            top,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Library"),
                ("Defined", "Remembered"),
                ("ConditionCheckSVar", expr),
                ("ConditionSVarCompare", "LE0"),
                ("LibraryPosition", "0"),
                ("SubAbility", done),
            ],
        )?;
        require_fields(
            self.sub(done)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let kind = card_model::CreatureType::named(
            self.svar(expr)?
                .strip_prefix("Count$Valid Card.")?
                .strip_suffix("+YouCtrl")?,
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ChooseCards {
                who: PlayerRef::You,
                from: CardZone::Library,
                cards: vec![self.selector("Artifact")?],
                count: Amount::Fixed(1),
                must: false,
                to: CardDest::LibraryTop,
                reveal: true,
                shuffle: true,
                optional: false,
                share_land_type: false,
                selection: Some(card_model::CardSelectionRule::HandIfControl(kind)),
                by: Picker::Owner,
                shown: card_model::HandShown::No,
                search_also: Vec::new(),
                from_all: false,
                gain_control: false,
            },
        })
    }
}

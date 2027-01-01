//! Recognize complete trigger forms in order, including forms that stop with a diagnostic.

use super::super::{Record, Tx};
use super::TriggerRows;
use card_model::Condition;
use core::ops::ControlFlow::{self, Break, Continue};

impl<'a> Tx<'a> {
    fn triggered_keywords(
        &mut self,
        line: usize,
        rec: &'a Record,
        out: &mut TriggerRows<'a>,
    ) -> ControlFlow<()> {
        if let Some(exec) = rec.get("Execute")
            && self.records.iter().any(|(name, r)| {
                name == exec
                    && r.head() == Some(("AB", "ImmediateTrigger"))
                    && r.get("Cost") == Some("CollectEvidence<X>")
            })
        {
            if let Some(ability) = self.evidence_after_damage(rec, exec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:unsupported variable evidence trigger");
            }
            return Break(());
        }
        if rec.get("Mode") == Some("Drawn")
            && rec.get("ForReveal").is_some()
            && rec.get("OptionalDecider").is_none()
            && let Some(exec) = rec.get("Execute")
        {
            if let Some(abilities) = self.first_draw_reveal(rec, exec) {
                out.extend(abilities.into_iter().map(|a| (line, exec, a)));
            } else {
                self.block("trig:unsupported first draw reveal or linked effect");
            }
            return Break(());
        }
        if let Some(exec) = rec.get("Execute")
            && self
                .records
                .iter()
                .any(|(name, row)| name == exec && row.get("DB") == Some("PutSticker"))
        {
            if let Some(ability) = self.name_sticker_trigger(rec, exec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:unsupported sticker placement or reward");
            }
            return Break(());
        }

        Continue(())
    }

    fn triggered_event_cards(
        &mut self,
        line: usize,
        rec: &'a Record,
        out: &mut TriggerRows<'a>,
    ) -> ControlFlow<()> {
        if rec.get("Mode") == Some("ChangesZone")
            && let Some(exec) = rec.get("Execute")
            && self.records.iter().any(|(key, r)| {
                key == exec && r.get("ValidTgts") == Some("Creature.Other+sameName")
            })
        {
            if let Some(ability) = self.destroy_namesake(rec, exec) {
                out.push((line, exec, ability));
            } else {
                self.block(
                    "trig:expected a granted entry trigger with one optional namesake target",
                );
            }
            return Break(());
        }
        if rec.get("Mode") == Some("CounterAddedOnce")
            && let Some(exec) = rec.get("Execute")
            && self.records.iter().any(|(key, r)| {
                key == exec && r.get("ChangeType") == Some("Creature.ExiledWithSource")
            })
        {
            if let Some(ability) = self.linked_counter_entry(rec, exec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:expected mandatory linked creature entry, haste and sacrifice");
            }
            return Break(());
        }
        if rec.get("Mode") == Some("SpellCast")
            && let Some(exec) = rec.get("Execute")
            && self.records.iter().any(|(key, r)| {
                key == exec
                    && r.get("Defined") == Some("TriggeredSpellAbilityTargets")
                    && r.get("ConditionDefined") == Some("TriggeredSpellAbility")
            })
        {
            if let Some(ability) = self.copy_another_spell_target(rec, exec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:expected matching spell targets and copy condition");
            }
            return Break(());
        }
        if rec.get("Mode") == Some("AttackersDeclared")
            && let Some(exec) = rec.get("Execute")
            && self.records.iter().any(|(name, r)| {
                name == exec
                    && r.head() == Some(("DB", "Dig"))
                    && r.get("DigNum")
                        .and_then(|n| self.face.svars.get(n))
                        .is_some_and(|x| x == "TriggeredPlayersAttackedTarget$Amount")
            })
        {
            if let Some(ability) = self.attack_exile_discount(rec, exec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:unsupported exile discount and permission for attacked players");
            }
            return Break(());
        }
        if rec.get("Mode") == Some("AttackersDeclared")
            && rec.get("AttackedTarget") == Some("Player")
            && let Some(exec) = rec.get("Execute")
            && self.records.iter().any(|(name, r)| {
                name == exec && r.get("Defined") == Some("TriggeredAttackedTarget & You")
            })
        {
            if let Some(ability) = self.draw_with_attacked_players(rec, exec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:unsupported attacked player group")
            }
            return Break(());
        }
        if matches!(
            rec.get("Mode"),
            Some("SpellCast" | "Milled" | "RingTemptsYou" | "Drawn" | "Proliferate")
        ) && rec.get("TriggerZones") == Some("Graveyard")
            && let Some(exec) = rec.get("Execute")
            && self.records.iter().any(|(key, r)| {
                key == exec
                    && (matches!(r.head(), Some(("DB" | "AB", "ChangeZone")))
                        && r.get("Origin") == Some("Graveyard")
                        || r.head() == Some(("AB", "ImmediateTrigger")))
            })
        {
            if let Some(ability) = self.graveyard_card_return(rec, exec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:unsupported cast, mill, draw, proliferation or temptation graveyard return");
            }
            return Break(());
        }

        Continue(())
    }

    fn attack_and_payment_triggers(
        &mut self,
        line: usize,
        rec: &'a Record,
        out: &mut TriggerRows<'a>,
    ) -> ControlFlow<()> {
        if rec.get("Mode") == Some("Attacks")
            && let Some(exec) = rec.get("Execute")
            && self.records.iter().any(|(key, r)| {
                key == exec
                    && r.head() == Some(("DB", "RepeatEach"))
                    && r.get("RepeatPlayers") == Some("OppNonTriggeredDefender")
            })
        {
            if let Some(ability) = self.copies_for_other_opponents(rec, exec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:unsupported attack copies for other opponents");
            }
            return Break(());
        }
        if rec.get("Mode") == Some("Attacks")
            && let Some(exec) = rec.get("Execute")
            && self.records.iter().any(|(key, r)| {
                key == exec
                    && r.head() == Some(("DB", "ChooseCard"))
                    && r.get("ChoiceZone") == Some("Hand")
                    && r.get("Choices") == Some("Creature.YouOwn")
            })
            && let Some(ability) = self.conditional_hand_attacker(rec, exec)
        {
            out.push((line, exec, ability));
            return Break(());
        }
        if rec.get("Mode") == Some("Attacks")
            && let Some(exec) = rec.get("Execute")
            && self.records.iter().any(|(key, r)| {
                key == exec
                    && r.head() == Some(("AB", "ChangeZone"))
                    && r.get("Origin") == Some("Hand")
                    && r.get("Attacking").is_some()
                    && r.get("RememberChanged").is_some()
                    && r.get("Cost").is_some_and(|c| c.starts_with("Sac<"))
            })
        {
            if let Some(ability) = self.pay_for_hand_attacker(rec, exec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:unsupported paid hand attacker");
            }
            return Break(());
        }
        if rec.get("Mode") == Some("Attacks")
            && let Some(exec) = rec.get("Execute")
            && self.records.iter().any(|(key, r)| {
                key == exec
                    && r.head() == Some(("DB", "ChangeZone"))
                    && r.get("Origin") == Some("Hand")
                    && r.get("DefinedPlayer") == Some("TriggeredDefendingPlayer")
                    && r.get("Attacking").is_some()
            })
        {
            if let Some(ability) = self.borrow_attacker(rec, exec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:unsupported attacker from a defending hand");
            }
            return Break(());
        }
        if rec.get("Mode") == Some("ChangesZone")
            && rec.get("ValidCard") == Some("Card.Self")
            && rec.get("Destination") == Some("Graveyard")
            && let Some(exec) = rec.get("Execute")
            && self.records.iter().any(|(key, r)| {
                key == exec
                    && r.head() == Some(("AB", "ChangeZone"))
                    && r.get("Cost") == Some("X")
                    && r.get("TargetsWithDefinedController").is_some()
            })
        {
            if let Some(ability) = self.paid_graveyard_target(rec, exec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:unsupported payment for graveyard target");
            }
            return Break(());
        }
        if rec.get("Mode") == Some("ChangesZone")
            && let Some(exec) = rec.get("Execute")
            && self.records.iter().any(|(key, r)| {
                key == exec
                    && r.get("AB") == Some("Token")
                    && r.get("Cost").is_some_and(|s| s.starts_with("Behold<"))
            })
        {
            if let Some(ability) = self.behold_for_token(rec, exec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:unsupported behold payment for token");
            }
            return Break(());
        }
        if rec.get("Mode") == Some("Phase")
            && let Some(exec) = rec.get("Execute")
            && self.records.iter().any(|(key, r)| {
                key == exec
                    && r.get("DB") == Some("Effect")
                    && r.get("RememberObjects") == Some("TriggeredPlayer")
                    && r.get("ReplacementEffects").is_some()
                    && r.get("StaticAbilities").is_some()
                    && r.get("ExileOnMoved") == Some("Exile")
            })
        {
            if let Some(ability) = self.next_draw_exile(rec, exec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:unsupported next draw replacement");
            }
            return Break(());
        }
        if rec.get("Mode") == Some("DamageDoneOnce")
            && let Some(exec) = rec.get("Execute")
            && self.records.iter().any(|(key, r)| {
                key == exec
                    && (r.get("Cost") == Some("Sac<1/Card.TriggeredSources>")
                        || r.get("Cost") == Some("Return<1/Card.TriggeredSources>")
                        || r.get("Defined") == Some("TriggeredSources"))
            })
        {
            if let Some(ability) = self.damage_dealers(rec, exec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:DamageDoneOnce unsupported group of sources");
            }
            return Break(());
        }
        if rec.get("Mode") == Some("AttackerUnblocked") && rec.get("TriggerZones") == Some("Exile")
        {
            if let Some((exec, ability)) = self.exiled_attacker(rec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:unsupported unblocked attacker from exile");
            }
            return Break(());
        }
        if rec.get("Mode") == Some("ChangesZone") && rec.get("Phase") == Some("Declare Attackers") {
            if let Some((exec, ability)) = self.reselect_attack(rec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:ChangesZone:unrecognized declare attackers instruction");
            }
            return Break(());
        }

        Continue(())
    }

    fn triggered_zone_links(
        &mut self,
        line: usize,
        rec: &'a Record,
        out: &mut TriggerRows<'a>,
    ) -> ControlFlow<()> {
        let linked = |name: &str| self.records.iter().find(|(n, _)| n == name).map(|(_, r)| r);
        if rec.get("Mode") == Some("AttackersDeclared")
            && rec
                .get("Execute")
                .and_then(linked)
                .filter(|r| r.head() == Some(("DB", "LoseLife")))
                .and_then(|r| r.get("SubAbility"))
                .and_then(linked)
                .and_then(|r| r.get("SubAbility"))
                .and_then(linked)
                .is_some_and(|r| r.head() == Some(("DB", "Meld")))
        {
            if let Some((exec, ability)) = self.meld_attack(rec) {
                out.push((line, exec, ability));
            } else {
                self.block("Meld:unsupported attack sequence");
            }
            return Break(());
        }
        if rec.get("IsPresent2").is_some()
            && rec.get("Mode") == Some("Phase")
            && rec.get("Execute").is_some_and(|s| {
                self.face
                    .svars
                    .get(s)
                    .is_some_and(|v| v.starts_with("DB$ Meld"))
            })
        {
            if let Some((exec, ability)) = self.meld_phase(rec) {
                out.push((line, exec, ability));
            } else {
                self.block("Meld:unsupported phase condition");
            }
            return Break(());
        }
        if matches!(
            rec.get("IsPresent"),
            Some("Card.Self+IsSolved" | "Card.Self+!IsSolved")
        ) || rec.get("IsPresent2") == Some("Card.Self+!IsSolved")
        {
            if let Some((exec, ability)) = self.case_ability(rec) {
                out.push((line, exec, ability));
            } else {
                self.block("Case:unsupported trigger or solve requirement");
            }
            return Break(());
        }
        if let Some((exec, ability)) = self.search_while_behind(rec) {
            out.push((line, exec, ability));
            return Break(());
        }
        if rec.get("Mode") == Some("Unattached") {
            if let Some((exec, ability)) = self.unattached(rec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:Unattached:unsupported event or former host action");
            }
            return Break(());
        }
        if let Some((exec, ability)) = self.graveyard_attachment(rec) {
            out.push((line, exec, ability));
            return Break(());
        }
        if let Some((exec, ability)) = self.return_attachments(rec) {
            out.push((line, exec, ability));
            return Break(());
        }
        if rec.get("TriggerZones") == Some("Exile")
            && matches!(
                rec.get("IsPresent"),
                Some("Card.Self+suspended" | "Card.suspended+Self")
            )
        {
            if let Some((exec, ability)) = self.suspended_counter(rec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:unsupported suspended event or counter instruction");
            }
            return Break(());
        }
        if let Some((exec, ability)) = self.exile_with_land_trigger(rec) {
            out.push((line, exec, ability));
            return Break(());
        }
        if let Some((exec, ability)) = self.granted_upkeep_return(rec) {
            out.push((line, exec, ability));
            return Break(());
        }
        if let Some((exec, ability)) = self.no_counters(rec) {
            out.push((line, exec, ability));
            return Break(());
        }

        Continue(())
    }

    fn triggered_costs_and_damage(
        &mut self,
        line: usize,
        rec: &'a Record,
        out: &mut TriggerRows<'a>,
    ) -> ControlFlow<()> {
        if rec.get("Mode") == Some("AttackersDeclaredOneTarget")
            && rec.get("ValidAttackersAmount") == Some("EQ1")
        {
            if let Some((exec, ability)) = self.lone_attack_modes(rec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:unsupported single attacker per player");
            }
            return Break(());
        }
        if let Some((exec, ability)) = self
            .granted_fight(rec)
            .or_else(|| self.damage_departure_draw(rec))
        {
            out.push((line, exec, ability));
            return Break(());
        }
        if let Some((exec, ability)) = self.noted_life_upkeep(rec) {
            out.push((line, exec, ability));
            return Break(());
        }
        if let Some((exec, ability)) = self.main_phase_mana(rec) {
            out.push((line, exec, ability));
            return Break(());
        }
        if rec.get("Mode") == Some("AbilityTriggered")
            && rec.get("TriggeredOwnAbility") == Some("True")
        {
            if let Some((exec, ability)) = self.copy_creature_trigger(rec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:AbilityTriggered unsupported cause or copy instruction");
            }
            return Break(());
        }
        if rec.get("HasXManaCost").is_some() {
            if let Some((exec, ability)) = self.x_cost_trigger(rec) {
                out.push((line, exec, ability));
            } else {
                self.block("trig:unsupported X mana cost or instruction");
            }
            return Break(());
        }
        if let Some((exec, ability)) = self.dragon_counters_by_color(rec) {
            out.push((line, exec, ability));
            return Break(());
        }
        if let Some((exec, ability)) = self.copy_activation(rec) {
            out.push((line, exec, ability));
            return Break(());
        }
        if let Some((exec, ability)) = self
            .exile_from_dealer(rec)
            .or_else(|| self.sacrifice_for_damage(rec))
            .or_else(|| self.opposing_damage_price(rec))
        {
            out.push((line, exec, ability));
            return Break(());
        }
        if let Some((exec, ability)) = self.host_damage(rec) {
            out.push((line, exec, ability));
            return Break(());
        }
        if let Some((exec, ability)) = self.move_dealer(rec) {
            out.push((line, exec, ability));
            return Break(());
        }
        if let Some((exec, ability)) = self.graveyard_shuffle(rec) {
            out.push((line, exec, ability));
            return Break(());
        }
        if rec.get("Mode") == Some("TapsForMana") && rec.get("Static").is_some() {
            if let Some((exec, a)) = self.mana_trigger(rec) {
                out.push((line, exec, a));
            }
            return Break(());
        }

        Continue(())
    }

    /// A recognized record is terminal even if its action was invalid.
    /// Only a record that matched no handler reaches the general reader.
    pub(super) fn special_trigger(
        &mut self,
        line: usize,
        rec: &'a Record,
        out: &mut TriggerRows<'a>,
    ) -> ControlFlow<(), Option<Condition>> {
        self.triggered_keywords(line, rec, out)?;
        let command = self.command_self_trigger(rec);
        if command.is_some() && rec.get("Secondary") == Some("True") {
            return Break(());
        }
        self.triggered_event_cards(line, rec, out)?;
        self.attack_and_payment_triggers(line, rec, out)?;
        self.triggered_zone_links(line, rec, out)?;
        self.triggered_costs_and_damage(line, rec, out)?;
        Continue(command)
    }
}

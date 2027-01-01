//! Continuous abilities, cost changes and conditions on affected objects.
//! The shared selector and grant readers still own nested records.

mod activated;
mod attacking;
mod blocking;
mod cast_keywords;
mod characteristics;
mod continuous;
mod grants;
mod keyword_prices;
mod mana;
mod modifiers;
mod permanents;
mod players;
mod reductions;
mod restrictions;
mod special;
mod special_prices;
mod stack;
mod subjects;
mod taxes;
mod timing;
mod triggers;
mod zones;

use super::{Rd, Record, Tx, require_fields, spell_blight_x, spell_waterbend_x};
use card_model::{AbilityDef, AffectZone, Affected};
use core::ops::ControlFlow::Break;

/// AffectedZone tracks the recipients. EffectZone tells us where
/// the source functions. Those are independent restrictions.
struct ContinuousScope {
    zones: Option<Vec<AffectZone>>,
    affected: Option<Affected>,
    chosen_word: Option<card_model::ChoiceWord>,
    attached_grant: bool,
    from_graveyard: bool,
}

fn reaches_other_zones(zones: Option<&[AffectZone]>) -> bool {
    zones.is_some_and(|z| z.iter().any(|z| *z != AffectZone::Battlefield))
}

impl<'a> Tx<'a> {
    pub(super) fn static_ability(&mut self, rec: &'a Record, animated: bool) -> Option<AbilityDef> {
        self.nothing = false;
        if let Break(rule) = self.static_characteristics(rec, animated)? {
            return Some(rule);
        }
        if let Break(rule) = self.special_static_rules(rec, animated)? {
            return Some(rule);
        }
        if let Break(rule) = self.printed_keyword_prices(rec, animated)? {
            return Some(rule);
        }
        if let Break(rule) = self.granted_cast_keywords(rec, animated)? {
            return Some(rule);
        }
        if let Break(rule) = self.zone_static_rules(rec, animated)? {
            return Some(rule);
        }
        let mode = rec.get("Mode").unwrap_or("?");
        let rd = Rd::new(rec, format!("static {mode}"));
        // CR 613, 717.2, 722.2. Secondary suppresses repeated
        // descriptions. Check all rules fields normally. Leave copied
        // script variables to the separate AddSVar validation.
        let class_or_station = self.granting == 1
            && (self.face.types.iter().any(|t| t == "Class")
                || (mode == "Continuous"
                    && self.face.keywords.iter().any(|k| k.starts_with("Station:"))));
        if rec.get("Secondary") == Some("True")
            && (class_or_station
                // D-2014. The outer static ability already displays
                // the text of its granted spell reduction.
                || (self.granting == 1
                    && !animated
                    && !self.in_effect
                    && mode == "ReduceCost"
                    && rec.get("Type") == Some("Spell"))
                || (mode == "Continuous"
                    && !animated
                    && !self.in_effect
                    && rec.get("AddSVar").is_none()))
        {
            rd.get("Secondary");
        }
        let out = match mode {
            "CantBeCopied"
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && rec.get("ValidCard") == Some("Card.Self")
                    && rec.get("EffectZone") == Some("Stack") =>
            {
                rd.get("ValidCard");
                rd.get("EffectZone");
                Some(AbilityDef::CantCopyThisSpell)
            }
            "ManaConvert" if !self.in_effect && self.granting == 0 && self.permanent() => {
                self.activation_mana_conversion(&rd)
            }
            "UnspentMana" if !self.in_effect && self.granting == 0 && self.permanent() => {
                self.keep_unspent_rule(&rd)
            }
            // CR 601.3b. Conditional timing is independent of zone.
            "CastWithFlash"
                if !self.in_effect
                    && self.granting == 0
                    && !self.permanent()
                    && rec.get("ValidSA") == Some("Spell.IsTargeting Valid Permanent.YouCtrl") =>
            {
                self.flash_targeting_permanent(&rd)
            }
            // D-864. A casting permission on this Aura, not a
            // battlefield permission for other spells.
            "CastWithFlash"
                if !self.in_effect
                    && self.granting == 0
                    && self.permanent()
                    && rec.get("ValidSA") == Some("Spell.IsTargeting Valid Card.IsCommander") =>
            {
                self.flash_targeting_commander(&rd)
            }
            // D-1472. This is a change to the loyalty payment,
            // independent of the number of allowed activations.
            "RaiseCost"
                if self.permanent()
                    && !self.in_effect
                    && !animated
                    && self.granting == 0
                    && rec.get("ValidSpell") == Some("Activated.Loyalty") =>
            {
                self.loyalty_surcharge(&rd)
            }
            "NumLoyaltyAct" if self.in_effect && self.granting == 1 => {
                self.loyalty_activations_this_turn(&rd)
            }
            // CR 606.3, 611.2c. This timing rule applies to the
            // player's current planeswalkers of a known subtype.
            "CastWithFlash"
                if self.in_effect && rec.get("ValidSA") == Some("Activated.Loyalty") =>
            {
                self.loyalty_subtype_timing(&rd)
            }
            "IgnorePlaneswalkerZeroLoyaltyRule"
                if self.permanent()
                    && !self.in_effect
                    && self.granting == 0
                    && rd.get("ValidCard") == Some("Planeswalker.YouCtrl") =>
            {
                self.keep_zero_loyalty()
            }
            "NumLoyaltyAct" if self.permanent() && !self.in_effect && self.granting == 0 => {
                self.double_loyalty_activation(&rd)
            }
            "CastWithFlash"
                if self.permanent()
                    && !self.in_effect
                    && self.granting == 0
                    && rec.get("ValidSA") == Some("Activated.Loyalty") =>
            {
                self.loyalty_at_instant_speed(&rd)
            }
            "CastWithFlash" | "AlternativeCost"
                if self.permanent()
                    && !self.in_effect
                    && self.granting == 0
                    && rd.rec.get("ValidSA") == Some("Activated.Equip") =>
            {
                self.equip_permissions(&rd, mode)
            }
            "Activations" if rd.rec.get("ValidSA") == Some("Activated.Boast") => {
                self.boast_twice(&rd)
            }
            // D-686. The card is a creature outside the battlefield.
            // This ability is copiable. Its changes are not.
            "Continuous" if rec.get("ExcludeZone") == Some("Battlefield") => {
                self.creature_type_outside_play(&rd, animated)
            }
            // CR 604.3a. A printed, self-only subtype definition
            // works everywhere. Leave conditional and granted changes
            // to the regular continuous-effect path.
            "Continuous"
                if rec.get("CharacteristicDefining") == Some("True")
                    && rec.get("AddType").is_some()
                    && rec.get("SetPower").is_none()
                    && rec.get("SetToughness").is_none() =>
            {
                self.additional_creature_types(&rd, animated)
            }
            "UntapOtherPlayer" => self.untap_out_of_turn(&rd),
            // CR 702.60. Only the caster's spells on the stack.
            "Continuous"
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && self.permanent()
                    && rec.get("AffectedZone") == Some("Stack")
                    && rec
                        .get("AddKeyword")
                        .is_some_and(|k| k.starts_with("Ripple:")) =>
            {
                self.stack_ripple(&rd)
            }
            // CR 702.41. A separate instance on each matching spell.
            "Continuous"
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && self.permanent()
                    && rec.get("AffectedZone") == Some("Stack")
                    && rec
                        .get("AddKeyword")
                        .is_some_and(|k| k.starts_with("Affinity:")) =>
            {
                self.stack_affinity(&rd)
            }
            // CR 611.3, 702.88. Use control at resolution.
            "Continuous"
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && self.permanent()
                    && rec.get("AffectedZone") == Some("Stack")
                    && rec.get("AddKeyword") == Some("Rebound")
                    && rec.get("Affected") == Some("Instant.YouCtrl,Sorcery.YouCtrl") =>
            {
                self.stack_rebound(&rd)
            }
            // CR 702.40a. Both the printed and the emblem grant
            // supply a cast trigger to the actual spell on the stack.
            "Continuous"
                if !animated
                    && rec.get("AffectedZone") == Some("Stack")
                    && rec.get("AddKeyword") == Some("Storm")
                    && ((self.in_effect && self.granting == 1)
                        || (!self.in_effect && self.granting == 0 && self.permanent())) =>
            {
                self.stack_storm(&rd)
            }
            "Continuous"
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && self.permanent()
                    && rec.get("AffectedZone") == Some("Stack")
                    && matches!(
                        rec.get("AddKeyword"),
                        Some("Demonstrate" | "Cascade" | "Cascade & Cascade")
                    ) =>
            {
                self.cast_keyword_grant(&rd)
            }
            "Continuous"
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && self.permanent()
                    && rec.get("AffectedZone") == Some("Stack")
                    && rec.get("Affected")
                        == Some("Card.wasCastByYou+CastSa Spell.ManaFromArtifact")
                    && rec.get("AddKeyword") == Some("Split second") =>
            {
                self.stack_split_second(&rd)
            }
            // CR 601.2a, 702.51, 702.126. Payment grants
            // are read on the proposed spell by the mana planner.
            "Continuous"
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && self.permanent()
                    && rec.get("AffectedZone") == Some("Stack")
                    && matches!(rec.get("AddKeyword"), Some("Improvise" | "Convoke")) =>
            {
                self.stack_payment_keywords(&rd)
            }
            // CR 707.9a. A copy exception can supply this rule.
            "Continuous"
                if !animated
                    && !self.in_effect
                    && self.permanent()
                    && rec.get("Affected") == Some("Creature.sameName+Other")
                    && rec.get("Goad") == Some("True") =>
            {
                self.goad_matching_names(&rd)
            }
            // CR 701.15b. Read the source's power when checking the
            // rule, after applying all changes to characteristics.
            "Continuous"
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && self.permanent()
                    && rec.get("Goad") == Some("True")
                    && let Some(key) = rec
                        .get("Affected")
                        .and_then(|f| f.strip_prefix("Creature.powerLT"))
                        .and_then(|v| v.strip_suffix("+OppCtrl"))
                    && !key.is_empty()
                    && key.chars().all(|c| c.is_ascii_alphabetic())
                    && self.face.svars.get(key).map(String::as_str) == Some("Count$CardPower") =>
            {
                self.goad_smaller_creatures(&rd)
            }
            // Rules about players, and about where cards may be played from.
            "Continuous" if Self::is_player_static(&rd) => self.player_static(&rd),
            // D-570. Only read a publicly revealed card. The
            // condition and the donor filter must agree exactly.
            "Continuous"
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && rec.get("GainsAbilitiesOfZones") == Some("Library")
                    && rec.get("AffectedDefined") == Some("Self") =>
            {
                self.gain_library_activations(&rd)
            }
            "Continuous"
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && Self::imprinted_activated(self.face) =>
            {
                self.gain_imprint_activations(&rd)
            }
            // D-567. Track the cards exiled by the printed
            // graveyard ability on this particular source.
            "Continuous"
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && rec.get("GainsAbilitiesOfZones") == Some("Exile")
                    && rec
                        .get("GainsAbilitiesOf")
                        .is_some_and(|s| s.ends_with(".ExiledWithSource"))
                    && rec.get("Affected").is_some() =>
            {
                self.gain_graveyard_activations(&rd)
            }
            // CR 613.1f, 613.8a. Keep these layer-six transfers
            // separate from effects beginning in earlier layers.
            "Continuous"
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && rec.get("GainsAbilitiesOf").is_some()
                    && rec.get("AffectedDefined") == Some("Self")
                    && matches!(
                        rec.get("GainsAbilitiesOfZones"),
                        None | Some("Battlefield" | "Graveyard")
                    ) =>
            {
                self.gain_activated(&rd)
            }
            // D-576. The same layer 7c adjustment for two subjects,
            // both counted from the controller of this permanent.
            "Continuous"
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && self.enchant == Some("Creature")
                    && rec.get("Affected") == Some("Card.Self,Card.EnchantedBy") =>
            {
                self.paired_aura_bonus(&rd)
            }
            "Continuous" => self.continuous_rule(&rd, animated),
            // CR 609.4, 702.3b. This permission ignores only defender.
            "CanAttackDefender" => self.can_attack_defender(&rd),
            "MinMaxBlocker" => self.blocker_limit(&rd),
            "OptionalAttackCost" if !animated => self.exert_cost(&rd),
            "AssignCombatDamageAsUnblocked" if !self.in_effect => self.assign_as_unblocked(&rd),
            "AssignNoCombatDamage" | "CombatDamageToughness" => {
                self.combat_assignment(&rd, mode == "AssignNoCombatDamage")
            }
            "CantAttack"
                if !self.in_effect
                    && matches!(
                        rec.get("ValidCard"),
                        Some(
                            "Card.Self+attackedLastTurn"
                                | "Creature.Self+attackedLastTurn"
                                | "Creature.attackedLastTurn"
                        )
                    ) =>
            {
                self.forbid_repeat_attacks(&rd)
            }
            // D-1842. The restriction checks the attacker's controller
            // when declaring attackers, without changing the creature.
            "CantAttack"
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && self.permanent()
                    && rec.get("ValidCard")
                        == Some("Creature.ControlledBy Opponent.castSpellThisTurn") =>
            {
                self.attack_after_casting(&rd)
            }
            // CR 508.1c. The relevant hand belongs to the source's
            // controller, even for attacks by an opponent.
            "CantAttack"
                if !self.in_effect
                    && self.granting == 0
                    && rec.get("ValidCard") == Some("Creature.powerGTX") =>
            {
                self.attacker_hand_limit(&rd)
            }
            // Combat restrictions (CR 508.1c, 509.1b). One Forge line may carry several
            // modes ("can't attack or block").
            "CantSacrifice" | "CantExile"
                if !self.in_effect
                    && !animated
                    && self.granting == 0
                    && self.permanent()
                    && rec.get("ValidCause") == Some("Triggered.YouCtrl") =>
            {
                self.forbid_triggered_moves(&rd, mode)
            }
            // D-1805. Resolve the payment context separately from any
            // outer spell or ability currently waiting for mana.
            "CantPayLife" | "CantSacrifice"
                if !self.in_effect
                    && !animated
                    && self.granting == 0
                    && self.permanent()
                    && rec.get("ForCost") == Some("True") =>
            {
                self.forbid_action_cost(&rd, mode)
            }
            // D-1476. The cause is a resolving object. The
            // protected player can still pay their own costs.
            "CantSacrifice"
                if !self.in_effect
                    && !animated
                    && self.granting == 0
                    && self.permanent()
                    && rec.get("ValidCause") == Some("SpellAbility.OppCtrl") =>
            {
                self.forbid_forced_sacrifice(&rd)
            }
            // CR 701.3b, 702.6a. This prohibition applies to the
            // attachment itself, independently of the equip ability.
            "CantAttach"
                if self.equipment
                    && !self.in_effect
                    && !self.in_delayed
                    && !animated
                    && self.granting == 0 =>
            {
                self.equip_minimum_power(&rd)
            }
            "CantSacrifice" if !self.in_effect && self.permanent() => {
                self.forbid_equipped_sacrifice(&rd)
            }
            "CantAttack"
                if self.equipment
                    && !self.in_effect
                    && self.granting == 0
                    && rd.rec.get("ValidCard") == Some("Creature")
                    && rd.rec.get("Target") == Some("Card.Self+AttachedTo Creature") =>
            {
                self.prohibit_attack_on_source(&rd)
            }
            "CantBlock" if rd.rec.get("ValidCard") == Some("Creature.IsGoaded+OppCtrl") => {
                self.prohibit_goaded_blocks(&rd)
            }
            "CantAttack" | "CantBlock" | "CantAttack,CantBlock" => {
                self.restrict_combatants(&rd, mode)
            }
            // CR 508.1c, 509.1b, 802.3a, 802.4b. A limit on
            // the declaration as a whole, not on one creature.
            "AttackRestrict" | "BlockRestrict"
                if !animated && (self.in_effect || self.permanent()) =>
            {
                self.restrict_combat_groups(&rd, mode)
            }
            // D-2105. Restrict both sides to the entire group of
            // creatures the declaring opponent controls.
            "AttackRequirement"
                if self.permanent()
                    && !self.in_effect
                    && self.granting == 0
                    && rd.rec.get("ValidCard") == Some("Creature.OppCtrl")
                    && rd.rec.get("ValidAttacker") == Some("Creature.OppCtrl") =>
            {
                self.require_companions(&rd)
            }
            // CR 508.1d / 509.1c: "[these] attack / block each combat if able" (Forge's
            // `MustAttack` / `MustBlock` modes). A condition uses the game state
            // during this declaration, just like a combat restriction.
            "MustAttack" | "MustBlock" => self.require_attack_or_block(&rd, mode),
            // CR 508.1d, 508.1h: "[these] can't attack [you / you or planeswalkers you
            // control / planeswalkers you control] unless their controller pays {N} for each"
            // (Forge's `CantAttackUnless`: `ValidCard$` the attackers, `Target$` what is
            // attacked — absent: attacking at all —, `Cost$` the cost). A generic amount,
            // a variable counted as the total is determined, or a Phyrexian symbol.
            "CantAttackUnless" => self.attack_requirement_cost(&rd, mode, animated),
            // D-940. Every block by this defender costs the same
            // generic amount. Leave prices restricted to particular
            // attackers or blockers for a weighted payment solver.
            "CantBlockUnless"
                if !animated
                    && !self.in_effect
                    && self.permanent()
                    && rd.rec.get("ValidCard") == Some("Creature") =>
            {
                self.block_requirement_cost(&rd)
            }
            // D-1827. This affects declaration, never the creature's
            // actual keywords or activation costs.
            "CanAttackIfHaste" if !self.in_effect && !animated && self.permanent() => {
                self.attack_with_haste(&rd)
            }
            "ActivateAbilityAsIfHaste" if !self.in_effect && !animated => {
                self.activate_with_haste(&rd)
            }
            // D-559, D-1355. The contribution is qualified by
            // both the ability and the kind of permanent.
            "TapPowerValue"
                if !self.in_effect && !animated && rd.get("ValidCard") == Some("Card.Self") =>
            {
                self.tap_power_bonus(&rd)
            }
            // D-1339. Rule effects follow this controller, not a snapshot of objects.
            "IgnoreLegendRule"
                if self.in_effect
                    && self.granting == 1
                    && !animated
                    && rd.get("ValidCard") == Some("Permanent.YouCtrl") =>
            {
                self.ignore_controlled_legends()
            }
            // D-1341. The restriction belongs to the Aura, not its host.
            "CantTarget"
                if !self.in_effect
                    && self.granting == 0
                    && !animated
                    && self.enchant == Some("Creature")
                    && rd.get("ValidTarget") == Some("Card.EnchantedBy")
                    && rd.get("Activator") == Some("Opponent") =>
            {
                self.protect_enchanted_target()
            }
            // CR 101.1, 704.5j. No ValidCard means every permanent.
            "IgnoreLegendRule" if !self.in_effect && !animated => self.ignore_legend_filter(&rd),
            // CR 701.19c: "[these] can't be regenerated".
            "CantRegenerate" => self.prohibit_regeneration(&rd),
            "CantBlockBy" => self.block_restriction(&rd, animated),
            "AlternativeCost" => self.alternative_cost(&rd),
            // D-1738. Set a minimum on the final cost of every spell.
            "SetCost" if !animated && !self.in_effect && self.permanent() => {
                self.spell_minimum(&rd)
            }
            // CR 601.2f,i. Relative$ True binds the turn count
            // to the caster rather than this permanent's controller.
            "RaiseCost"
                if !animated
                    && !self.in_effect
                    && self.permanent()
                    && rd.rec.get("Relative") == Some("True") =>
            {
                self.prior_spell_tax(&rd)
            }
            "RaiseCost"
                if !animated
                    && (self.in_effect || self.permanent())
                    && rd.rec.get("ValidTarget").is_none()
                    && rd.rec.get("Amount").is_some() =>
            {
                self.taxed_spells(&rd)
            }
            "RaiseCost"
                if !self.in_effect
                    && !animated
                    && self.granting == 0
                    && !self.permanent()
                    && (spell_waterbend_x(self.face) || spell_blight_x(self.face))
                    && self.face.statics.first() == Some(rd.rec) =>
            {
                self.variable_additional_cost(&rd)
            }
            // CR 118.8, 601.2f. The script's X describes the
            // mandatory quantity, without announcing a mana X.
            "RaiseCost"
                if !self.in_effect
                    && !animated
                    && self.permanent()
                    && self.granting == 0
                    && rd.rec.get("Cost").is_some_and(|v| v.starts_with("Sac<X/")) =>
            {
                self.sacrifice_half_for_spell(&rd)
            }
            // D-1558. A mandatory payment from either zone. The
            // corresponding departure ability is checked on the face.
            "RaiseCost"
                if !self.in_effect
                    && !animated
                    && self.permanent()
                    && self.granting == 0
                    && rd
                        .rec
                        .get("Cost")
                        .is_some_and(|c| c.starts_with("BeholdExile<")) =>
            {
                self.behold_additional_cost(&rd)
            }
            // D-887. Cost of a mana ability of this same object.
            "RaiseCost"
                if !self.in_effect
                    && !animated
                    && self.permanent()
                    && self.granting == 0
                    && rd.rec.get("ValidSpell") == Some("Activated.ManaAbility") =>
            {
                self.mana_life_tax(&rd)
            }
            // D-884. Multiple protected objects can satisfy a
            // single instance of the same targeting cost increase.
            "RaiseCost"
                if !self.in_effect
                    && !animated
                    && self.permanent()
                    && rd.rec.get("Amount").is_some()
                    && rd.rec.get("ValidTarget").is_some() =>
            {
                self.tax_target_types(&rd)
            }
            // CR 601.2f. One fixed life increase per matching
            // ability, regardless of how often this spell targets it.
            "RaiseCost" if !self.in_effect && !animated => self.life_for_target(&rd),
            "ReduceCost"
                if matches!(
                    rd.rec.get("ValidSpell"),
                    Some("Static.Plotting" | "Static.Unlock")
                ) && !self.in_effect
                    && !animated
                    && self.permanent() =>
            {
                self.plot_or_unlock_reduction(&rd)
            }
            "ReduceCost"
                if rd.rec.get("ValidCard") == Some("Card.sharesCardTypeWith Imprinted") =>
            {
                self.imprinted_price(&rd, animated)
            }
            "ReduceCost" if rd.rec.get("ValidSpell") == Some("Spell.isCastFaceDown") => {
                self.face_down_reduction(&rd)
            }
            "ReduceCost"
                if rd.rec.get("Type") == Some("Ability")
                    || rd
                        .rec
                        .get("ValidSpell")
                        .is_some_and(|s| s.starts_with("Activated.")) =>
            {
                self.reduce_activations(&rd)
            }
            "OptionalCost"
                if rd
                    .rec
                    .get("Cost")
                    .and_then(Self::printed_optional_cost)
                    .is_some() =>
            {
                self.printed_optional_price(&rd)
            }
            "OptionalCost" if rd.rec.get("ReduceColor").is_some() => self.life_for_color_cost(&rd),
            "ReduceCost"
                if (rd.rec.get("IgnoreGeneric") == Some("True")
                    || (rd.rec.get("IgnoreGeneric").is_none()
                        && rd.rec.get("ValidCard") == Some("Card")
                        && rd.rec.get("Color").is_some()
                        && self.granting == 0))
                    && self.permanent()
                    && !self.in_effect =>
            {
                self.flexible_spell_discount(&rd)
            }
            "ReduceCost"
                if matches!(rd.rec.get("ValidSpell"), Some("Spell.Blitz" | "Spell.Dash"))
                    && rd.rec.get("Amount").is_some_and(|n| {
                        self.face.svars.get(n).map(String::as_str)
                            == Some("Count$TotalCommanderCastFromCommandZone")
                    }) =>
            {
                self.commander_cast_discount(&rd, animated)
            }
            "ReduceCost" if rd.rec.get("ValidSpell") == Some("Spell.Dash") => self.dash_price(&rd),
            "ReduceCost"
                if rec.get("Type") == Some("Spell")
                    && rec.get("Activator") == Some("You")
                    && rec
                        .get("Amount")
                        .and_then(|n| self.svar(n))
                        .is_some_and(|s| {
                            s.starts_with("Count$Valid ")
                                || matches!(
                                    s,
                                    "Count$LifeOppsLostThisTurn"
                                        | "PlayerCountOpponents$CardsDrawn"
                                        | "Count$CardPower"
                                        | "Equipped$CardPower"
                                )
                        })
                    && self.permanent()
                    && !self.in_effect
                    && self.granting == 0 =>
            {
                self.opponent_count_discount(&rd)
            }
            "ReduceCost" => self.reduce_spell_cost(&rd, animated),
            "Panharmonicon" => self.panharmonicon(&rd),
            "IgnoreHexproof"
                if !animated && (self.in_effect || (self.granting == 0 && self.permanent())) =>
            {
                self.ignore_hexproof_rule(&rd)
            }
            "DisableTriggers"
                if !self.in_effect
                    && self.granting == 0
                    && self.permanent()
                    && rd.rec.get("ValidTrigger") == Some("Triggered.Ward") =>
            {
                self.disable_creature_ward(&rd)
            }
            "DisableTriggers"
                if !self.in_effect
                    && self.granting == 0
                    && self.permanent()
                    && rd.rec.get("Destination") == Some("Graveyard") =>
            {
                self.suppress_graveyard_trigger(&rd)
            }
            "DisableTriggers" if !self.in_effect && self.granting == 0 => {
                self.suppress_entry_triggers(&rd)
            }
            // D-1788. A card name applies to every source, wherever
            // its activated ability functions, or to proposed spells.
            "CantBeCast" | "CantBeActivated"
                if self.permanent()
                    && !self.in_effect
                    && !animated
                    && self.granting == 0
                    && rec.get("ValidCard") == Some("Card.NamedCard") =>
            {
                self.chosen_name_prohibition(&rd, mode)
            }
            // D-2017. A moving set of players, independent of
            // whether the permanent's controller is active.
            "CantBeCast" | "CantBeActivated"
                if self.permanent()
                    && !self.in_effect
                    && !animated
                    && self.granting == 0
                    && rec
                        .get(if mode == "CantBeCast" {
                            "Caster"
                        } else {
                            "Activator"
                        })
                        .is_some_and(|who| matches!(who, "Player.!Active" | "You.!Active"))
                    && matches!(rec.get("ValidCard"), None | Some("Card")) =>
            {
                self.own_turn_actions(&rd, mode)
            }
            // D-109: rules about what players may cast and activate, and when.
            // D-888. An all-zones restriction on casting this spell.
            "CantBeCast"
                if !self.in_effect
                    && self.granting == 0
                    && !animated
                    && rec.get("ValidCard") == Some("Card.Self")
                    && rec.get("EffectZone") == Some("All")
                    && matches!(rec.get("SVarCompare"), Some("EQ0" | "LE0" | "LT1"))
                    && rec.get("CheckSVar").and_then(|v| self.svar(v))
                        == Some("Count$LifeOppsLostThisTurn") =>
            {
                self.require_life_loss_to_cast(&rd)
            }
            // D-2280. The rule restricting this card's own origin
            // functions everywhere (CR 113.6f). Check the complete
            // exclusion and the wording, never just a missing zone.
            "CantBeCast"
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && require_fields(
                        rec,
                        &[
                            ("Mode", "CantBeCast"),
                            ("ValidCard", "Card.Self"),
                            ("Origin", "Exile,Hand,Library,Command"),
                            ("EffectZone", "Graveyard,Hand,Library,Command,Stack"),
                        ],
                    )
                    .is_some()
                    && self.oracle_says("from your graveyard, but not from anywhere else") =>
            {
                rd.get("ValidCard");
                rd.get("EffectZone");
                rd.get("Origin");
                Some(AbilityDef::CastOnlyFromYourGraveyard)
            }
            // D-1448. This is the prospective caster, even if
            // someone else owns the card.
            "CantBeCast"
                if !self.in_effect
                    && self.granting == 0
                    && !animated
                    && rec.get("ValidCard") == Some("Card.Self")
                    && rec.get("EffectZone") == Some("All")
                    && rec.get("Caster") == Some("Player.Active")
                    && rec.get("CheckSVar").is_some_and(|v| {
                        v == "Count$YourTurns" || self.svar(v) == Some("Count$YourTurns")
                    }) =>
            {
                self.prohibit_early_turns(&rd)
            }
            "CantBeCast"
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && self.permanent()
                    && rec.get("Caster") == Some("Opponent.attackedWithCreaturesThisTurn") =>
            {
                self.prohibit_after_attack(&rd)
            }
            "CantBeCast" => self.cant_cast(&rd),
            "CastWithFlash" => self.cast_with_flash(&rd),
            "SurveilNum"
                if self.permanent() && !self.in_effect && !animated && self.granting == 0 =>
            {
                self.additional_surveil(&rd, mode)
            }
            "CantDraw" if self.permanent() && !self.in_effect && !animated => {
                self.player_draw_limit(&rd, mode)
            }
            "CantPutCounter"
                if rec.get("ValidPlayer").is_none()
                    && !self.in_effect
                    && self.granting == 0
                    && self.permanent() =>
            {
                self.permanent_counter_limit(&rd)
            }
            "CantPutCounter"
                if rec.get("ValidPlayer").is_some() && !self.in_effect && self.permanent() =>
            {
                self.player_counter_limit(&rd, mode)
            }
            "CantPreventDamage"
                if rd.get("ValidSource") == Some("Spell.Self")
                    && rd.get("EffectZone") == Some("Stack") =>
            {
                self.stack_x_threshold(&rd)
                    .map(AbilityDef::CantPreventDamageAtX)
            }
            "NoCleanupDamage" if self.permanent() && !self.in_effect && self.granting == 0 => {
                self.keep_damage_marked(&rd)
            }
            "CantPreventDamage"
                if self.in_effect
                    && require_fields(rec, &[("Mode", "CantPreventDamage")]).is_some() =>
            {
                Some(AbilityDef::CantPreventDamage(
                    card_model::Unpreventable::All,
                ))
            }
            "WitherDamage"
                if self.permanent()
                    && !animated
                    && !self.in_effect
                    && self.granting == 0
                    && require_fields(rec, &[("Mode", "WitherDamage")]).is_some() =>
            {
                Some(AbilityDef::DamageAsWither)
            }
            "CantPreventDamage" if self.permanent() && !self.in_effect && self.granting == 0 => {
                self.prohibit_damage_prevention(&rd)
            }
            // D-111: "[players] can't gain life", "… can't lose life", "your life total can't
            // change" (CR 119.7, 119.8).
            "CantGainLife" | "CantLoseLife" | "CantChangeLife" => self.cant_change_life(&rd, mode),
            "InfectDamage" if self.permanent() && !self.in_effect && self.granting == 0 => {
                self.nonpositive_infect(&rd)
            }
            m if m.split(',').any(|x| x == "CantBeActivated")
                && m.split(',')
                    .all(|x| matches!(x, "CantAttack" | "CantBlock" | "CantBeActivated")) =>
            {
                self.cant_activate(&rd, m)
            }
            other => {
                self.block(format!("static:{other}"));
                None
            }
        };
        rd.finish(&mut self.blockers);
        out
    }
}

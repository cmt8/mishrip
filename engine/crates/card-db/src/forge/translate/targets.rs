//! Build target slots and variable target groups while reading an effect chain.

use super::{Alt, Chain, Named, Rd, Tx, card_type, color, cost_tokens, merge, merge_bare};
use card_model::{
    Amount, AttachmentFilter, CardType, Effect, Measure, ObjRef, Selector, TargetFilter,
    TargetGroup, Who,
};

impl<'a> Tx<'a> {
    /// Every alternative must carry the same X ceiling (D-1011, D-2196).
    pub(super) fn permanent_x_ceiling(text: &str) -> Option<TargetFilter> {
        let types = text
            .split(',')
            .map(
                |branch| match card_type(branch.trim().strip_suffix(".cmcLEX")?)? {
                    kind @ (CardType::Artifact
                    | CardType::Creature
                    | CardType::Enchantment
                    | CardType::Planeswalker
                    | CardType::Land
                    | CardType::Battle) => Some(kind),
                    _ => None,
                },
            )
            .collect::<Option<Vec<_>>>()?;
        Some(TargetFilter::Permanent(vec![Selector {
            types,
            mana_value_at_most: Some(Box::new(Amount::X)),
            ..Selector::default()
        }]))
    }

    /// `ValidTgts$` of an effect: adds a target slot and returns its index.
    pub(super) fn target(&mut self, rd: &Rd<'a>, chain: &mut Chain, graveyard: bool) -> Option<u8> {
        rd.rec.get("ValidTgts")?;
        // D-952. Price a single exact mana value against the announced
        // energy payment. Card validation checks the target shape too.
        if !self.counted_mana_value
            && self.has_x_cost
            && matches!(rd.rec.head(), Some(("AB", "ChangeZone" | "Destroy")))
            && rd
                .rec
                .get("Cost")
                .is_some_and(|c| cost_tokens(c).contains(&"PayEnergy<X>"))
            && rd
                .rec
                .get("ValidTgts")
                .is_some_and(|v| v.ends_with("+cmcEQX"))
        {
            return self.resolving_filter(|tx| tx.target(rd, chain, graveyard));
        }
        // Explicitly naming exactly this link's targets is redundant on these APIs.
        // Reject mixed player/permanent filters, where the two could disagree.
        let redundant = match (rd.rec.head(), rd.rec.get("Defined")) {
            (Some((_, "Draw")), Some("ThisTargetedPlayer")) => Some(true),
            (Some((_, "Destroy")), Some("ThisTargetedCard")) => Some(false),
            // D-2124. This single link names its own group.
            (Some(("DB", "Animate")), Some("Targeted"))
                if !graveyard
                    && chain.targets.is_empty()
                    && chain.effects.is_empty()
                    && rd.rec.get("Duration") == Some("AsLongAsControl")
                    && rd.rec.get("TargetsForEachPlayer") == Some("True")
                    && rd.rec.get("SubAbility").is_none() =>
            {
                Some(false)
            }
            // D-495, D-2178. Copying or sacrificing can explicitly name
            // the sole target. A later link or a graveyard card is different.
            (Some((_, "CopyPermanent" | "SacrificeAll")), Some("Targeted"))
                if !graveyard
                    && chain.targets.is_empty()
                    && chain.effects.is_empty()
                    && rd.rec.get("TargetMin").is_none()
                    && rd.rec.get("TargetMax").is_none()
                    && rd.rec.get("TgtZone").is_none() =>
            {
                Some(false)
            }
            // D-760. Here the sole target of this chain is also the
            // object the return instruction names explicitly.
            (Some((_, "ChangeZone")), Some("Targeted"))
                if chain.targets.is_empty()
                    && chain.effects.is_empty()
                    && rd.rec.get("RememberLKI") == Some("True")
                    && rd.rec.get("Origin") == Some("Battlefield")
                    && rd.rec.get("Destination") == Some("Hand")
                    && rd.rec.get("TargetMin").is_none()
                    && rd.rec.get("TargetMax").is_none() =>
            {
                Some(false)
            }
            _ => None,
        };
        if let Some(player) = redundant {
            rd.get("Defined");
            let i = self.target_slots(rd, chain, graveyard)?;
            let filter = &chain.targets[i as usize];
            if filter.allows_players() == player && filter.allows_permanents() != player {
                return Some(i);
            }
            self.block("param:target+Defined type mismatch");
            return None;
        }
        // Which of the two wins differs from one Forge effect to the next.
        if rd.rec.get("Defined").is_some() {
            rd.get("ValidTgts");
            self.block("param:target+Defined");
            return None;
        }
        self.target_slots(rd, chain, graveyard)
    }

    /// Forge's TargetedAndYou (D-122) where this link targets exactly one
    /// opponent, necessarily a different player. A single target for the chain.
    pub(super) fn shared_opponent(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<u8> {
        if !matches!(
            rd.rec.get("ValidTgts"),
            Some("Opponent" | "Player.Opponent")
        ) || rd.rec.get("TargetMin").unwrap_or("1") != "1"
            || rd.rec.get("TargetMax").unwrap_or("1") != "1"
        {
            self.block("defined:player TargetedAndYou without one target opponent");
            return None;
        }
        chain.refers_to_targets.set(true);
        self.target_slots(rd, chain, false)
    }

    // D-1504. Distinct targets still have separate instructions.
    pub(super) fn distinct_tap_target(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        prior: bool,
    ) -> Option<ObjRef> {
        // "Then ... another target permanent." Use a distinct
        // two-slot group only for the same filter twice.
        if rd.get("TargetUnique") != Some("True")
            || !chain.groups.is_empty()
            || !prior
            || chain.targets.len() != 1
            || rd.rec.get("ValidTgts").is_none()
        {
            self.block("tap pair:ambiguous distinct target");
            return None;
        }
        let slot = self.target_slots_of(rd.get("ValidTgts")?, 1, 1, chain, false, false)?;
        if chain.targets[0] != chain.targets[1] {
            self.block("tap pair:different distinct target filters");
            return None;
        }
        chain.groups.push(TargetGroup {
            pair: None,
            variable: None,
            one_graveyard: false,
            division: None,
            first: 0,
            count: 2,
            min: 2,
        });
        Some(ObjRef::Target(slot))
    }

    /// The targets of `ValidTgts$` (and `TargetMin$` / `TargetMax$`) as new slots of the
    /// chain, whatever else the record says; the first slot.
    pub(super) fn target_slots(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        graveyard: bool,
    ) -> Option<u8> {
        let text = rd.get("ValidTgts")?;
        for k in ["TargetUnique", "TargetType"] {
            if k == "TargetUnique"
                && self
                    .distinct_player_mode
                    .is_some_and(|mode| std::ptr::eq(mode, rd.rec))
                && matches!(text, "Player" | "Opponent")
                && rd.get(k) == Some("True")
            {
                continue;
            }
            if rd.rec.get(k).is_some() {
                self.block(format!("param:target.{k}"));
                return None;
            }
        }
        let min = rd.get("TargetMin").unwrap_or("1");
        let max = rd.get("TargetMax").unwrap_or("1");
        let removal = matches!(rd.rec.head(), Some((_, "RemoveCounter")));
        if let (Ok(min), Ok(max)) = (min.parse::<u8>(), max.parse::<u8>())
            && min <= max
            && (1..=10).contains(&max)
        {
            // D-2483. DefenderCtrl refers to the source's own attack.
            // In a graveyard the relation uses the card's owner (CR 108.4).
            if graveyard
                && min == 1
                && max == 1
                && chain.targets.is_empty()
                && self.in_trigger
                && !self.in_delayed
                && !self.in_effect
                && self.trig.it_is_this
                && self.trig.is_player("TriggeredDefendingPlayer")
                && rd.rec.head() == Some(("DB", "ChangeZone"))
                && rd.rec.get("Origin") == Some("Graveyard")
                && matches!(rd.rec.get("Destination"), Some("Exile" | "Battlefield"))
                && let Some(kind @ ("Creature" | "Card")) = text.strip_suffix(".DefenderCtrl")
                && (kind == "Creature" || rd.rec.get("Destination") == Some("Exile"))
            {
                let cards = self.card_selector(kind)?;
                return self.append_targets(
                    chain,
                    TargetFilter::EventPlayersGraveyard {
                        cards,
                        defender: true,
                    },
                    1,
                    1,
                );
            }
            if graveyard
                && min == 0
                && max > 1
                && chain.targets.is_empty()
                && rd.rec.head() == Some(("SP", "ChangeZone"))
                && rd.rec.get("Origin") == Some("Graveyard")
                && rd.rec.get("Destination") == Some("Battlefield")
                && rd.rec.get("SubAbility").is_none()
                && text == "Creature.YouOwn"
                && rd.rec.get("TargetsWithDifferentNames") == Some("True")
            {
                rd.get("TargetsWithDifferentNames");
                let slot = self.target_slots_of(text, 0, 1, chain, true, false)?;
                chain
                    .groups
                    .last_mut()
                    .expect("0..1 creates a group")
                    .variable = Some(card_model::VariableTargets::DifferentNamesUpTo(max));
                return Some(slot);
            }
            // D-2817. Both objects must be distinct creature cards
            // in the caster's graveyard and share a creature type.
            if graveyard
                && self.in_spell
                && !self.in_trigger
                && !self.in_delayed
                && !self.in_effect
                && min == 2
                && max == 2
                && chain.targets.is_empty()
                && matches!(rd.rec.head(), Some(("SP" | "DB", "ChangeZone")))
                && rd.rec.get("Origin") == Some("Graveyard")
                && rd.rec.get("Destination") == Some("Hand")
                && rd.rec.get("SubAbility").is_none()
                && rd.rec.get("Defined").is_none()
                && text == "Creature.YouOwn"
                && rd.rec.get("TargetsWithSameCreatureType") == Some("True")
            {
                rd.get("TargetsWithSameCreatureType");
                let slot = self.target_slots_of(text, min, max, chain, true, false)?;
                chain.groups.last_mut().expect("two required targets").pair =
                    Some(card_model::TargetRelation::SharedCreatureType);
                return Some(slot);
            }
            // D-2803. The Forge flag is identical for CR 110.4 and
            // 205.2a. Even the target prompt can use the wrong term.
            if min == 2
                && max == 2
                && !graveyard
                && !removal
                && chain.targets.is_empty()
                && rd.rec.get("SubAbility").is_none()
                && rd.rec.get("Defined").is_none()
                && matches!(rd.rec.head(), Some((_, "ExchangeControl")))
                && rd.rec.get("TargetsWithSameCardType") == Some("True")
            {
                use card_model::TargetRelation;
                let relation = match (
                    self.oracle_says("that share a permanent type"),
                    self.oracle_says("that share a card type"),
                ) {
                    (true, false) => TargetRelation::SharedPermanentType,
                    (false, true) => TargetRelation::SharedCardType,
                    _ => {
                        self.block("target:ambiguous shared type for control exchange");
                        return None;
                    }
                };
                rd.get("TargetsWithSameCardType");
                let slot = self.target_slots_of(text, min, max, chain, false, false)?;
                chain.groups.last_mut().expect("two required targets").pair = Some(relation);
                return Some(slot);
            }
            if min == 2
                && max == 2
                && !graveyard
                && !removal
                && chain.targets.is_empty()
                && rd.rec.get("SubAbility").is_none()
                && matches!(rd.rec.head(), Some((_, "ChangeZone" | "Effect")))
                && matches!(text, "Creature" | "Creature.YouCtrl" | "Creature.OppCtrl")
            {
                use card_model::TargetRelation;
                let pair = match (
                    rd.rec.get("TargetsWithDifferentControllers"),
                    rd.rec.get("TargetsWithSameCreatureType"),
                ) {
                    (Some("True"), None) => {
                        rd.get("TargetsWithDifferentControllers");
                        Some(TargetRelation::DifferentControllers)
                    }
                    (None, Some("True")) => {
                        rd.get("TargetsWithSameCreatureType");
                        Some(TargetRelation::SharedCreatureType)
                    }
                    _ => None,
                };
                if pair.is_some() {
                    let slot = self.target_slots_of(text, min, max, chain, false, false)?;
                    chain.groups.last_mut().expect("two required targets").pair = pair;
                    return Some(slot);
                }
            }
            if text.starts_with("Any.!") && !matches!(rd.rec.head(), Some((_, "DealDamage"))) {
                self.block("target:restricted any target without damage");
                return None;
            }
            let slot = if text == "Creature.sameName"
                && !graveyard
                && self.permanent()
                && !self.in_trigger
                && !self.in_spell
                && rd.rec.head() == Some(("AB", "Destroy"))
                && min == 1
                && max == 1
            {
                self.append_targets(chain, TargetFilter::CreatureSharingName, min, max)?
            } else {
                self.target_slots_of(text, min, max, chain, graveyard, removal)?
            };
            // D-987. This qualifier covers every branch of ValidTgts.
            // The named player stays fixed, but control is checked again
            // on resolution just like a ControlledBy target property.
            if !graveyard
                && self.in_trigger
                && !self.in_delayed
                && !self.in_effect
                && max == 1
                && matches!(
                    rd.rec.head(),
                    Some((
                        "DB",
                        "Destroy" | "ChangeZone" | "PutCounter" | "Tap" | "DealDamage"
                    ))
                )
                && let Some(
                    name @ ("TriggeredDefendingPlayer"
                    | "TriggeredTarget"
                    | "TriggeredPlayer"
                    | "TriggeredCauser"
                    | "TriggeredSourceController"),
                ) = rd.rec.get("TargetsWithDefinedController")
                && self.trig.is_player(name)
            {
                if name == "TriggeredSourceController"
                    && (text != "Permanent.nonLand"
                        || min != 1
                        || rd.rec.head() != Some(("DB", "Destroy")))
                {
                    self.block("target:unsupported targeting source controller");
                    return None;
                }
                let mut choices = match chain.targets[slot as usize].clone() {
                    TargetFilter::Creature => vec![Selector {
                        types: vec![CardType::Creature],
                        ..Selector::default()
                    }],
                    TargetFilter::Permanent(sels) if !sels.is_empty() => sels,
                    _ => {
                        self.block("target:event controller requires permanent types");
                        return None;
                    }
                };
                for choice in &mut choices {
                    let types = std::mem::take(&mut choice.types);
                    let nonland = name == "TriggeredSourceController"
                        && types.is_empty()
                        && *choice
                            == (Selector {
                                not_types: vec![CardType::Land],
                                ..Selector::default()
                            });
                    if !nonland
                        && ((types.is_empty()
                            && !(name == "TriggeredCauser" && text == "Permanent"))
                            || *choice != Selector::default())
                    {
                        self.block(
                            "target:unqualified permanent types required with an event controller",
                        );
                        return None;
                    }
                    choice.types = types;
                    if self.trig.player_is_you {
                        self.took_player_for_you = true;
                        choice.controller = Who::You;
                    } else {
                        choice.combat_relation = Some(if name == "TriggeredDefendingPlayer" {
                            card_model::CombatRelation::ControlledByDefender
                        } else {
                            card_model::CombatRelation::ControlledByTriggeringPlayer
                        });
                    }
                }
                rd.get("TargetsWithDefinedController");
                chain.targets[slot as usize] = TargetFilter::Permanent(choices);
            }
            return Some(slot);
        }
        // D-636. The "any number" upper bound counts the exact
        // set of cards available in the player's own graveyard.
        if graveyard
            && min == "0"
            && !removal
            && chain.targets.is_empty()
            && rd.rec.head().is_some_and(|(_, api)| api == "ChangeZone")
            && rd.rec.get("Origin") == Some("Graveyard")
            && rd.rec.get("Destination") == Some("Library")
            && matches!(rd.rec.get("LibraryPosition"), None | Some("0"))
            && match rd.rec.get("Shuffle") {
                Some("True") => matches!(text, "Card.YouCtrl" | "Creature.YouCtrl"),
                // D-2489. Put the whole group on top before any
                // subsequent draw. Keep shuffles explicit.
                None => {
                    rd.rec.head() == Some(("SP", "ChangeZone"))
                        && matches!(text, "Creature.YouCtrl" | "Creature.YouOwn")
                }
                _ => false,
            }
            && self.svar(max)?
                == format!("Count$ValidGraveyard {}", text.replace("YouCtrl", "YouOwn"))
        {
            let slot = self.target_slots_of(text, 0, 1, chain, true, false)?;
            chain
                .groups
                .last_mut()
                .expect("0..1 creates a group")
                .variable = Some(card_model::VariableTargets::AnyNumber);
            return Some(slot);
        }
        // D-562. The maximum counts a superset: all matching
        // cards in our graveyard before applying the X ceiling.
        if graveyard && rd.rec.get("TargetsWithDifferentCMC") == Some("True") {
            rd.get("TargetsWithDifferentCMC");
            if min == "0"
                && self.has_x_cost
                && !self.in_trigger
                && !removal
                && chain.targets.is_empty()
                && rd.rec.head().is_some_and(|(_, api)| api == "ChangeZone")
                && rd.rec.get("Origin") == Some("Graveyard")
                && rd.rec.get("Destination") == Some("Battlefield")
                && let Some((base, var)) = text.rsplit_once("+cmcLE")
                && !base.contains(',')
                && self.svar(var)? == "Count$xPaid"
                && self.svar(max)?.strip_prefix("Count$ValidGraveyard ") == Some(base)
            {
                let slot = self.target_slots_of(base, 0, 1, chain, true, false)?;
                if matches!(
                    chain.targets[slot as usize],
                    TargetFilter::CardInGraveyard {
                        whose: Who::You,
                        ..
                    }
                ) {
                    chain
                        .groups
                        .last_mut()
                        .expect("0..1 creates a group")
                        .variable = Some(card_model::VariableTargets::DifferentManaValuesUpToX);
                    return Some(slot);
                }
            }
            self.block("targets:different mana values without matching X and graveyard");
            return None;
        }
        // D-192. The Count$Valid spelling means any number only if
        // it counts the very same set as this target word.
        use card_model::VariableTargets::*;
        let bound = self.face.svars.get(max).map(String::as_str);
        let all = bound.and_then(|v| v.strip_prefix("Count$Valid ")) == Some(text)
            || (bound == Some("PlayerCountPlayers$Amount") && text == "Player");
        let variable = match (min, max, bound) {
            // D-1346. The player count is an upper bound. The
            // choices do not reserve seats in any particular order.
            ("0", _, Some("PlayerCountPlayers$Amount"))
                if !self.in_trigger
                    && !graveyard
                    && !self.in_effect
                    && text == "Creature.tapped"
                    && rd.rec.head() == Some(("DB", "Destroy"))
                    && rd.rec.get("ModeCost").is_some()
                    && rd.rec.get("TargetsWithDifferentControllers") == Some("True")
                    && rd.rec.get("SubAbility").is_none() =>
            {
                self.used_svars.insert(max.to_string());
                rd.get("TargetsWithDifferentControllers");
                DistinctControllers
            }
            // D-1668. Count every creature, then constrain the group
            // by the first target's current toughness.
            ("0", "Count$Valid Creature", None)
                if !self.in_trigger
                    && !graveyard
                    && text == "Creature"
                    && rd.rec.head() == Some(("SP", "Destroy"))
                    && rd.rec.get("TargetsWithEqualToughness") == Some("True")
                    && rd.rec.get("SubAbility").is_none() =>
            {
                rd.get("TargetsWithEqualToughness");
                EqualToughness
            }
            // D-1414. The full chain is checked by destroy_per_controller.
            ("0", _, Some("PlayerCountPlayers$Amount"))
                if self.in_trigger
                    && !graveyard
                    && text == "Creature"
                    && rd.rec.head() == Some(("DB", "Destroy"))
                    && rd.rec.get("TargetsForEachPlayer") == Some("True")
                    && rd.rec.get("RememberLKI") == Some("True") =>
            {
                rd.get("TargetsForEachPlayer");
                self.used_svars.insert(max.to_string());
                PerPlayer
            }
            // D-1564. One optional creature per controller.
            ("0", _, Some("PlayerCountPlayers$Amount"))
                if self.in_trigger
                    && !graveyard
                    && text == "Creature"
                    && rd.rec.head() == Some(("DB", "PutCounter"))
                    && rd.rec.get("TargetsForEachPlayer") == Some("True")
                    && rd.rec.get("CounterNum") == Some("1")
                    && rd.rec.get("SubAbility").is_none() =>
            {
                rd.get("TargetsForEachPlayer");
                self.used_svars.insert(max.to_string());
                PerPlayer
            }
            // D-2150. Each permanent must still be controlled by
            // the player for whom it was selected on announcement.
            ("0", _, Some("PlayerCountPlayers$Amount"))
                if self.in_trigger
                    && !self.in_effect
                    && !self.in_delayed
                    && !graveyard
                    && self.permanent()
                    && text.starts_with("Permanent.")
                    && rd.rec.head() == Some(("DB", "ChangeZone"))
                    && rd.rec.get("TargetsForEachPlayer") == Some("True")
                    && rd.rec.get("Origin") == Some("Battlefield")
                    && rd.rec.get("Destination") == Some("Exile")
                    && rd.rec.get("Duration") == Some("UntilHostLeavesPlay")
                    && rd.rec.get("SubAbility").is_none() =>
            {
                rd.get("TargetsForEachPlayer");
                self.used_svars.insert(max.to_string());
                PerPlayer
            }
            // D-1234. One optional creature target per graveyard,
            // including the caster's. The return itself is mandatory.
            ("0", _, Some("PlayerCountPlayers$Amount"))
                if text == "Creature"
                    && rd.rec.get("TargetsForEachPlayer") == Some("True")
                    && rd.rec.head() == Some(("SP", "ChangeZone"))
                    && rd.rec.get("Origin") == Some("Graveyard")
                    && rd.rec.get("Destination") == Some("Battlefield")
                    && rd.rec.get("GainControl") == Some("True")
                    && rd.rec.get("SubAbility").is_none()
                    && !self.in_trigger =>
            {
                rd.get("TargetsForEachPlayer");
                self.used_svars.insert(max.to_string());
                PerPlayer
            }
            ("0", _, Some("PlayerCountPlayers$Amount"))
                if rd.rec.get("TargetsForEachPlayer") == Some("True")
                    && rd.rec.get("DB") == Some("Animate")
                    && rd.rec.get("Duration") == Some("AsLongAsInPlay")
                    && self.in_trigger =>
            {
                rd.get("TargetsForEachPlayer");
                self.used_svars.insert(max.to_string());
                PerPlayer
            }
            (_, _, Some("PlayerCountOpponents$Amount"))
                if rd.rec.get("TargetsForEachPlayer") == Some("True")
                    && (min == "0" || min == max) =>
            {
                // CR 603.3d. A zero minimum would let the controller
                // skip a required target for every opponent.
                if min == "0"
                    && rd.rec.head() == Some(("DB", "Goad"))
                    && self.oracle_says("for each opponent, goad target")
                {
                    self.block("targets:optional goad contradicts mandatory per-opponent text");
                    return None;
                }
                rd.get("TargetsForEachPlayer");
                self.used_svars.insert(max.to_string());
                PerOpponent {
                    required: min == max,
                }
            }
            // CR 603.3d. The opponent count sets one maximum for
            // a single target group, chosen from your own graveyard.
            ("0", _, Some("PlayerCountOpponents$Amount"))
                if graveyard
                    && self.in_trigger
                    && rd.rec.head() == Some(("DB", "ChangeZone"))
                    && rd.rec.get("Origin") == Some("Graveyard")
                    && rd.rec.get("Destination") == Some("Battlefield")
                    && rd.rec.get("TargetsForEachPlayer").is_none()
                    && rd.rec.get("SubAbility").is_none() =>
            {
                self.used_svars.insert(max.to_string());
                UpToOpponentCount
            }
            // D-1343. The entering permanent's linked payment count
            // is already captured in the entry trigger's event facts.
            ("0", _, Some("Count$TimesKicked"))
                if graveyard
                    && self.in_trigger
                    && self.trig.entered
                    && self.trig.it_is_this
                    && self.permanent()
                    && self.has_multikicker()
                    && rd.rec.head() == Some(("DB", "ChangeZone"))
                    && rd.rec.get("Origin") == Some("Graveyard")
                    && rd.rec.get("Destination") == Some("Battlefield")
                    && rd.rec.get("SubAbility").is_none() =>
            {
                self.used_svars.insert(max.to_string());
                UpToTriggeringAmount
            }
            (_, _, Some("Count$TimesKicked/Plus.1"))
                if min == max
                    && self.has_multikicker()
                    && !self.in_trigger
                    && rd.rec.head() == Some(("SP", "DealDamage"))
                    && rd.rec.get("SubAbility").is_none() =>
            {
                self.used_svars.insert(max.to_string());
                OnePlusKicks
            }
            // D-1494. Scry captures the number actually seen,
            // including cards left on top of a short library.
            ("0", _, Some("TriggerCount$ScryNum"))
                if self.in_trigger
                    && self.trig.amount == Some("TriggerCount$ScryNum")
                    && !graveyard
                    && !self.in_effect
                    && self.granting == 0
                    && matches!(
                        (rd.rec.head(), text),
                        (Some(("DB", "Tap")), "Permanent.nonLand")
                            | (Some(("DB", "PutCounter")), "Creature")
                    )
                    && rd.rec.get("SubAbility").is_none() =>
            {
                self.used_svars.insert(max.to_string());
                UpToTriggeringAmount
            }
            ("0", "TriggerCount$Amount", None)
                if self.in_trigger
                    && self.trig.mill_batch
                    && !self.in_effect
                    && self.granting == 0
                    && rd.rec.head() == Some(("DB", "PutCounter"))
                    && text == "Creature"
                    && rd.rec.get("SubAbility").is_none() =>
            {
                UpToTriggeringAmount
            }
            ("0", _, Some("TriggerCount$Amount"))
                if self.in_trigger
                    && self.trig.monstrous_x
                    && !self.in_effect
                    && self.granting == 0
                    && matches!(rd.rec.head(), Some(("DB", "Goad" | "PutCounter")))
                    && rd.rec.get("SubAbility").is_none() =>
            {
                self.used_svars.insert(max.to_string());
                UpToX
            }
            // CR 107.3m. Bind both the maximum and the damage to the
            // same X from the spell that became this permanent.
            ("0", "X", Some("Count$xPaid"))
                if self.has_x_cost
                    && self.in_trigger
                    && self.trig.entered
                    && self.trig.it_is_this
                    && self.permanent()
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && text == "Creature"
                    && rd.rec.head() == Some(("DB", "DealDamage"))
                    && rd.rec.get("NumDmg") == Some("X")
                    && rd.rec.get("SubAbility").is_none() =>
            {
                UpToX
            }
            ("X", "X", Some("Count$xPaid")) if self.has_x_cost && !self.in_trigger => ExactlyX,
            ("0", "X", Some("Count$xPaid")) if self.has_x_cost && !self.in_trigger => UpToX,
            ("0", _, Some("SVar$X/Twice"))
                if self.has_x_cost
                    && self.in_spell
                    && !self.in_trigger
                    && graveyard
                    && self.face.svars.get("X").map(String::as_str) == Some("Count$xPaid")
                    && matches!(rd.rec.head(), Some(("SP" | "DB", "ChangeZone")))
                    && rd.rec.get("Origin") == Some("Graveyard")
                    && rd.rec.get("Destination") == Some("Exile") =>
            {
                self.used_svars.insert("X".to_string());
                self.used_svars.insert(max.to_string());
                UpToTwiceX
            }
            // D-971. Every eligible creature and planeswalker is
            // among your permanents, even if it has both types.
            ("0", _, Some("Count$Valid Permanent.YouCtrl"))
                if text == "Creature.YouCtrl,Planeswalker.YouCtrl"
                    && rd.rec.head() == Some(("SP", "ChangeZone"))
                    && rd.rec.get("Origin") == Some("Battlefield")
                    && rd.rec.get("Destination") == Some("Exile")
                    && rd.rec.get("RememberChanged") == Some("True")
                    && rd.rec.get("SubAbility").is_some() =>
            {
                self.used_svars.insert(max.to_string());
                AnyNumber
            }
            // D-1557. One repeated target slot for a large fixed ceiling.
            ("0", n, None)
                if self.in_trigger
                    && !self.in_effect
                    && rd.rec.head() == Some(("DB", "Pump"))
                    && text == "Creature"
                    && rd.rec.get("SubAbility").is_none()
                    && n.parse::<u8>().is_ok_and(|n| n > 10) =>
            {
                UpToFixed(n.parse().ok()?)
            }
            ("0", _, _) if all => AnyNumber,
            ("1", _, _) if all => OneOrMore,
            _ => {
                self.block("param:target.TargetMin");
                return None;
            }
        };
        let per_opponent = matches!(variable, PerOpponent { .. });
        // D-638. X is announced before paying an activation cost,
        // so the discarded card cannot be one of its own targets.
        let grave_return = graveyard
            && variable == ExactlyX
            && matches!(rd.rec.head(), Some(("SP" | "AB", "ChangeZone")))
            && rd.rec.get("Origin") == Some("Graveyard")
            && rd.rec.get("Destination") == Some("Hand")
            && rd.rec.get("SubAbility").is_none();
        // CR 608.2b. An exact X on a spell and up to the linked
        // number of kicks on an entry both return a group at once.
        let reanimate = graveyard
            && matches!(
                (variable, rd.rec.head()),
                (ExactlyX, Some(("SP", "ChangeZone")))
                    | (
                        UpToTriggeringAmount | UpToOpponentCount,
                        Some(("DB", "ChangeZone"))
                    )
            )
            && rd.rec.get("Origin") == Some("Graveyard")
            && rd.rec.get("Destination") == Some("Battlefield")
            && rd.rec.get("SubAbility").is_none();
        let grave_exile = graveyard
            && matches!(variable, UpToX | UpToTwiceX)
            && matches!(rd.rec.head(), Some(("SP" | "DB", "ChangeZone")))
            && rd.rec.get("Origin") == Some("Graveyard")
            && rd.rec.get("Destination") == Some("Exile")
            && rd.rec.get("SubAbility").is_none()
            && text == "Card";
        if !chain.targets.is_empty()
            || (graveyard
                && variable != PerPlayer
                && !per_opponent
                && !grave_return
                && !reanimate
                && !grave_exile)
            || removal
        {
            self.block("targets:variable group with other constraints");
            return None;
        }
        let slot = self.target_slots_of(text, 0, 1, chain, graveyard, false)?;
        if (grave_return || reanimate)
            && !matches!(
                chain.targets[slot as usize],
                TargetFilter::CardInGraveyard {
                    whose: Who::You,
                    ..
                }
            )
        {
            self.block("targets:X return requires cards in your graveyard");
            return None;
        }
        if per_opponent && !chain.targets[slot as usize].for_opponent() {
            self.block("targets:per opponent without opponent restriction");
            return None;
        }
        let group = chain.groups.last_mut().expect("0..1 creates a group");
        group.variable = Some(variable);
        group.min = u8::from(matches!(variable, OneOrMore | OnePlusKicks));
        Some(slot)
    }

    // D-566. Keep the complete properties of each alternative
    // together. Only the common graveyard can be lifted out.
    pub(super) fn graveyard_target_selector(&mut self, text: &str) -> Option<Selector> {
        if let Some(kind @ ("Land" | "Creature")) = text.strip_suffix(".milledThisTurn") {
            let mut cards = self.card_selector(kind)?;
            cards.entered = Some(card_model::Entered::MilledThisTurn);
            return Some(cards);
        }
        if !text.contains(',') {
            return self.card_selector(text);
        }
        let mut parts = text
            .split(',')
            .map(|s| self.card_selector(s.trim()))
            .collect::<Option<Vec<_>>>()?;
        if let Some(s) = merge(&parts) {
            return Some(s);
        }
        let controller = parts[0].controller;
        if parts.iter().any(|s| {
            s.controller != controller
                || !s.simple_branch()
                || s.other
                || s.tapped.is_some()
                || s.attacking.is_some()
                || s.blocking.is_some()
                || s.attachment.is_some()
                || s.token.is_some()
        }) {
            self.block("target:incompatible graveyard alternatives");
            return None;
        }
        for s in &mut parts {
            s.controller = Who::Any;
        }
        Some(Selector {
            controller,
            one_of: parts,
            ..Selector::default()
        })
    }

    /// The slots of a target of `min` to `max` things matching `text` (a Forge `ValidTgts$`).
    pub(super) fn target_slots_of(
        &mut self,
        text: &str,
        min: u8,
        max: u8,
        chain: &mut Chain,
        graveyard: bool,
        removal: bool,
    ) -> Option<u8> {
        if min == 1
            && max == 1
            && chain.targets.is_empty()
            && !self.in_spell
            && self.has_x_cost
            && !self.in_trigger
            && matches!(
                (graveyard, text),
                (
                    true,
                    "Creature.powerLEX+YouOwn" | "Creature.YouOwn+powerLEX"
                ) | (false, "Creature.powerLEX")
            )
            && self.svar("X") == Some("Count$xPaid")
        {
            return self.append_targets(
                chain,
                TargetFilter::CreaturePowerAtMostX {
                    your_graveyard: graveyard,
                },
                min,
                max,
            );
        }
        // D-1711. Read the same equality on every branch before merging
        // types, so an unrestricted alternative cannot supply arbitrary X.
        if min == 1
            && max == 1
            && chain.targets.is_empty()
            && !graveyard
            && self.has_x_cost
            && !self.in_trigger
            && !self.counted_mana_value
            && text.ends_with("cmcEQX")
            && self.svar("X") == Some("Count$xPaid")
        {
            let parts = text
                .split(',')
                .map(|v| {
                    v.trim()
                        .strip_suffix(".cmcEQX")
                        .or_else(|| v.trim().strip_suffix("+cmcEQX"))
                })
                .collect::<Option<Vec<_>>>();
            let Some(parts) = parts else {
                self.block("target:inconsistent mana value X");
                return None;
            };
            let mut selector = self.selector(&parts.join(","))?;
            if selector.resolving_mana_value().is_some()
                || selector.mana_value_min.is_some()
                || selector.mana_value_max.is_some()
                || selector.mana_value_test.is_some()
            {
                self.block("target:multiple mana value tests");
                return None;
            }
            selector.mana_value_test =
                Some(Box::new(card_model::ManaValueTest::Exactly(Amount::X)));
            return self.append_targets(chain, TargetFilter::Permanent(vec![selector]), min, max);
        }
        // D-1011, D-1028. A spell or its own self-entry trigger
        // can use the announcement for a mandatory target.
        let ceiling = min == 1
            && max == 1
            && chain.targets.is_empty()
            && self.has_x_cost
            && ((self.in_spell && !self.in_trigger)
                || (self.in_trigger
                    && self.trig.entered
                    && self.trig.it_is_this
                    && self.permanent()
                    && !graveyard
                    && self.granting == 0
                    && !self.in_effect))
            && text.contains("cmcLEX")
            && self.svar("X") == Some("Count$xPaid");
        // D-2195. A single event supplies the other side of the
        // comparison each time the engine checks target legality.
        let event_target = self.in_trigger
            && !self.in_delayed
            && !self.in_effect
            && self.granting == 0
            && chain.targets.is_empty()
            && max == 1;
        // D-2498. This death supplies a signed upper bound and
        // excludes the objects the dying creature became.
        if graveyard
            && event_target
            && min == 1
            && self.trig.died_self
            && let Some((limit, kind)) = text
                .strip_prefix("Creature.powerLE")
                .and_then(|s| s.strip_suffix("+Other"))
                .and_then(|s| s.split_once("+YouOwn+non"))
            && let Some(excluded) = card_model::CreatureType::named(kind)
            && self.svar(limit) == Some("TriggeredCard$CardPower")
        {
            return self.append_targets(
                chain,
                TargetFilter::OtherGraveyardCreatureAtMostDyingPower { excluded },
                min,
                max,
            );
        }
        // D-2275. The card that the dying creature became is excluded
        // even when it has less toughness in the graveyard.
        if graveyard
            && event_target
            && min == 0
            && self.trig.died
            && let Some(limit) = text
                .strip_prefix("Creature.Other+!TriggeredNewCard+toughnessLT")
                .and_then(|s| s.strip_suffix("+YouOwn"))
            && self.svar(limit) == Some("TriggeredCard$CardToughness")
        {
            return self.append_targets(
                chain,
                TargetFilter::OtherGraveyardCreatureWithLesserToughness,
                min,
                max,
            );
        }
        // D-2198. Both card types share one power check on the
        // graveyard target before a cast can be offered.
        if graveyard
            && event_target
            && min == 1
            && self.trig.it_is_this
            && self.trig.it.contains(&"TriggeredAttacker")
            && matches!(
                text,
                "Instant.YouCtrl+cmcLEX,Sorcery.YouCtrl+cmcLEX"
                    | "Sorcery.YouCtrl+cmcLEX,Instant.YouCtrl+cmcLEX"
            )
            && self.svar("X") == Some("Count$CardPower")
        {
            return self.append_targets(chain, TargetFilter::attack_graveyard_spell(), min, max);
        }
        let filter = if graveyard {
            // D-456. TriggeredCard is the permanent as it last
            // existed. The compared card is chosen from our graveyard.
            let mut s = if ceiling
                && let Some((kind, "YouOwn+cmcLEX" | "YouCtrl+cmcLEX" | "cmcLEX+YouOwn")) =
                    text.split_once('.')
                && card_type(kind).is_some()
            {
                self.resolving_filter(|tx| tx.card_selector(text))?
            } else if event_target
                && min == 1
                && self.trig.combat_source
                && self.trig.this.contains(&"TriggeredSource")
                && self.trig.players == ["TriggeredTarget"]
                && self.trig.amount == Some("TriggerCount$DamageAmount")
                && text == "Creature.cmcLEX+YouCtrl"
                && self.svar("X") == self.trig.amount
            {
                let mut s = self.card_selector("Creature.YouCtrl")?;
                s.mana_value_at_most = Some(Box::new(Amount::TriggeringAmount));
                s
            } else if event_target
                && min == 1
                && self.trig.entered
                && self.trig.it_is_this
                && self.permanent()
                && text == "Permanent.nonCreature+nonLand+YouOwn+cmcLEX"
                && self.svar("X") == Some("Count$CastTotalManaSpent")
            {
                let mut s = self.card_selector("Permanent.nonCreature+nonLand+YouOwn")?;
                s.mana_value_at_most = Some(Box::new(Amount::CastTotalManaSpent));
                s
            } else if event_target
                && self.trig.spell
                && let Some((kind, "cmcEQX+YouOwn" | "YouOwn+cmcEQX")) = text.split_once('.')
                && (card_type(kind).is_some() || matches!(kind, "Card" | "Permanent"))
                && self.svar("X") == Some("TriggeredSpellAbility$CardManaCostLKI")
            {
                let mut s = self.card_selector(&format!("{kind}.YouOwn"))?;
                s.mana_value_test = Some(Box::new(card_model::ManaValueTest::Exactly(
                    Amount::TriggeringSpellManaValue,
                )));
                s
            } else if self.in_trigger
                && min == 1
                && max == 1
                && self.trig.it_is_this
                && self.trig.it.contains(&"TriggeredAttacker")
                && text == "Card.nonCreature+nonLand+cmcLTX"
                && self.svar("X") == Some("Count$CardPower")
            {
                let mut s = self.card_selector("Card.nonCreature+nonLand")?;
                s.mana_value_test = Some(Box::new(card_model::ManaValueTest::BelowSourcePower));
                s
            } else if self.in_spell
                && !self.in_trigger
                && min == 1
                && max == 1
                && chain.targets.is_empty()
                && text == "Permanent.nonLand+cmcLEX+YouOwn"
                && self.svar("X") == Some("Count$ValidGraveyard Permanent.YouOwn")
            {
                // D-1490. This number is a target restriction, not
                // a chosen X or an amount frozen on announcement.
                let mut s = self.card_selector("Permanent.nonLand+YouOwn")?;
                s.mana_value_test = Some(Box::new(
                    card_model::ManaValueTest::AtMostGraveyardPermanents,
                ));
                s
            } else if self.in_trigger
                && max == 1
                && let Some((kind, props)) = text.split_once('.')
                && matches!(kind, "Artifact" | "Creature" | "Permanent")
                && (kind == "Permanent" || !props.starts_with("nonLand+"))
                && let Some(var) = {
                    let limit = props.strip_prefix("nonLand+").unwrap_or(props);
                    limit
                        .strip_prefix("YouOwn+cmcLE")
                        .or_else(|| limit.strip_prefix("cmcLE")?.strip_suffix("+YouOwn"))
                }
                && matches!(var, "X" | "Y")
            {
                let mut s = if props.starts_with("nonLand+") {
                    self.card_selector("Permanent.nonLand+YouOwn")?
                } else {
                    self.card_selector(&format!("{kind}.YouOwn"))?
                };
                s.mana_value_test = Some(Box::new(match self.svar(var) {
                    // CR 702.165. For a granted self-attack ability,
                    // use the creature attacking with that ability.
                    Some("TriggeredAttacker$CardPower")
                        if self.trig.it_is_this && self.trig.it.contains(&"TriggeredAttacker") =>
                    {
                        card_model::ManaValueTest::AtMostSourcePower
                    }
                    Some("Count$CardPower") => card_model::ManaValueTest::AtMostSourcePower,
                    Some("Count$LifeYouGainedThisTurn") => {
                        card_model::ManaValueTest::AtMostLifeGained
                    }
                    Some("Count$LifeYouLostThisTurn") => card_model::ManaValueTest::AtMostLifeLost,
                    _ => {
                        self.block("target:unsupported graveyard mana value limit");
                        return None;
                    }
                }));
                s
            } else if self.in_trigger
                && (self.trig.died || self.trig.sacrificed)
                && let Some((kind, props)) = text.split_once('.')
                && let Some((qualifier, limit)) = props.split_once("cmcLT")
                && matches!(qualifier, "" | "Legendary+")
                && let Some((var, owner)) = limit.split_once('+')
                && matches!(
                    owner,
                    "YouCtrl" | "YouOwn" | "YouOwn+NotDefinedTriggeredCard"
                )
                && var.parse::<u32>().is_err()
            {
                let other = owner == "YouOwn+NotDefinedTriggeredCard";
                if (other && !self.trig.died)
                    || min != 1
                    || max != 1
                    || card_type(kind).is_none()
                    || self.svar(var)? != "TriggeredCard$CardManaCost"
                    || !self.oracle_says("with lesser mana value")
                {
                    self.block("target:lesser mana value requires one departure");
                    return None;
                }
                // D-2198. The graveyard card must independently have
                // the requested supertype after a copy effect ends.
                let mut s = self.card_selector(&format!("{kind}.{qualifier}YouCtrl"))?;
                s.mana_value_test = Some(Box::new(if other {
                    card_model::ManaValueTest::LessThanDepartedOther
                } else {
                    card_model::ManaValueTest::LessThanDeparted
                }));
                s
            } else {
                self.graveyard_target_selector(text)?
            };
            let whose = std::mem::take(&mut s.controller);
            TargetFilter::CardInGraveyard { cards: s, whose }
        } else {
            match text {
                "Any" => TargetFilter::AnyTarget,
                "Any.wasDealtDamageThisTurn" => TargetFilter::DamagedThisTurn,
                "Creature.YouCtrl+NotDefinedTriggeredTarget"
                    if self.in_trigger
                        && !self.in_delayed
                        && !self.in_effect
                        && self.granting == 0
                        && self.trig.named("TriggeredTarget") == Some(Named::It)
                        && min == 1
                        && max == 1 =>
                {
                    TargetFilter::YourCreatureExceptSubject
                }
                // D-2400. This player is determined by the target's
                // current controller at each legality check.
                _ if event_target
                    && min == 1
                    && self.trig.phase == Some(card_model::PhaseBoundary::FirstEnd)
                    && self.trig.player_is_you
                    && let Some((name, count)) = text
                        .strip_prefix("Permanent.nonLand+ControlledBy Player.wasDealtCombatDamageThisTurnBy Creature.")
                        .and_then(|s|s.rsplit_once(" GE"))
                    && let Some(kind)=card_model::CreatureType::named(name)
                    && let Ok(at_least @ 1..) = count.parse::<u32>() =>
                {
                    TargetFilter::NonlandOfCombatRecipient { kind, at_least }
                }
                // D-1508, D-2408. Both branches refer to the same
                // damaged player carried into a reflexive trigger.
                "Artifact.ControlledBy Spawner>TriggeredTarget,Enchantment.ControlledBy Spawner>TriggeredTarget"
                | "Creature.ControlledBy Spawner>TriggeredTarget,Planeswalker.ControlledBy Spawner>TriggeredTarget"
                    if self.in_trigger
                        && !self.in_delayed
                        && !self.in_effect
                        && self.trig.combat_source
                        && self.trig.players == ["TriggeredTarget"]
                        && min == 1
                        && max == 1
                        && chain.targets.is_empty() =>
                {
                    if text.starts_with("Creature.") {
                        TargetFilter::DamagedPlayersPlaneswalkerOrCreature
                    } else {
                        TargetFilter::DamagedPlayersArtifactOrEnchantment
                    }
                }
                "Creature.!TriggeredTarget,Player,Planeswalker.!TriggeredTarget,Battle.!TriggeredTarget"
                    if self.in_trigger
                        && self.trig.named("TriggeredTarget") == Some(Named::It)
                        && min == 1
                        && max == 1 =>
                {
                    TargetFilter::AnyExceptSubject
                }
                // CR 115.4. All players remain legal. Apply the
                // exclusion to each kind of damageable permanent.
                f if min == 1
                    && max == 1
                    && let Some(except) = f.strip_prefix("Any.!")
                    && (except == "IsCommander"
                        || card_model::CREATURE_TYPES.contains(&except)) =>
                {
                    let mut s = Selector {
                        types: vec![CardType::Creature, CardType::Planeswalker],
                        ..Selector::default()
                    };
                    if except == "IsCommander" {
                        s.commander = Some(false);
                    } else {
                        s.not_subtypes.push(except.to_string());
                    }
                    TargetFilter::PlayerOr(vec![s])
                }
                "Player" => TargetFilter::Player,
                "Player.!TriggeredActivator"
                    if self.in_trigger && self.trig.spell && min == 1 && max == 1 =>
                {
                    TargetFilter::PlayerOtherThanCaster
                }
                // D-1496. The comparison is part of target legality.
                "Creature.greatestPower" | "Creature.greatestPowerControlledByYou"
                    if min == 1 && max == 1 && chain.targets.is_empty() =>
                {
                    TargetFilter::Permanent(vec![Selector {
                        types: vec![CardType::Creature],
                        controller: if text.ends_with("ControlledByYou") {
                            Who::You
                        } else {
                            Who::Any
                        },
                        greatest_power: true,
                        ..Default::default()
                    }])
                }
                "Opponent" | "Player.Opponent" => TargetFilter::Opponent,
                f if self.in_trigger
                    && min == 1
                    && max == 1
                    && self.trig.is_player("Spawner>TriggeredDefendingPlayer")
                    && f.strip_prefix(
                        "Creature.ControlledBy Spawner>TriggeredDefendingPlayer+powerLT",
                    )
                    .is_some_and(|name| self.svar(name) == Some("Count$CardPower")) =>
                {
                    TargetFilter::DefendersCreatureWithLesserPower
                }
                f if self.in_trigger
                    && !graveyard
                    && min == 1
                    && max == 1
                    && let Some(name) = f.strip_prefix("Creature.toughnessLE")
                    && self
                        .svar(name)
                        .is_some_and(|v| v.starts_with("Count$Valid "))
                    && let Some(Amount::Count(what)) = self.expr(name)
                    && what.simple_branch()
                    && !what.other
                    && !what.only_source =>
                {
                    TargetFilter::CreatureToughnessAtMostCount(Box::new(what))
                }
                f if self.in_trigger
                    && self.in_delayed
                    && chain.noted_at == Some("Battlefield")
                    && min == 1
                    && max == 1
                    && let Some((kind, limit)) = f.split_once("powerLE")
                    && matches!(kind, "Creature." | "Creature.nonLegendary+")
                    && self.svar(limit.strip_suffix("+OppCtrl").unwrap_or(limit))
                        == Some("TriggerRemembered$CardPower") =>
                {
                    TargetFilter::CreatureAtMostArmyPower {
                        nonlegendary: kind.contains("nonLegendary"),
                        opposing: limit.ends_with("+OppCtrl"),
                    }
                }
                f if event_target
                    && self.trig.entered
                    && let Some((kind, "YouCtrl+cmcLTX" | "cmcLTX+YouCtrl")) =
                        f.split_once('.')
                    && matches!(
                        kind,
                        "Creature"
                            | "Permanent"
                            | "Artifact"
                            | "Enchantment"
                            | "Planeswalker"
                            | "Battle"
                            | "Land"
                    )
                    && self.svar("X") == Some("TriggeredCard$CardManaCost") =>
                {
                    let mut s = self.permanent_selector(&format!("{kind}.YouCtrl"))?;
                    s.mana_value_test = Some(Box::new(card_model::ManaValueTest::LessThan(
                        Amount::EnteringManaValue,
                    )));
                    TargetFilter::Permanent(vec![s])
                }
                "Permanent.nonLand+OppCtrl+cmcLEX"
                    if self.in_trigger
                        && self.trig.spell
                        && max == 1
                        && self.svar("X") == Some("TriggeredSpellAbility$CardManaCostLKI") =>
                {
                    let mut s = self.selector("Permanent.nonLand+OppCtrl")?;
                    s.mana_value_test = Some(Box::new(
                        card_model::ManaValueTest::AtMostTriggeringSpellManaValue,
                    ));
                    TargetFilter::Permanent(vec![s])
                }
                _ if ceiling && let Some(filter) = Self::permanent_x_ceiling(text) => filter,
                // D-958. An ability's tap symbol, with no test for
                // activatability. Only current battlefield targets.
                f if let Some(base) = f.strip_suffix(".hasAbility Activated.hasTapCost")
                    && matches!(
                        base,
                        "Permanent"
                            | "Creature"
                            | "Land"
                            | "Battle"
                            | "Artifact"
                            | "Enchantment"
                            | "Planeswalker"
                    ) =>
                {
                    let mut s = self.permanent_selector(base)?;
                    s.mana_test = Some(card_model::ManaTest::HasTapSymbol);
                    TargetFilter::Permanent(vec![s])
                }
                "Creature" => TargetFilter::Creature,
                _ => {
                    // "Player,Planeswalker": a player, or a permanent of the other
                    // alternatives (D-105).
                    let words: Vec<&str> = text.split(',').map(str::trim).collect();
                    let mut players = words
                        .iter()
                        .copied()
                        .filter(|w| matches!(*w, "Player" | "Opponent" | "Player.Opponent"));
                    let player = players.next();
                    if players.next().is_some() {
                        self.block("filter:multiple player alternatives");
                        return None;
                    }
                    let rest: String = if let Some(word) = player {
                        words
                            .iter()
                            .filter(|w| **w != word)
                            .copied()
                            .collect::<Vec<_>>()
                            .join(",")
                    } else {
                        text.to_string()
                    };
                    let alts: Vec<_> = rest
                        .split(',')
                        .map(|part| {
                            if let Some(s) = self.battlefield_relation(part.trim())? {
                                return Some(Alt::Sel(s));
                            }
                            let alt = self.attachment_alt(part.trim())?;
                            // Only a host test independent of this spell or ability.
                            if let Alt::Sel(s) = &alt
                                && matches!(
                                    s.attachment,
                                    Some(AttachmentFilter::OnSource | AttachmentFilter::Host)
                                )
                            {
                                self.block("filter:source attachment as a target");
                                return None;
                            }
                            Some(alt)
                        })
                        .collect::<Option<_>>()?;
                    let sels: Option<Vec<Selector>> = alts
                        .into_iter()
                        .map(|a| match a {
                            Alt::Sel(s) => Some(s),
                            Alt::This | Alt::ThisWith(_) => None,
                        })
                        .collect();
                    let Some(sels) = sels else {
                        self.block("filter:Self-as-target");
                        return None;
                    };
                    if sels.iter().any(|s| s.noted.is_some()) {
                        self.block("filter:IsRemembered-as-target");
                        return None;
                    }
                    let sels = merge_bare(sels);
                    match player {
                        Some("Player") => TargetFilter::PlayerOr(sels),
                        // D-138. Limit these mixed targets to permanents
                        // we can deal damage to (CR 120.1). Removing
                        // counters can target other permanents too.
                        Some(_)
                            if !removal
                                && sels.iter().any(|s| {
                                    let supported = CardType::can_be_dealt_damage;
                                    !s.all_types.iter().any(supported)
                                        && (s.types.is_empty() || !s.types.iter().all(supported))
                                }) =>
                        {
                            self.block("target:opponent or unsupported permanent");
                            return None;
                        }
                        Some(_) => TargetFilter::OpponentOr(sels),
                        None => TargetFilter::Permanent(sels),
                    }
                }
            }
        };
        self.append_targets(chain, filter, min, max)
    }

    pub(super) fn append_targets(
        &mut self,
        chain: &mut Chain,
        filter: TargetFilter,
        min: u8,
        max: u8,
    ) -> Option<u8> {
        let first = chain.targets.len() as u8;
        for _ in 0..max {
            chain.targets.push(filter.clone());
        }
        if (min, max) != (1, 1) {
            // D-163. Forge's Card.OppOwn applies to each card. The
            // number of graveyards is a separate constraint in the text.
            let one_graveyard = if max > 1
                && matches!(
                    filter,
                    TargetFilter::CardInGraveyard {
                        whose: Who::Opponent,
                        ..
                    }
                ) {
                match (
                    self.oracle_says("from an opponent's graveyard"),
                    self.oracle_says("from your opponents' graveyards"),
                ) {
                    (true, false) => true,
                    (false, true) => false,
                    _ => {
                        self.block("targets:one opponent's graveyard");
                        return None;
                    }
                }
            } else {
                false
            };
            chain.groups.push(TargetGroup {
                pair: None,
                variable: None,
                one_graveyard,
                division: None,
                first,
                count: max,
                min,
            });
            chain.fresh_group = Some((first, max));
        }
        Some(first)
    }

    /// CR 608.2h. The two zone-specific reads name one target.
    /// Exactly one of the two can supply a value. Use its snapshot
    /// from just before the move, including any X on the stack.
    pub(super) fn returned_target_cap(&mut self, chain: &Chain, filters: &str) -> Option<Selector> {
        if !matches!(
            chain.targets.as_slice(),
            [TargetFilter::SpellOrPermanent { .. }]
        ) || !chain.groups.is_empty()
            || !matches!(
                chain.effects.as_slice(),
                [Effect::ReturnToHand {
                    what: ObjRef::Target(0)
                }]
            )
        {
            return None;
        }
        let (left, right) = filters.split_once(',')?;
        let (ty, name) = left.split_once(".cmcLE")?;
        let (other, same) = right.split_once(".cmcLE")?;
        if name != same || !matches!((ty, other), ("Instant", "Sorcery") | ("Sorcery", "Instant")) {
            return None;
        }
        let (a, b) = self
            .svar(name)?
            .strip_prefix("SVar$")?
            .split_once("/Plus.")?;
        if !matches!(
            (self.svar(a)?, self.svar(b)?),
            ("SpellTargeted$CardManaCostLKI", "Targeted$CardManaCostLKI")
                | ("Targeted$CardManaCostLKI", "SpellTargeted$CardManaCostLKI")
        ) {
            return None;
        }
        chain.refers_to_targets.set(true);
        Some(Selector {
            types: vec![CardType::Instant, CardType::Sorcery],
            mana_value_at_most: Some(Box::new(Amount::OfTarget {
                slot: 0,
                what: Measure::ManaValue,
            })),
            ..Default::default()
        })
    }

    /// D-296. A spell is chosen from the stack. In a mixed zone
    /// filter a permanent branch cannot also match a permanent spell.
    pub(super) fn stack_move_target(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        mixed: bool,
    ) -> Option<u8> {
        let zones_ok = matches!(
            (mixed, rd.get("TgtZone")),
            (_, None)
                | (false, Some("Stack"))
                | (true, Some("Stack,Battlefield" | "Battlefield,Stack"))
        );
        let min = match rd.get("TargetMin") {
            Some("0") => 0,
            None | Some("1") => 1,
            _ => {
                self.block("ChangeZone:stack target minimum");
                return None;
            }
        };
        // D-460. The maximum counts precisely the stack spells
        // this filter can name. This is not a bound on abilities.
        let any = !mixed
            && min == 0
            && chain.targets.is_empty()
            && rd.rec.get("ValidTgts") == Some("Card")
            && rd.rec.get("TargetType") == Some("Spell")
            && rd
                .rec
                .get("TargetMax")
                .and_then(|v| self.face.svars.get(v))
                .is_some_and(|s| s == "Count$ValidStack Card");
        if !zones_ok
            || rd.rec.get("Defined").is_some()
            || (!matches!(rd.get("TargetMax"), None | Some("1")) && !any)
            || !matches!(
                (mixed, rd.get("TargetType")),
                (_, None) | (false, Some("Spell"))
            )
        {
            self.block("ChangeZone:stack target parameters");
            return None;
        }
        let mut permanents = Vec::new();
        let mut spells = Vec::new();
        for branch in rd.get("ValidTgts")?.split(',').map(str::trim) {
            if !mixed || branch.starts_with("Card.inZoneStack") {
                spells.push(branch);
            } else if branch == "Creature"
                || (branch == "Creature.Other"
                    && rd.rec.head().is_some_and(|(_, api)| api == "Airbend"))
                || branch == "Permanent"
                || branch.starts_with("Permanent.")
            {
                permanents.push(self.selector(branch)?);
            } else {
                self.block("ChangeZone:ambiguous stack alternative");
                return None;
            }
        }
        let spell = match spells.as_slice() {
            ["Card" | "Card.inZoneStack"] => TargetFilter::Spell,
            ["Card.YouDontCtrl" | "Card.OppCtrl" | "Card.inZoneStack+OppCtrl"] => {
                TargetFilter::SpellMatching(Selector {
                    controller: Who::Opponent,
                    ..Default::default()
                })
            }
            ["Card.inZoneStack+Creature", "Card.inZoneStack+Planeswalker"] => {
                TargetFilter::SpellMatching(Selector {
                    types: vec![CardType::Creature, CardType::Planeswalker],
                    ..Default::default()
                })
            }
            _ => {
                let colors: Option<Vec<_>> = spells
                    .iter()
                    .map(|s| color(s.strip_prefix("Card.inZoneStack+")?))
                    .collect();
                let Some(colors) = colors.filter(|v| !v.is_empty()) else {
                    self.block("ChangeZone:stack filter");
                    return None;
                };
                TargetFilter::SpellMatching(Selector {
                    colors,
                    ..Default::default()
                })
            }
        };
        let filter = if mixed {
            if permanents.is_empty() {
                self.block("ChangeZone:missing permanent alternative");
                return None;
            }
            TargetFilter::SpellOrPermanent {
                spell: Box::new(spell),
                permanent: Box::new(TargetFilter::Permanent(permanents)),
            }
        } else {
            spell
        };
        let slot = self.append_targets(chain, filter, min, 1)?;
        if any {
            chain.groups.last_mut().expect("optional group").variable =
                Some(card_model::VariableTargets::AnyNumber);
        }
        Some(slot)
    }

    /// `e` with every reference to target slot `from` pointing at slot `to` instead.
    pub(super) fn retarget(e: &Effect, from: u8, to: u8) -> Option<Effect> {
        use serde_json::Value;
        fn walk(v: &mut Value, from: u8, to: u8) {
            match v {
                // `ObjRef`, `PlayerRef` and `TargetRef` all write a slot as {"Target": n}.
                Value::Object(m) => {
                    if m.len() == 1 && m.get("Target").and_then(Value::as_u64) == Some(from as u64)
                    {
                        m.insert("Target".to_string(), Value::from(to));
                        return;
                    }
                    m.values_mut().for_each(|x| walk(x, from, to));
                }
                Value::Array(a) => a.iter_mut().for_each(|x| walk(x, from, to)),
                _ => {}
            }
        }
        let mut v = serde_json::to_value(e).ok()?;
        walk(&mut v, from, to);
        serde_json::from_value(v).ok()
    }
}

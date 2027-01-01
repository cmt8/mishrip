//! Translate branches, sacrifices and discard choices.

use super::super::{Chain, Named, Rd, Tx, merge, player_counter_kind, require_fields};
use card_model::{
    AltKindName, Amount, Cmp, Condition, CounterTest, EachPlayerAction, Effect, HandShown, ObjRef,
    Picker, PlayerRef, Selector, TargetFilter,
};

impl<'a> Tx<'a> {
    pub(super) fn branch_effect(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        for key in ["ValidTgts", "TargetMin", "TargetMax"] {
            if rd.rec.get(key).is_some() {
                self.block(format!("Branch:{key}"));
                return None;
            }
        }
        let Some(name) = rd.get("BranchConditionSVar") else {
            self.block("Branch:no condition");
            return None;
        };
        let cmp = rd.get("BranchConditionSVarCompare").unwrap_or("GE1");
        let test = if let Some(player) = rd.get("Defined") {
            // CR 608.2h. The event fixes the player, while
            // their counters can change before resolution.
            let Some(kind) = (triggered
                && player == "TriggeredTarget"
                && self.trig.is_player(player)
                && !self.in_delayed
                && !self.in_effect)
                .then(|| self.svar(name))
                .flatten()
                .and_then(|value| {
                    player_counter_kind(value.strip_prefix("TriggeredTarget$Counters."))
                })
            else {
                self.block("Branch:Defined");
                return None;
            };
            let (cmp, n) = self.compare(cmp)?;
            Condition::Compare {
                amount: Amount::TriggeringPlayerCounters(kind),
                cmp,
                n,
            }
        } else if triggered
            && !self.in_effect
            && !self.in_delayed
            && chain.groups.is_empty()
            && chain.target_moved.is_none()
            && chain.targets == [TargetFilter::Creature]
            && matches!(cmp, "EQ1" | "GE1" | "GT0")
            && self
                .face
                .svars
                .get(name)
                .is_some_and(|s| s == "Targeted$Valid Card.equipped")
        {
            self.svar(name)?;
            // CR 301.5a and 608.2h. This is a property of the
            // target on resolution, not another target restriction.
            Condition::Is {
                what: ObjRef::Target(0),
                matches: vec![Selector {
                    attachment: Some(card_model::AttachmentFilter::Equipped(true)),
                    ..Default::default()
                }],
                negated: false,
            }
        } else if triggered
            && !self.in_effect
            && !self.in_delayed
            && chain.groups.is_empty()
            && chain.target_moved.is_none()
            && matches!(
                chain.targets.as_slice(),
                [TargetFilter::Creature | TargetFilter::Permanent(_)]
            )
            && self
                .face
                .svars
                .get(name)
                .is_some_and(|s| s.starts_with("Targeted$CardCounters."))
        {
            // CR 608.2b,h. The target restriction and the threshold
            // on the same object are checked independently.
            let kind = self.svar(name)?.strip_prefix("Targeted$CardCounters.")?;
            let kind = self.counter_kind(Some(kind))?;
            let (cmp, n) = self.compare(cmp)?;
            let (min, max) = match cmp {
                Cmp::AtLeast => (n, None),
                Cmp::AtMost => (0, Some(n)),
                Cmp::Exactly | Cmp::Not => (n, Some(n)),
            };
            Condition::Is {
                what: ObjRef::Target(0),
                matches: vec![Selector {
                    counters: vec![CounterTest { kind, min, max }],
                    ..Default::default()
                }],
                negated: cmp == Cmp::Not,
            }
        } else if triggered && name == "TriggerCount$Result" && self.trig.amount == Some(name) {
            let (cmp, n) = self.compare(cmp)?;
            Condition::Compare {
                amount: Amount::TriggeringAmount,
                cmp,
                n,
            }
        } else if triggered
            && self.trig.entered
            && matches!(self.trig.named("TriggeredCard"), Some(Named::It))
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && let Some(source) = cmp.strip_prefix("LT")
            && self
                .face
                .svars
                .get(name)
                .is_some_and(|v| v == "TriggeredCard$CardPower")
            && self
                .face
                .svars
                .get(source)
                .is_some_and(|v| v == "Count$CardPower")
        {
            self.svar(name)?;
            self.svar(source)?;
            Condition::EnteringPowerLessThanSource
        } else if matches!(cmp, "GE1" | "GT0")
            && triggered
            && self.trig.phase == Some(card_model::PhaseBoundary::FirstEnd)
            && self.trig.is_player("TriggeredPlayer")
            && self.face.svars.get(name).is_some_and(|v| {
                v == "PlayerCountDefinedTriggeredPlayer$HasPropertyattackedYouTheirCurrentTurn"
            })
        {
            self.svar(name)?;
            Condition::ActivePlayerAttackedYou
        } else if matches!(cmp, "GE1" | "GT0")
            && self.face.svars.get(name).map(String::as_str) == Some("DungeonsCompleted$Amount")
        {
            self.svar(name)?;
            Condition::CompletedDungeon
        } else if let Some(kind) = name.strip_prefix("Count$CardCounters.")
            && !self.in_effect
            && self.permanent()
            && !kind.contains([',', '+', '.', '/'])
            && kind != "ALL"
        {
            let (cmp, n) = self.compare(cmp)?;
            Condition::Compare {
                amount: Amount::CountersOnThis(self.counter_kind(Some(kind))?),
                cmp,
                n,
            }
        } else if matches!(cmp, "GE1" | "EQ1")
            && !self.in_effect
            && self.permanent()
            && self
                .face
                .svars
                .get(name)
                .is_some_and(|s| s.starts_with("Count$Valid Card.Self+counters_"))
        {
            // CR 608.2h. Ask about this source as it is now,
            // including any counters just added by earlier links.
            let range = self
                .svar(name)?
                .strip_prefix("Count$Valid Card.Self+counters_")?;
            let Some((op, kind)) = range
                .split_once('_')
                .filter(|(_, k)| !k.contains([',', '+', '.', '/']))
            else {
                self.block("Branch:source counter comparison");
                return None;
            };
            let (cmp, n) = self.compare(op)?;
            Condition::Compare {
                amount: Amount::CountersOnThis(self.counter_kind(Some(kind))?),
                cmp,
                n,
            }
        } else {
            self.checked_amount(name, cmp, false)?
        };
        let then = rd
            .get("TrueSubAbility")
            .map(|name| self.branch(name, chain, triggered, "Branch"));
        let otherwise = rd
            .get("FalseSubAbility")
            .map(|name| self.branch(name, chain, triggered, "Branch"));
        // A missing half does nothing: with one half, this is "if [the condition, or
        // its opposite], [that half]", counted the same way.
        let (test, then, otherwise) = match (then, otherwise) {
            (Some(then), Some(otherwise)) => (test, then?, Some(otherwise?)),
            (Some(then), None) => (test, then?, None),
            (None, Some(otherwise)) => {
                let otherwise = otherwise?;
                let Condition::Compare { amount, cmp, n } = test else {
                    self.block("Branch:cannot invert this comparison");
                    return None;
                };
                let opposite = match (cmp, n) {
                    (Cmp::AtLeast, 0) => None,
                    (Cmp::AtLeast, n) => Some((Cmp::AtMost, n - 1)),
                    (Cmp::AtMost, n) => n.checked_add(1).map(|n| (Cmp::AtLeast, n)),
                    (Cmp::Exactly, n) => Some((Cmp::Not, n)),
                    (Cmp::Not, n) => Some((Cmp::Exactly, n)),
                };
                let Some((cmp, n)) = opposite else {
                    self.block("Branch:a half that never happens");
                    return None;
                };
                (Condition::Compare { amount, cmp, n }, otherwise, None)
            }
            (None, None) => {
                self.block("Branch:no half");
                return None;
            }
        };
        Some(match otherwise {
            Some(otherwise) => Effect::IfElse {
                test,
                then: Box::new(then),
                otherwise: Box::new(otherwise),
            },
            None => Effect::If {
                test,
                then: Box::new(then),
            },
        })
    }

    pub(super) fn sacrifice_effect(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        // SacMessage is only a prompt (Forge SacrificeEffect).
        rd.get("SacMessage");
        let up_to = match rd.get("Optional") {
            None => false,
            Some("True") => true,
            Some(_) => {
                self.block("param:Sacrifice.Optional");
                return None;
            }
        };
        if rd.rec.get("ChangeNum") == Some("1") && rd.rec.get("Amount").is_none() && !up_to {
            // Redundant with the default Amount, the only key
            // SacrificeEffect reads for how many.
            rd.get("ChangeNum");
        }
        // "Each player sacrifices N creatures of their choice."
        let shape = (rd.get("Defined"), rd.get("SacValid"));
        let n = rd.get("Amount").unwrap_or("1").parse::<u32>().ok();
        Some(match (shape, n) {
            // CR 508.5. This attacker supplies one defender. The
            // sacrifice is mandatory and targets neither object.
            (
                (
                    Some("TriggeredDefendingPlayer"),
                    Some("Creature.leastPowerControlledByTriggeredDefendingPlayer"),
                ),
                Some(1),
            ) if triggered
                && self.in_trigger
                && !self.in_effect
                && !self.in_delayed
                && self.granting == 0
                && !self.optional_trigger
                && !up_to
                && self.trig.it_is_this
                && self.trig.it.contains(&"TriggeredAttacker")
                && chain.effects.is_empty()
                && chain.targets.is_empty()
                && rd.rec.get("ValidTgts").is_none()
                && rd.rec.get("SubAbility").is_none() =>
            {
                Effect::DefendingPlayerSacrificesWeakest
            }
            // CR 608.2h. Only the opponent is targeted.
            // Recompute the maximum when this instruction runs.
            ((None, Some("Creature.greatestPowerControlledByTargeted")), Some(1))
                if !up_to
                    && rd.rec.get("ValidTgts") == Some("Opponent")
                    && rd.rec.get("TargetMin").is_none()
                    && rd.rec.get("TargetMax").is_none() =>
            {
                if self.target(rd, chain, false) != Some(0) {
                    self.block("Sacrifice:strongest needs one targeted opponent");
                    return None;
                }
                Effect::TargetedSacrificeStrongest
            }
            // D-2488. Resolve the compared types together. Neither
            // the spell's X nor another target can supply the limit.
            ((None, Some(valid)), Some(1))
                if !up_to
                    && !self.has_x_cost
                    && chain.targets.is_empty()
                    && rd.rec.get("ValidTgts") == Some("Opponent")
                    && rd.rec.get("TargetMin").is_none()
                    && rd.rec.get("TargetMax").is_none()
                    && valid.ends_with(".cmcEQX") =>
            {
                if self.target(rd, chain, false) != Some(0) {
                    self.block("Sacrifice:greatest mana value needs one targeted opponent");
                    return None;
                }
                let Some(effect) = self.greatest_mana_sacrifice(valid, PlayerRef::Target(0)) else {
                    self.block("Sacrifice:mana comparison must match the opponent's choices");
                    return None;
                };
                effect
            }
            ((Some("Player"), Some("Creature")), Some(n)) if !up_to => {
                Effect::EachPlayer(EachPlayerAction::SacrificeCreature(n))
            }
            // "Sacrifice this."
            ((None | Some("Self"), None | Some("Self")), _)
                if rd.rec.get("ValidTgts").is_none() =>
            {
                if rd.rec.get("Amount").is_some() {
                    self.block("Sacrifice:shape");
                    return None;
                }
                if rd.rec.get("ValidCard") == Some("Card.Self") {
                    rd.get("ValidCard");
                }
                // A bare ConditionDefined names no extra condition.
                // Self is already the object being sacrificed.
                if !up_to
                    && rd.rec.get("ConditionDefined") == Some("Self")
                    && rd.rec.get("ConditionPresent").is_none()
                    && rd.rec.get("ConditionNotPresent").is_none()
                    && self.permanent()
                    && !self.in_spell
                {
                    rd.get("ConditionDefined");
                }
                if !up_to && rd.get("ConditionNotPresent").is_some() {
                    if rd.rec.get("ConditionNotPresent") != Some("Card.Self+escaped")
                        || !triggered
                        || !self.permanent()
                    {
                        self.block("Sacrifice:ConditionNotPresent");
                        return None;
                    }
                    Effect::IfElse {
                        test: Condition::CastFor(AltKindName::Escape),
                        then: Box::new(Effect::Seq(Vec::new())),
                        otherwise: Box::new(Effect::SacrificeThis),
                    }
                } else if up_to {
                    Effect::May(Box::new(Effect::SacrificeThis))
                } else {
                    Effect::SacrificeThis
                }
            }
            ((_, Some(valid)), _) if valid != "Self" => {
                let who = match self.target(rd, chain, false) {
                    Some(i)
                        if chain.targets[i as usize].allows_players()
                            && !chain.targets[i as usize].allows_permanents() =>
                    {
                        Some(PlayerRef::Target(i))
                    }
                    Some(_) => {
                        self.block("Sacrifice:shape");
                        return None;
                    }
                    None => self.player(rd, chain, triggered),
                };
                let who = who?;
                let cards = self.card_alts(valid, false)?;
                let name = rd.get("Amount").unwrap_or("1");
                let amount = if up_to
                    && who == PlayerRef::You
                    && chain.x.is_none()
                    && !self.has_x_cost
                    && self.counts_all_choices(name, &cards)
                {
                    None
                } else {
                    Some(self.amount(name, chain)?)
                };
                // Preserve the original single-selector instruction
                // for a mandatory, mergeable filter.
                if !up_to
                    && let Some(amount) = amount.as_ref()
                    && !cards.is_empty()
                    && let Some(what) = merge(&cards)
                {
                    Effect::Sacrifice {
                        who,
                        what,
                        amount: amount.clone(),
                    }
                } else {
                    Effect::SacrificeChoice {
                        who,
                        cards,
                        amount,
                        up_to,
                        greatest_mana_value: false,
                    }
                }
            }
            _ => {
                self.block("Sacrifice:shape");
                return None;
            }
        })
    }

    /// CR 608.2c, 603.12. An optional marker sometimes conflicts
    /// with the mandatory discard in the printed instruction. Require
    /// the complete draw, quantity and remembered creature test.
    fn required_discard_before_trigger(&self, rd: &Rd<'a>, chain: &Chain) -> bool {
        if !self.memory
            || self.in_trigger
            || self.in_effect
            || self.in_delayed
            || self.in_spell
            || self.granting != 0
            || !matches!(
                chain.effects.as_slice(),
                [Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(1)
                }]
            )
            || !self.oracle_says(
                "draw a card, then discard a card. when you discard a creature card this way,",
            )
        {
            return false;
        }
        let Some(next) = rd.rec.get("SubAbility") else {
            return false;
        };
        require_fields(
            rd.rec,
            &[
                ("DB", "Discard"),
                ("Defined", "You"),
                ("Mode", "TgtChoose"),
                ("Optional", "True"),
                ("NumCards", "1"),
                ("RememberDiscarded", "True"),
                ("SubAbility", next),
            ],
        )
        .is_some()
            && self.records.iter().any(|(name, r)| {
                name == next
                    && r.head() == Some(("DB", "ImmediateTrigger"))
                    && r.get("ConditionDefined") == Some("Remembered")
                    && r.get("ConditionPresent") == Some("Creature")
                    && r.get("ConditionCompare") == Some("EQ1")
            })
    }

    pub(super) fn discard_effect(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        // "Each player discards N cards" (of their choice).
        let shape = (rd.get("Defined"), rd.get("Mode"));
        let n = rd.rec.get("NumCards").unwrap_or("1").parse::<u32>().ok();
        let valid = rd.rec.get("DiscardValid");
        let optional = match rd.rec.get("Optional") {
            Some("True") if self.required_discard_before_trigger(rd, chain) => {
                rd.get("Optional");
                false
            }
            Some("True") => true,
            _ => false,
        };
        Some(match (shape, n) {
            ((None | Some("You"), Some("TgtChoose")), Some(max))
                if optional
                    && rd.rec.get("RememberDiscarded") == Some("True")
                    && valid.is_none() =>
            {
                rd.get("Optional");
                let limit = match (rd.get("AnyNumber"), rd.get("NumCards")) {
                    (Some("True"), None) if self.oracle_says("discard any number of cards") => None,
                    // D-2352. A single optional card gives the same private
                    // choice as "up to one". The link checks the actual discard.
                    (None, Some("1"))
                        if self.oracle_says(
                            "you may discard a card. when you discard a nonland card this way",
                        ) && matches!(
                            chain.effects.as_slice(),
                            [Effect::Draw {
                                who: PlayerRef::You,
                                amount: Amount::Fixed(1)
                            }]
                        ) =>
                    {
                        Some(1)
                    }
                    (None, Some(_))
                        if max > 0
                            && (self.oracle_says("discard up to")
                                || max == 2 && self.oracle_says("discard up two cards")) =>
                    {
                        Some(max)
                    }
                    _ => {
                        self.block("Discard:optional quantity differs from the card");
                        return None;
                    }
                };
                Effect::DiscardUpTo { limit }
            }
            ((Some("Player"), Some("TgtChoose")), Some(n))
                if valid.is_none() && rd.rec.get("UnlessType").is_none() =>
            {
                rd.get("NumCards");
                Effect::EachPlayer(EachPlayerAction::Discard(n))
            }
            (
                (
                    _,
                    Some(
                        mode @ ("TgtChoose" | "Hand" | "RevealYouChoose" | "LookYouChoose"
                        | "Random" | "RevealDiscardAll"),
                    ),
                ),
                _,
            ) => {
                let who = match self.target(rd, chain, false) {
                    Some(i) if chain.targets[i as usize].allows_players() => {
                        Some(PlayerRef::Target(i))
                    }
                    Some(_) => {
                        self.block("Discard:shape");
                        return None;
                    }
                    None => self.player(rd, chain, triggered),
                };
                // D-117: which cards may be discarded (Forge's `DiscardValid$`: owned
                // cards in a hand).
                // `DiscardValidDesc$` words the filter for Forge's own text: a
                // description, nothing more.
                rd.get("DiscardValidDesc");
                let cards = match rd.get("DiscardValid") {
                    None => Vec::new(),
                    Some(v) => self.resolving_filter(|tx| tx.card_alts(v, true))?,
                };
                if matches!(mode, "Hand" | "RevealDiscardAll") {
                    if rd.rec.get("NumCards").is_some() || (mode == "Hand" && !cards.is_empty()) {
                        self.block("Discard:shape");
                        return None;
                    }
                    // "Target player reveals their hand and discards all nonland
                    // cards" (CR 701.20a: the whole hand is shown first).
                    let reveal = mode == "RevealDiscardAll";
                    if reveal && self.hand_shown_by_oracle() != Some(HandShown::Revealed) {
                        self.block("Discard:look or reveal differs from the card");
                        return None;
                    }
                    Effect::DiscardHand {
                        who: who?,
                        cards,
                        reveal,
                    }
                } else {
                    let amount = self.amount(rd.get("NumCards").unwrap_or("1"), chain);
                    // CR 701.9b: who picks — the player (`TgtChoose`), the
                    // activator from the hand revealed or looked at, or nobody.
                    let (by, shown) = match mode {
                        "RevealYouChoose" => (Picker::Player(PlayerRef::You), HandShown::Revealed),
                        "LookYouChoose" => (Picker::Player(PlayerRef::You), HandShown::LookedAt),
                        "Random" => (Picker::Random, HandShown::No),
                        _ => (Picker::Owner, HandShown::No),
                    };
                    // "Reveals N cards from their hand" first: not built.
                    if rd.rec.get("RevealNumber").is_some() {
                        self.block("param:Discard.RevealNumber");
                        return None;
                    }
                    // The card's own text decides between revealing and looking
                    // (D-089): a script that differs is not compiled.
                    if !shown.is_no() && self.hand_shown_by_oracle() != Some(shown) {
                        self.block("Discard:look or reveal differs from the card");
                        return None;
                    }
                    if by == Picker::Random && !self.oracle_says("at random") {
                        self.block("Discard:at random differs from the card");
                        return None;
                    }
                    // "Discard two cards unless you discard an artifact card"
                    // (Forge's `UnlessType$`: one card of that quality satisfies the
                    // whole discard; docs/forge/effects.md §14).
                    let unless = match rd.get("UnlessType") {
                        None => Vec::new(),
                        Some(_) if mode != "TgtChoose" || !cards.is_empty() => {
                            self.block("param:Discard.UnlessType");
                            return None;
                        }
                        Some(t) => {
                            if !self.oracle_says("unless") {
                                self.block("Discard:unless differs from the card");
                                return None;
                            }
                            let alts = self.card_alts(t.trim(), true)?;
                            if alts.is_empty() {
                                self.block("param:Discard.UnlessType");
                                return None;
                            }
                            alts
                        }
                    };
                    Effect::Discard {
                        who: who?,
                        amount: amount?,
                        cards,
                        by,
                        shown,
                        unless,
                    }
                }
            }
            ((_, mode), _) => {
                self.block(format!("Discard:mode {}", mode.unwrap_or("?")));
                return None;
            }
        })
    }
}

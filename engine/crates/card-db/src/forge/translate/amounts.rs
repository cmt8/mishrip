//! Read counts, calculations and the operands available at resolution.

use super::{
    Chain, Named, Rd, SET_WHILE_RESOLVING, Tx, card_type, color, conditional_amount,
    greatest_commander_in_play_or_command, paid_discard_test, player_counter_kind,
    positive_keyword_number, shape,
};
use card_model::{
    AffectZone, Aggregate, Amount, Calc, CardType, CardZone, Color, CounterKind, Effect, Measure,
    ObjRef, PlayerRef, Selector, TargetFilter, TargetRef, Who,
};

impl<'a> Tx<'a> {
    /// A numeric parameter of an effect in a chain.
    pub(super) fn amount(&mut self, text: &str, chain: &mut Chain) -> Option<Amount> {
        // D-2278. The matching entry and recipient are checked
        // together by the ability validator.
        if self.in_trigger
            && self.trig.entered
            && !self.in_delayed
            && !self.in_effect
            && self.granting == 0
            && !self.has_x_cost
            && chain.x.is_none()
            && let Some(kind) = self
                .face
                .svars
                .get(text)
                .and_then(|v| v.strip_prefix("Count$ThisTurnEntered_Battlefield_"))
                .and_then(|v| v.strip_suffix(".YouCtrl+!TriggeredCard"))
                .and_then(card_model::CreatureType::named)
        {
            self.svar(text)?;
            return Some(Amount::OtherEntrantsThisTurn(kind));
        }
        // D-1517. The second SVar scales the announced X. It
        // never changes the mana payment or the spell's mana value.
        if self.in_spell
            && !self.in_trigger
            && !self.in_delayed
            && !self.in_effect
            && self.has_x_cost
            && chain.x.is_none()
            && !self.permanent()
            && self.face.keywords.iter().any(|k| k == "Bargain")
            && let Some(factor) = self
                .face
                .svars
                .get(text)
                .and_then(|s| s.strip_prefix("SVar$X/Times."))
            && self
                .face
                .svars
                .get(factor)
                .is_some_and(|v| v == "Count$Bargained.2.1")
            && self.face.svars.get("X").is_some_and(|v| v == "Count$xPaid")
        {
            self.used_svars
                .extend([text.to_string(), factor.to_string(), "X".into()]);
            return Some(Amount::IfBargained {
                then: 2,
                otherwise: 1,
                times_x: true,
            });
        }
        // CR 107.3c. An exile-origin multiplier refers to the
        // same X that was measured on casting this spell.
        if self.in_spell
            && !self.in_trigger
            && !self.in_effect
            && let Some((name, Amount::AtCast(_))) = &chain.x
            && let Some((left, right)) = self
                .face
                .svars
                .get(text)
                .and_then(|s| s.strip_prefix("SVar$"))
                .and_then(|s| s.split_once("/Times."))
            && left == name
            && self
                .face
                .svars
                .get(right)
                .is_some_and(|v| v == "Count$wasCastFromExile.2.0")
        {
            self.used_svars.insert(text.to_string());
            self.used_svars.insert(right.to_string());
            return Some(Amount::IfCastFrom {
                zone: AffectZone::Exile,
                then: Box::new(Amount::Calc(Box::new(Amount::X), Calc::Times(2))),
                otherwise: 0,
            });
        }
        if chain.tap_x && text == "X" {
            return Some(Amount::X);
        }
        if let Ok(n) = text.trim_start_matches('+').parse::<u32>() {
            return Some(Amount::Fixed(n));
        }
        // D-2370. A card reaching a hand went to its owner, even
        // if the departing permanent had a different controller.
        if self.memory
            && !self.in_effect
            && !self.each_memory
            && chain.changed_to_hand
            && matches!(chain.effects.as_slice(), [Effect::Note(batch)] if {
                let action=match batch.as_ref() {
                    Effect::EachTarget(op)=>op.as_ref(),
                    op=>op,
                };
                matches!(action,Effect::ReturnToHand{what:card_model::ObjRef::Target(_)})
            })
            && self.svar(text) == Some("Remembered$Valid Card.YouOwn")
        {
            return Some(Amount::Noted(vec![Selector {
                owner: Who::You,
                token: Some(false),
                ..Default::default()
            }]));
        }
        // CR 608.2h, 701.8. Destruction records the controller
        // immediately before the move, including for a stolen creature.
        if self.memory
            && !self.in_effect
            && !self.each_memory
            && matches!(chain.effects.as_slice(), [Effect::Note(batch)] if matches!(**batch, Effect::DestroyAll(_)))
            && self.svar(text) == Some("RememberedLKI$Valid Card.YouCtrl")
        {
            return Some(Amount::Noted(vec![Selector {
                controller: Who::You,
                ..Default::default()
            }]));
        }
        // D-1067, D-1553. Count qualifying opponents once
        // each. Apply a fixed addition only to that final count.
        if let Some(test) = text.strip_prefix("PlayerCountOpponents$HasPropertycontrols") {
            let (test, bonus) = match test.split_once("/Plus.") {
                None => (test, None),
                Some((test, n)) => {
                    let Ok(n) = n.parse::<u32>() else {
                        self.block("expr:unsupported opponent count addition");
                        return None;
                    };
                    (test, Some(n))
                }
            };
            let (kind, power_min) = match test.strip_prefix("Creature.powerGE") {
                Some(n) => {
                    let Ok(power) = n.parse::<i32>() else {
                        self.block("expr:unsupported opponent creature power");
                        return None;
                    };
                    (CardType::Creature, Some(power))
                }
                None => match card_type(test) {
                    Some(
                        t @ (CardType::Artifact
                        | CardType::Creature
                        | CardType::Enchantment
                        | CardType::Land
                        | CardType::Planeswalker
                        | CardType::Battle),
                    ) => (t, None),
                    _ => {
                        self.block("expr:unsupported opponent permanent test");
                        return None;
                    }
                },
            };
            let count = Amount::Among {
                of: Selector {
                    controller: Who::Opponent,
                    types: vec![kind],
                    power_min,
                    ..Selector::default()
                },
                what: card_model::Aggregate::Controllers,
            };
            return Some(match bonus {
                None => count,
                Some(n) => Amount::Calc(Box::new(count), Calc::Plus(n)),
            });
        }
        // D-1143. Both operands must refer to the triggering spell,
        // and the payment comes from this cast even if countered.
        if self.in_trigger
            && self.trig.spell
            && let Some((value, paid)) = text
                .strip_prefix("SVar$")
                .and_then(|s| s.split_once("/Minus."))
            && self.svar(value) == Some("TriggeredCard$CardManaCost")
            && self.svar(paid) == Some("TriggeredCard$CastTotalManaSpent")
        {
            return Some(Amount::TriggeringSpellManaShortfall);
        }
        // D-1376. This reader follows both halves of the reveal
        // and inspects only actual graveyard objects.
        if self.memory
            && chain.noted_at == Some("Revealed")
            && self
                .face
                .svars
                .get(text)
                .is_some_and(|v| v == "Count$ValidGraveyard Card.IsRemembered")
        {
            self.svar(text)?;
            return Some(Amount::NotedInGraveyard(None));
        }
        // D-204. One counter instruction remembered one spell's mana
        // value. As in D-113's delayed case, even an uncounterable
        // spell supplies its value. Do not accept other remembered lists.
        if self.memory
            && chain.countered == Some((0, false, true))
            && chain.targets.len() == 1
            && matches!(
                chain.effects.as_slice(),
                [Effect::Counter {
                    what: TargetRef::Target(0)
                }]
            )
            && self
                .face
                .svars
                .get(text)
                .is_some_and(|v| v == "Count$RememberedNumber")
        {
            self.svar(text)?;
            chain.refers_to_targets.set(true);
            return Some(Amount::OfTarget {
                slot: 0,
                what: Measure::ManaValue,
            });
        }
        // "You gain life equal to the life lost this way": Forge's life loss sets
        // `AFLifeLost` to what the players lost as it resolves. It is the instruction just
        // before this one in the chain.
        if text == "AFLifeLost" {
            if matches!(chain.effects.last(), Some(Effect::LoseLife { .. })) {
                self.used_svars.insert(text.to_string());
                return Some(Amount::LifeLostThisWay);
            }
            self.block("expr:AFLifeLost not after a life loss");
            return None;
        }
        // CR 107.1b. The operand powers may be negative, so
        // don't truncate either to an unsigned amount first.
        if self.in_trigger
            && !self.in_effect
            && self.trig.it_is_this
            && self.trig.is_player("TriggeredDefendingPlayer")
            && chain.targets.len() == 1
            && chain.groups.is_empty()
            && matches!(
                chain.effects.last(),
                Some(Effect::Tap {
                    what: ObjRef::Target(0)
                })
            )
            && let Some((left, right)) = self
                .svar(text)
                .and_then(|s| s.strip_prefix("SVar$"))
                .and_then(|s| s.split_once("/Minus."))
            && self.svar(left) == Some("ParentTargeted$CardPower")
            && self.svar(right) == Some("Count$CardPower")
        {
            chain.refers_to_targets.set(true);
            return Some(Amount::TargetPowerExcess { slot: 0 });
        }
        // D-115: about the player of a repetition — counted for each of them.
        if self.each.is_some()
            && let Some(a) = self.per_player_amount(text)
        {
            return a;
        }
        self.chain_targets = Some(chain.targets.len());
        self.read_target = false;
        let a = if self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && !self.has_x_cost
            && self
                .face
                .svars
                .get(text)
                .is_some_and(|v| v == "Count$TimesMutated")
            && (self.in_trigger && self.trig.mutated
                || !self.in_trigger
                    && !self.in_spell
                    && self.from_zone == card_model::ActivationZone::Battlefield
                    && matches!(self.face.abilities.as_slice(), [r] if r.head()==Some(("AB","DealDamage")) && r.get("NumDmg")==Some(text)
                    && r.get("SubAbility").is_none()))
        {
            self.used_svars.insert(text.to_string());
            Some(Amount::TimesMutated)
        } else if self.face.svars.get(text).is_some_and(|value| {
            value.starts_with("TargetedPlayer$Valid ")
                || value.starts_with("TargetedPlayer$ValidGraveyard ")
                || value.split('/').next() == Some("Count$ValidLibrary Card.TargetedPlayerOwn")
                || (value.starts_with("Count$Valid ") && value.ends_with("TargetedPlayerCtrl"))
        }) {
            self.target_player_count(text, chain)
        } else {
            self.expr(text)
        };
        self.chain_targets = None;
        if std::mem::take(&mut self.read_target) {
            chain.refers_to_targets.set(true);
        }
        let a = a?;
        // D-161, D-192. A derived amount must not overwrite the X
        // used to choose targets or the one paid for an entering object.
        let spell_x = self.has_x_cost
            && ((self.in_trigger
                && (self.trig.cast_this || (self.trig.entered && self.trig.it_is_this)))
                || chain.groups.iter().any(|g| g.variable.is_some()));
        if (spell_x || (self.in_trigger && (self.trig.cycle_x || self.trig.monstrous_x)))
            && (a == Amount::X || matches!(&a, Amount::Calc(base, _) if **base == Amount::X))
        {
            if chain.x.is_some() {
                self.block("expr:two-variables");
                return None;
            }
            return Some(a);
        }
        if let Amount::CountersOnTarget { slot, .. } = a
            && (!matches!(
                chain.targets.get(slot as usize),
                Some(TargetFilter::Creature | TargetFilter::Permanent(_))
            ) || !chain.groups.is_empty())
        {
            self.block("expr:counter count requires a single permanent target");
            return None;
        }
        match a {
            // The announced X of the cost, a property of the triggering object or of the
            // target: used directly, where it is needed (CR 608.2h).
            Amount::X
            | Amount::ChosenOrRevealedPower { .. }
            | Amount::IfBargained { .. }
            | Amount::CastSnowMana
            | Amount::CommanderCasts
            | Amount::LinkedCardCount
            | Amount::Outcome(_)
            | Amount::TriggeringPower
            | Amount::AmassedPower
            | Amount::TriggeringToughness
            | Amount::EnteringStatDifference
            | Amount::EnteringManaValue
            | Amount::TriggeringAmount
            | Amount::TriggeringMatches { .. }
            | Amount::SourceEnteredThisTurn(_)
            | Amount::DepartedAurasYouControlled
            | Amount::DepartedCounters(_)
            | Amount::TriggeringPlayerSpellCount
            | Amount::TriggeringSpellManaSpent
            | Amount::TriggeringSpellConverge
            | Amount::TriggeringSpellColors
            | Amount::TriggeringCommanderCasts
            | Amount::TriggeringSpellManaValue
            | Amount::TriggeringSpellX
            | Amount::PaidDiscard(_)
            | Amount::PaidCounterGroups(_)
            | Amount::YourSacrificedToughness
            | Amount::OtherSpellManaValue
            | Amount::SacrificedPower
            | Amount::PaidSacrifice(_)
            | Amount::OfTarget { .. }
            | Amount::CountersOnTarget { .. }
            | Amount::DrawnBy(_)
            | Amount::HandOf(_)
            | Amount::LifeOf(_)
            | Amount::OpponentsWithLargerHands
            | Amount::OpponentsWithHandAtMost(_)
            | Amount::LibraryOf(_) => Some(a),
            // CR 107.3a, 608.2h (D-678). A multiple of the cost's X
            // is local to this instruction. Assigning it back to X would
            // change a subsequent instruction that uses the original X.
            Amount::Calc(ref base, Calc::Times(_))
                if self.has_x_cost
                    && !self.in_trigger
                    && **base == Amount::X
                    && chain.x.is_none() =>
            {
                Some(a)
            }
            Amount::Calc(ref base, Calc::Minus(_))
                if matches!(**base, Amount::LibraryOf(PlayerRef::Target(_))) =>
            {
                Some(a)
            }
            // D-2575. A scaled count still belongs to the roll.
            // The spell's announced X remains the number of dice.
            Amount::Calc(ref base, Calc::Times(_))
                if matches!(
                    **base,
                    Amount::Outcome(
                        card_model::Outcome::OddDice
                            | card_model::Outcome::EvenDice
                            | card_model::Outcome::MaximumDice
                    )
                ) =>
            {
                Some(a)
            }
            // Each instruction reads the named player at resolution.
            // Two fractions in one chain need separate operands.
            Amount::Calc(ref base, Calc::HalfUp | Calc::HalfDown)
                if matches!(**base, Amount::LifeOf(_) | Amount::LibraryOf(_)) =>
            {
                Some(a)
            }
            // "Twice its power" refers directly to the damage source too.
            Amount::Calc(ref base, Calc::Times(_))
                if self.damage_parent.is_some() && matches!(**base, Amount::OfTarget { .. }) =>
            {
                Some(a)
            }
            Amount::GraveyardArrivalTypes
            | Amount::DistinctTypesDiscarded
            | Amount::OpponentsUnableToDiscard => Some(a),
            Amount::Calc(ref base, Calc::Times(_))
                if **base == Amount::OpponentsUnableToDiscard =>
            {
                Some(a)
            }
            // About what an earlier instruction did: counted as this one is applied.
            Amount::Noted(_) | Amount::NotedInGraveyard(_) | Amount::NotedTotal(_) => Some(a),
            // Read off the battlefield: worked out once for the whole resolution (CR
            // 608.2h), as "X".
            _ => match &chain.x {
                None => {
                    chain.x = Some((text.to_string(), a));
                    chain.x_at = chain.effects.len();
                    Some(Amount::X)
                }
                Some((name, _)) if name == text => Some(Amount::X),
                // CR 608.2h. Read another expression at the instruction
                // that uses it. Keep the first binding intact across it.
                Some(_)
                    if !self.has_x_cost
                        && (a.stands_alone()
                            || matches!(&a, Amount::Calc(base, _) if matches!(**base, Amount::Noted(_) | Amount::NotedTotal(_))))
                        && !chain.independent.iter().any(|s| s == text) =>
                {
                    chain.independent.push(text.to_string());
                    Some(a)
                }
                Some(_) => {
                    self.block("expr:two-variables");
                    None
                }
            },
        }
    }

    /// D-115: an amount in the body of a `RepeatEach` over players that is about the player
    /// of the repetition (`RememberedPlayerCtrl`, `PlayerCountRemembered$…`) — or, where the
    /// body remembers cards of its own, about those cards — as [`Amount::PerPlayer`]: the
    /// same expression about "you", counted for each player as if they were "you". `None`:
    /// not such an amount (read as usual). Nothing in it may be about "you" (it would be
    /// read as that player), the event, a target or anything else remembered.
    pub(super) fn per_player_amount(&mut self, name: &str) -> Option<Option<Amount>> {
        let v = self.face.svars.get(name)?.clone();
        let about_player = v.contains("RememberedPlayer") || v.contains("PlayerCountRemembered$");
        let own = self.each_memory
            && (v.starts_with("Remembered$") || v.starts_with("Count$RememberedSize"));
        if !about_player && !own {
            return None;
        }
        self.used_svars.insert(name.to_string());
        let refuse = |tx: &mut Self, why: &str| {
            tx.block(format!("RepeatEach:an amount about that player {why}"));
            Some(None)
        };
        // D-2125. The inner controller of this Valid count
        // is the remembered player, regardless of the defender.
        if v == "PlayerCountRemembered$Valid Creature.YouCtrl+attacking" {
            return Some(Some(Amount::PerPlayer(Box::new(Amount::Count(Selector {
                types: vec![CardType::Creature],
                controller: Who::You,
                attacking: Some(true),
                ..Selector::default()
            })))));
        }
        for word in ["You", "Opp", "Targeted", "Triggered", "Imprinted", "SVar$"] {
            if v.contains(word) {
                return refuse(self, &format!("and {word}"));
            }
        }
        if v == "PlayerCountRemembered$CardsDrawn" {
            return Some(Some(Amount::PerPlayer(Box::new(Amount::DrawnBy(
                PlayerRef::You,
            )))));
        }
        if v == "Count$Valid Creature.attacking RememberedPlayer" {
            return Some(Some(Amount::PerPlayer(Box::new(Amount::Count(Selector {
                types: vec![CardType::Creature],
                combat_relation: Some(card_model::CombatRelation::AttackingYou),
                ..Selector::default()
            })))));
        }
        // CR 608.2h. Read each player's current library size,
        // then round their own share before applying replacements.
        if v == "PlayerCountRemembered$LifeTotal/ThirdUp" {
            let life = Amount::LifeOf(PlayerRef::You);
            return Some(Some(Amount::Calc(
                Box::new(Amount::PerPlayer(Box::new(life))),
                Calc::ThirdUp,
            )));
        }
        if v == "PlayerCountRemembered$CardsInLibrary/HalfUp" {
            let size = Amount::LibraryOf(PlayerRef::You);
            return Some(Some(Amount::Calc(
                Box::new(Amount::PerPlayer(Box::new(size))),
                Calc::HalfUp,
            )));
        }
        let mut t = v.clone();
        for (from, to) in [
            ("PlayerCountRemembered$LifeTotal", "Count$YourLifeTotal"),
            (
                "PlayerCountRemembered$LifeLostThisTurn",
                "Count$LifeYouLostThisTurn",
            ),
            ("RememberedPlayerCtrl", "YouCtrl"),
        ] {
            t = t.replace(from, to);
        }
        // What the body remembered in this repetition: the player's own cards (the body's
        // remembering instruction is that player's, `Tx::repeat_each`).
        if self.each_memory {
            if let Some(rest) = t.strip_prefix("Remembered$Amount") {
                t = format!("Remembered$Valid Card.YouCtrl{rest}");
            } else if let Some(rest) = t.strip_prefix("Count$RememberedSize") {
                t = format!("Remembered$Valid Card.YouCtrl{rest}");
            }
        }
        let t = t
            .strip_prefix("RememberedLKI$Valid ")
            .map_or(t.clone(), |r| format!("Remembered$Valid {r}"));
        let noted = t.starts_with("Remembered$Valid ");
        if t.replace("Remembered$Valid ", "").contains("Remembered") {
            return refuse(self, "of this shape");
        }
        let a = if noted {
            // Those cards that player controls (or last controlled: CR 608.2h).
            if !self.memory || self.in_effect {
                return refuse(self, "and cards not remembered here");
            }
            let (head, math) = match t.split_once('/') {
                Some((h, m)) => (h.to_string(), Some(m.to_string())),
                None => (t.clone(), None),
            };
            let filter = &head["Remembered$Valid ".len()..];
            if filter.contains('$') {
                return refuse(self, "of this shape");
            }
            let cards = match self.card_alts(filter, true) {
                Some(c) => c,
                None => return Some(None),
            };
            if cards
                .iter()
                .any(|s| s.controller != Who::You || s.owner != Who::Any)
            {
                return refuse(self, "not about the cards they control");
            }
            let base = Amount::Noted(cards);
            match math {
                None => base,
                Some(m) => {
                    // The arithmetic of the same expression, on a plain number.
                    match self.expr_text(&format!("Number$0/{m}"), 0) {
                        Some(Amount::Calc(_, op)) => Amount::Calc(Box::new(base), op),
                        _ => return Some(None),
                    }
                }
            }
        } else {
            match self.expr_text(&t, 0) {
                Some(a) => a,
                None => return Some(None),
            }
        };
        // `Calc` outside, `PerPlayer` inside: "twice the number of … that player controls".
        Some(Some(match a {
            Amount::Calc(base, op) => Amount::Calc(Box::new(Amount::PerPlayer(base)), op),
            other => Amount::PerPlayer(Box::new(other)),
        }))
    }

    /// D-1020. Treat "you" in the count as the one targeted
    /// player. The rest of the chain still uses the controller.
    fn target_player_count(&mut self, name: &str, chain: &Chain) -> Option<Amount> {
        if !matches!(
            chain.targets.as_slice(),
            [TargetFilter::Player | TargetFilter::Opponent]
        ) || !chain.groups.is_empty()
            || self.each.is_some()
        {
            self.block("expr:targeted count needs one player");
            return None;
        }
        let value = self.svar(name)?;
        // CR 400.3, 608.2h. Cards in libraries owned by the target
        // are exactly the cards in that player's library. Use its
        // live size without inspecting any of the cards.
        if let Some(suffix) = value.strip_prefix("Count$ValidLibrary Card.TargetedPlayerOwn") {
            chain.refers_to_targets.set(true);
            let size = Amount::LibraryOf(PlayerRef::Target(0));
            if suffix.is_empty() {
                return Some(size);
            }
            if let Some(n) = suffix
                .strip_prefix("/Minus.")
                .and_then(|x| x.parse::<u32>().ok())
            {
                return Some(Amount::Calc(Box::new(size), Calc::Minus(n)));
            }
            self.block("expr:unsupported targeted library arithmetic");
            return None;
        }
        let base = if let Some(text) = value
            .strip_prefix("Count$Valid ")
            .and_then(|v| v.strip_suffix("TargetedPlayerCtrl"))
        {
            // CR 608.2h. Translate only an unambiguous permanent
            // count. The relative controller changes, no other player
            // reference in this selector can change perspective.
            let kind = text
                .strip_suffix('.')
                .or_else(|| text.strip_suffix(".tapped+"))
                .or_else(|| text.strip_suffix(".nonBasic+"))?;
            if !matches!(
                kind,
                "Permanent" | "Creature" | "Land" | "Artifact" | "Enchantment" | "Planeswalker"
            ) {
                self.block("expr:unsupported permanent count for targeted controller");
                return None;
            }
            Amount::Count(self.selector(&format!("{text}YouCtrl"))?)
        } else {
            let filter = value.strip_prefix("TargetedPlayer$")?;
            self.expr_text(&format!("Count${filter}"), 0)?
        };
        if !base.is_target_player_count() {
            self.block("expr:count not restricted to that player");
            return None;
        }
        chain.refers_to_targets.set(true);
        Some(Amount::ForTargetedPlayer(Box::new(base)))
    }

    /// D-1182, D-2575. Tally names exist only inside this roll's
    /// continuation. Resolve them both as direct parameters and at
    /// the head of SVar arithmetic, before looking for a definition.
    fn die_tally(&self, name: &str) -> Option<Amount> {
        use card_model::Outcome::{EvenDice, MaximumDice, OddDice};
        let (_, kind @ (OddDice | MaximumDice)) = self.outcome? else {
            return None;
        };
        Some(Amount::Outcome(match name {
            "OddResults" => OddDice,
            "EvenResults" => EvenDice,
            "MaxRolls" if kind == MaximumDice => MaximumDice,
            _ => return None,
        }))
    }

    /// The value of a script variable (`SVar:X:Count$…`).
    pub(super) fn expr(&mut self, name: &str) -> Option<Amount> {
        // AbilityUtils.calculateAmount accepts the Count expression
        // itself in a numeric parameter, with the same restrictions.
        if self.memory
            && !self.in_effect
            && matches!(
                name,
                "Count$RememberedSize"
                    | "Remembered$Amount/Plus.1"
                    | "Remembered$CardPower"
                    | "Remembered$CardToughness"
                    | "Remembered$CardManaCost"
            )
        {
            return self.expr_text(name, 0);
        }
        if self.in_trigger
            && !self.in_effect
            && (((self.trig.mill_batch || self.trig.player_counter_batch)
                && name == "TriggerCount$Amount")
                || (self.trig.amount == Some("TriggerCount$DamageAmount")
                    && name == "TriggerCount$DamageAmount")
                || (self.trig.died_self && name == "TriggeredCard$CardPower"))
        {
            return self.expr_text(name, 0);
        }
        if matches!(
            name,
            "TriggeredSpellAbility$CardManaCostLKI"
                | "Count$YourSpeed"
                | "Count$DifferentCounterKinds_Card.Self"
                | "Count$CountersRemovedThisTurn ENERGY You"
                | "PlayerCountHasLost$Amount"
                | "PlayerCountRegisteredOpponents$HasPropertyLostLifeThisTurn"
                | "PlayerCountOpponents$HasPropertyLostLifeThisTurn"
                | "PlayerCountOpponents$HasPropertylifeLTCount$YourLifeTotal"
                | "PlayerCountOpponents$HasPropertyhasFewerCreaturesInPlayThanYou"
                | "PlayerCountOpponents$HasPropertyhasFewerLandsInPlayThanYou"
        ) || name.starts_with("Count$Valid ")
            || name.starts_with("Count$ValidGraveyard,Exile ")
        {
            return self.expr_text(name, 0);
        }
        if let Some(tally) = self.die_tally(name) {
            return Some(tally);
        }
        if self.other_die == Some(name) {
            return Some(Amount::Outcome(card_model::Outcome::OtherRoll));
        }
        if let Some((bound, result)) = self.outcome
            && bound == name
            && !name.is_empty()
        {
            if self.trig.amount == Some("Count$TriggerRememberAmount") {
                self.block("expr:roll result outside its resolution");
                return None;
            }
            return Some(Amount::Outcome(result));
        }
        // `AFLifeLost` and its kind: Forge's effects write their result into an SVar of
        // this name ("will be set by LoseLife"); the script only holds the starting value
        // (`Number$0`), which is not what the card means (D-078).
        if name
            .strip_prefix("AF")
            .is_some_and(|r| r.starts_with(char::is_uppercase))
        {
            self.block(format!("expr:set by an effect {name}"));
            return None;
        }
        if SET_WHILE_RESOLVING.contains(&name) {
            self.block(format!("expr:set while resolving {name}"));
            return None;
        }
        let Some(v) = self.svar(name) else {
            self.block(format!("expr:undefined {name}"));
            return None;
        };
        self.expr_text(v, 0)
    }

    /// An expression: a value, optionally followed by one arithmetic suffix
    /// (docs/forge/script-format.md §6.6: only the first `/…` counts).
    pub(super) fn expr_text(&mut self, v: &str, depth: u8) -> Option<Amount> {
        // D-2801. A payment record, available only to this ordinary
        // activated ability. The validator pairs it with a single cost.
        if depth == 0
            && !self.in_trigger
            && !self.in_spell
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.permanent()
            && let Some(suffix) = v.strip_prefix("SVar$CostCountersRemoved")
        {
            let whole = Amount::PaidCounterGroups(core::num::NonZeroU32::MIN);
            return match suffix {
                "" => Some(whole),
                "/Twice" => Some(Amount::Calc(Box::new(whole), Calc::Times(2))),
                _ if let Some(n) = suffix
                    .strip_prefix("/DivideEvenlyDown.")
                    .and_then(|s| s.parse().ok())
                    .and_then(core::num::NonZeroU32::new) =>
                {
                    Some(Amount::PaidCounterGroups(n))
                }
                _ => {
                    self.block("expr:unsupported payment counter arithmetic");
                    None
                }
            };
        }
        if v == "TriggerObjectsCards$CardTypes"
            && self.in_trigger
            && self.trig.grouped_library_arrivals
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
        {
            return Some(Amount::GraveyardArrivalTypes);
        }
        // CR 701.9. Validation checks that exactly one
        // compulsory discard per opponent supplied the record.
        if self.memory
            && !self.in_effect
            && self.in_trigger
            && v == "PlayerCountOpponents$Amount/Minus.Remembered$Amount"
        {
            return Some(Amount::OpponentsUnableToDiscard);
        }
        if depth > 4 {
            self.block("expr:too deep");
            return None;
        }
        if v == "DungeonsCompleted$Amount" {
            return Some(Amount::CompletedDungeons);
        }
        // D-1152, D-1692. Read the subtraction and absolute value
        // together. Ordinary unsigned amounts discard negative power.
        if self.in_trigger
            && !self.in_effect
            && let Some(name) = v.strip_prefix("SVar$").and_then(|s| s.strip_suffix("/Abs"))
            && let Some((left, right)) = self.svar(name).and_then(|s| s.split_once("/Minus."))
            && !right.is_empty()
            && !right.bytes().all(|c| c.is_ascii_digit())
            && let Some((subject, a)) = left.split_once('$')
            && let Some((other, b)) = self.svar(right).and_then(|s| s.split_once('$'))
            && subject == other
            && matches!(
                (a, b),
                ("CardPower", "CardToughness") | ("CardToughness", "CardPower")
            )
            && (self.trig.entered && subject == "TriggeredCard"
                || matches!(subject, "TriggeredAttacker" | "TriggeredBlocker"))
            && matches!(self.trig.named(subject), Some(Named::It))
        {
            return Some(Amount::EnteringStatDifference);
        }
        // "For each other instant and sorcery spell you've cast before it this turn", in a
        // "whenever you cast an instant or sorcery spell" trigger: Forge counts the spells
        // of the filter cast this turn (this one included) as the trigger ran; the engine
        // counts the trigger's own kind as it triggers (`EventFacts::amount`).
        if let Some(kinds) = &self.cast_kinds
            && let Some(filter) = v
                .strip_prefix("TriggerObjectsCurrentCastSpells$Valid ")
                .and_then(|f| f.strip_suffix("/Minus.1"))
        {
            let mut named: Vec<CardType> = Vec::new();
            for alt in filter.split(',') {
                match alt.trim().strip_suffix(".YouCtrl").and_then(card_type) {
                    Some(t) => named.push(t),
                    None => {
                        named.clear();
                        break;
                    }
                }
            }
            let mut a = named.clone();
            let mut b = kinds.clone();
            a.sort();
            a.dedup();
            b.sort();
            b.dedup();
            if !named.is_empty() && a == b {
                return Some(Amount::TriggeringAmount);
            }
        }
        let (head, math) = match v.split_once('/') {
            Some((h, m)) => (h, Some(m)),
            None => (v, None),
        };
        let base = self.expr_head(head, v, depth)?;
        let Some(math) = math else {
            return Some(base);
        };
        let (op, n) = match math.split_once('.') {
            Some((op, n)) => (op, n.parse::<u32>().ok()),
            None => (math, None),
        };
        // D-632, D-1823. Two independent counts. LimitMin makes
        // the right count a floor and LimitMax makes it a ceiling.
        if matches!(op, "Plus" | "LimitMin" | "LimitMax")
            && let Some((_, name)) = math.split_once('.')
            && n.is_none()
            && let Some(rhs) = self.svar(name)
        {
            fn term(a: Amount) -> Option<(CardZone, Selector)> {
                match a {
                    Amount::Count(sel) => Some((CardZone::Battlefield, sel)),
                    Amount::CardsIn {
                        zone: CardZone::Graveyard,
                        mut cards,
                    } if cards.len() == 1 => Some((CardZone::Graveyard, cards.pop()?)),
                    _ => None,
                }
            }
            let right = self.expr_text(rhs, depth + 1)?;
            // CR 608.2i. Only distinct, disjoint origins make
            // addition equivalent to a single count of alternatives.
            if op == "Plus" {
                let origin = |a: &Amount| match a {
                    Amount::EnteredThisTurn {
                        to: AffectZone::Graveyard,
                        from: Some(z),
                        what,
                    } if what.as_slice()
                        == [Selector {
                            owner: Who::You,
                            ..Selector::default()
                        }] =>
                    {
                        Some(*z)
                    }
                    _ => None,
                };
                use AffectZone::{Hand, Library};
                if matches!(
                    (origin(&base), origin(&right)),
                    (Some(Hand), Some(Library)) | (Some(Library), Some(Hand))
                ) {
                    return Some(Amount::graveyard_from_hand_or_library());
                }
            }
            // D-1207. Each category has its own limit. Two cards
            // of one kind do not satisfy the missing category.
            if op == "Plus"
                && let (Amount::Calc(left, Calc::AtMost(1)), Amount::Calc(right, Calc::AtMost(1))) =
                    (&base, &right)
                && let (Some((CardZone::Graveyard, first)), Some((CardZone::Graveyard, second))) =
                    (term(*left.clone()), term(*right.clone()))
            {
                return Some(Amount::InGraveyards {
                    cards: vec![first, second],
                    what: card_model::GraveyardProperty::Represented,
                });
            }
            let (Some((a, first)), Some((b, second))) = (term(base), term(right)) else {
                self.block(if op == "Plus" {
                    "expr:unsupported sum of amounts"
                } else {
                    "expr:unsupported comparison of counts"
                });
                return None;
            };
            if op != "Plus" {
                return Some(Amount::ExtremeCountPair {
                    zones: [a, b],
                    filters: Box::new([first, second]),
                    greatest: op == "LimitMin",
                });
            }
            return Some(Amount::CountPair {
                zones: [a, b],
                filters: Box::new([first, second]),
            });
        }
        let calc = match (op, n) {
            ("Plus", Some(n)) => Some(Calc::Plus(n)),
            ("Minus", Some(n)) => Some(Calc::Minus(n)),
            ("NMinus", Some(n)) => Some(Calc::From(n)),
            ("Times", Some(n)) => Some(Calc::Times(n)),
            ("LimitMax", Some(n)) => Some(Calc::AtMost(n)),
            ("LimitMin", Some(n)) => Some(Calc::AtLeast(n)),
            // D-1725. Accept only counts. Power, toughness and
            // other signed quantities need signed arithmetic.
            ("Mod", Some(n))
                if matches!(
                    base,
                    Amount::Count(_) | Amount::CountersOnThis(_) | Amount::AllCountersOnThis
                ) =>
            {
                core::num::NonZeroU32::new(n).map(Calc::Remainder)
            }
            ("Twice", None) => Some(Calc::Times(2)),
            ("Thrice", None) => Some(Calc::Times(3)),
            ("HalfUp", None) => Some(Calc::HalfUp),
            ("HalfDown", None) => Some(Calc::HalfDown),
            _ => None,
        };
        match calc {
            // CR 107.1b: an increment or a subtraction from a constant
            // could turn a negative signed value into a positive result.
            Some(Calc::Plus(_) | Calc::From(_))
                if matches!(
                    base,
                    Amount::SacrificedPower
                        | Amount::PaidSacrifice(card_model::SacrificeMeasure::Toughness)
                ) =>
            {
                self.block("expr:signed sacrifice arithmetic");
                None
            }
            Some(calc) => Some(Amount::Calc(Box::new(base), calc)),
            None => {
                self.block(format!("expr:math {}", shape(op)));
                None
            }
        }
    }

    /// The value part of an expression (`whole` is for naming a blocker).
    fn expr_head(&mut self, v: &str, whole: &str, depth: u8) -> Option<Amount> {
        // CR 118.8. Only the linked, printed optional cost.
        if let Some((yes, no)) = v
            .strip_prefix("Count$OptionalGenericCostPaid.")
            .and_then(|s| s.split_once('.'))
            && !self.permanent()
            && !self.in_trigger
            && self.in_spell
            && !self.in_effect
            && self.granting == 0
            && let Some((kind, _)) = self.face.statics.iter().find_map(|s| {
                (s.get("Mode") == Some("OptionalCost")).then_some(())?;
                s.get("Cost").and_then(Self::printed_optional_cost)
            })
            && let Ok(otherwise) = no.parse()
        {
            if kind == card_model::OptionalCostKind::RevealOrChoose
                && self.svar(yes) == Some("RevealedCards$CardPower")
            {
                return Some(Amount::ChosenOrRevealedPower { otherwise });
            }
            let then = yes.parse().ok()?;
            return match kind {
                card_model::OptionalCostKind::Waterbend => {
                    Some(Amount::IfWaterbent { then, otherwise })
                }
                card_model::OptionalCostKind::Blight => {
                    Some(Amount::IfBlighted { then, otherwise })
                }
                _ => None,
            };
        }
        // D-1517. Both spellings refer to the choice recorded at cast time.
        if let Some((yes, no)) = v
            .strip_prefix("Count$Bargained.")
            .or_else(|| v.strip_prefix("Count$Bargain."))
            .and_then(|s| s.split_once('.'))
            && self.in_spell
            && !self.in_trigger
            && !self.in_effect
            && !self.in_delayed
            && !self.permanent()
            && self.face.keywords.iter().any(|k| k == "Bargain")
            && let (Ok(then), Ok(otherwise)) = (yes.parse(), no.parse())
        {
            return Some(Amount::IfBargained {
                then,
                otherwise,
                times_x: false,
            });
        }
        if let Some((yes, no)) = v
            .strip_prefix("Count$Kicked.")
            .and_then(|s| s.split_once('.'))
            && !self.permanent()
            && !self.in_trigger
            && self.has_kicker()
            && let (Ok(then), Ok(otherwise)) = (yes.parse(), no.parse())
        {
            return Some(Amount::IfKicked { then, otherwise });
        }
        // CR 702.33a–c. One ordinary kicker may be paid only
        // once. Multikicker has its own numeric count below.
        if v == "Count$TimesKicked"
            && self.in_spell
            && !self.in_trigger
            && !self.permanent()
            && self.has_kicker()
            && !self.has_multikicker()
        {
            return Some(Amount::IfKicked {
                then: 1,
                otherwise: 0,
            });
        }
        if v == "Count$TimesKicked"
            && self.has_multikicker()
            && ((self.in_spell && !self.in_trigger && !self.permanent())
                || (self.in_trigger
                    && self.trig.entered
                    && self.trig.it_is_this
                    && self.permanent()))
        {
            return Some(Amount::TimesKicked);
        }
        if v == "TriggerCount$Amount"
            && self.in_trigger
            && self.trig.monstrous_x
            && !self.in_effect
            && self.granting == 0
        {
            return Some(Amount::X);
        }
        if v == "Count$xPaid"
            && self.in_trigger
            && self.trig.cycle_x
            && !self.in_effect
            && self.granting == 0
        {
            return Some(Amount::X);
        }
        if v == "Count$xPaid"
            && self.in_trigger
            && self.trig.triggering_spell_x
            && !self.has_x_cost
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
        {
            return Some(Amount::TriggeringSpellX);
        }
        if v == "Count$xPaid" && self.has_x_cost {
            // CR 107.3a, 107.3m. The spell's own cast trigger
            // and its permanent's own enters trigger know the announced X.
            if self.in_trigger
                && !(self.granting == 0
                    && !self.in_effect
                    && (self.trig.cast_this
                        || (self.trig.spell
                            && self.trig.amount == Some("Count$xPaid")
                            && self.in_spell)
                        || (self.trig.entered && self.trig.it_is_this && self.permanent())))
            {
                self.block("expr:Count$xPaid in a trigger");
                return None;
            }
            return Some(Amount::X);
        }
        if let Some(n) = v
            .strip_prefix("Number$")
            .and_then(|n| n.parse::<u32>().ok())
        {
            return Some(Amount::Fixed(n));
        }
        // "The number of [kind] counters on this permanent" (CR 122).
        if let Some(kind) = v.strip_prefix("Count$CardCounters.") {
            // (In what an effect object carries, the counters on that effect, D-106.)
            if self.in_effect {
                self.block("expr:the card's counters in an effect");
                return None;
            }
            // CR 603.10a. For a self death trigger, the event's
            // subject is also the source just before departure.
            if self.in_trigger && self.trig.died_self {
                let which = if kind == "ALL" {
                    None
                } else {
                    Some(self.counter_kind(Some(kind))?)
                };
                return Some(Amount::DepartedCounters(which));
            }
            if kind == "ALL" {
                return Some(Amount::AllCountersOnThis);
            }
            // D-2257. A source count can use the display spelling
            // for TIME. Other counter parameters use Forge identifiers.
            if kind == "Time" {
                return Some(Amount::CountersOnThis(CounterKind::TIME));
            }
            return self.counter_kind(Some(kind)).map(Amount::CountersOnThis);
        }
        // Another variable, so that it can take a second arithmetic suffix.
        if let Some(name) = v.strip_prefix("SVar$") {
            if let Some(tally) = self.die_tally(name) {
                return Some(tally);
            }
            let Some(inner) = self.svar(name) else {
                self.block(format!("expr:undefined {name}"));
                return None;
            };
            return self.expr_text(inner, depth + 1);
        }
        // D-1169. Bind the actual source, never a different
        // object that happened to cause a damage trigger.
        if self.in_trigger
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && matches!(self.trig.named("TriggeredSource"), Some(Named::This))
            && let Some(test @ ("ThisTurnEntered" | "!ThisTurnEntered")) =
                v.strip_prefix("TriggeredSource$Valid Card.")
        {
            return Some(Amount::SourceEnteredThisTurn(test == "ThisTurnEntered"));
        }
        // CR 603.2c, 603.10a, 608.2h. There is a single subject
        // here, so even overlapping alternatives contribute just one.
        if self.in_trigger
            && let Some((who, filter)) = v.split_once("$Valid ")
            && matches!(self.trig.named(who), Some(Named::It))
            && match who {
                "TriggeredCard" => self.trig.entered || self.trig.left,
                "TriggeredAttacker" => true,
                _ => false,
            }
        {
            // CR 508.7, 608.2h. This tests the attack event's subject,
            // not the controller of the attachment that triggered.
            if who == "TriggeredAttacker" && filter == "Card.attacking Opponent" {
                return Some(Amount::TriggeringMatches {
                    matches: vec![Selector::attacking_an_opponent()],
                    departed: false,
                });
            }
            let matches = self.card_alts(filter, false)?;
            if matches.is_empty()
                || !(self.trig.left && filter == "Creature.attacking"
                    || matches.iter().all(|s| {
                        s.asks_only_characteristics()
                            && s.chosen.is_none()
                            && !s.other
                            && s.controller == Who::Any
                    }))
            {
                self.block("expr:triggering permanent property");
                return None;
            }
            return Some(Amount::TriggeringMatches {
                matches,
                departed: self.trig.left,
            });
        }
        if self.in_trigger
            && self.trig.left
            && !self.trig.left_graveyard
            && v == "TriggeredCard$AttachedTo Aura.YouCtrl"
            && matches!(self.trig.named("TriggeredCard"), Some(Named::It))
        {
            return Some(Amount::DepartedAurasYouControlled);
        }
        // D-218. A departure trigger sees the old permanent (CR
        // 603.10a), not the new object in the destination zone.
        if self.in_trigger
            && self.trig.left
            && let Some(kind) = v.strip_prefix("TriggeredCard$CardCounters.")
            && (self.trig.departed_snapshot
                || matches!(self.trig.named("TriggeredCard"), Some(Named::It)))
        {
            let kind = if kind == "ALL" {
                None
            } else {
                Some(self.counter_kind(Some(kind))?)
            };
            return Some(Amount::DepartedCounters(kind));
        }
        // "Its power": of the event's object, or of this permanent under another name.
        if let Some((name, what)) = v.split_once('$') {
            let amount = match (self.trig.named(name), what) {
                (Some(Named::It), "CardPower") => Some(Amount::TriggeringPower),
                (Some(Named::It), "CardToughness") => Some(Amount::TriggeringToughness),
                (Some(Named::It), "CardManaCost")
                    if self.in_trigger && self.trig.entered && name == "TriggeredCard" =>
                {
                    Some(Amount::EnteringManaValue)
                }
                (Some(Named::This), "CardPower") => Some(Amount::SourcePower),
                (Some(Named::This), "CardToughness") => Some(Amount::SourceToughness),
                _ => None,
            };
            if amount.is_some() {
                return amount;
            }
        }
        // "The number of cards in that player's hand", "in target player's hand".
        if let Some((
            name,
            what @ ("CardsInHand" | "CardsDrawn" | "CardsInLibrary" | "LifeTotal"),
        )) = v.split_once('$')
        {
            let who = if self.in_trigger && self.trig.is_player(name) {
                Some(if self.trig.player_is_you {
                    self.took_player_for_you = true;
                    PlayerRef::You
                } else {
                    PlayerRef::TriggeringPlayer
                })
            } else if name == "TargetedPlayer" && self.chain_targets == Some(1) {
                self.read_target = true;
                Some(PlayerRef::Target(0))
            } else {
                None
            };
            if let Some(who) = who {
                if what == "CardsInLibrary" {
                    return Some(Amount::LibraryOf(who));
                }
                if what == "LifeTotal" {
                    return Some(Amount::LifeOf(who));
                }
                if what == "CardsDrawn" {
                    return Some(if who == PlayerRef::You {
                        Amount::MostDrawnThisTurn(Who::You)
                    } else {
                        Amount::DrawnBy(who)
                    });
                }
                return Some(if who == PlayerRef::You {
                    Amount::HandSize
                } else {
                    Amount::HandOf(who)
                });
            }
        }
        // "Its power", "its mana value": of the chain's one target, as it last existed if
        // it is gone (CR 608.2h). Forge: the targets of this instruction or the nearest
        // one before it that has any.
        if let Some(slot) = self.damage_parent
            && depth == 0
            && matches!(
                whole,
                "ParentTargeted$CardPower"
                    | "ParentTargeted$CardPower/Twice"
                    | "ParentTargeted$CardPower/Times.2"
            )
        {
            return Some(Amount::OfTarget {
                slot,
                what: Measure::Power,
            });
        }
        // CR 608.2h. Count at this instruction, including counters
        // added by previous links. ParentTargeted is bound by the
        // damage source even on a link with its own different target.
        if depth == 0
            && whole == v
            && let Some((name, kind)) = v.split_once("$CardCounters.")
        {
            let slot = match name {
                "Targeted" if self.chain_targets == Some(1) => {
                    self.read_target = true;
                    Some(0)
                }
                "ParentTargeted" => self.damage_parent,
                _ => None,
            };
            if let Some(slot) = slot {
                let kind = match kind {
                    "ALL" => None,
                    _ => Some(self.counter_kind(Some(kind))?),
                };
                return Some(Amount::CountersOnTarget { slot, kind });
            }
        }
        if let Some(what) = v.strip_prefix("Targeted$") {
            let what = match what {
                "CardPower" => Some(Measure::Power),
                "CardToughness" => Some(Measure::Toughness),
                "CardNumColors" => Some(Measure::ColorCount),
                "CardManaCost" => Some(Measure::ManaValue),
                _ => None,
            };
            match (what, self.chain_targets) {
                (Some(what), Some(1)) => {
                    self.read_target = true;
                    return Some(Amount::OfTarget { slot: 0, what });
                }
                (Some(_), Some(_)) => {
                    self.block("expr:Targeted$ with no one target");
                    return None;
                }
                _ => {}
            }
        }
        // About "those cards" (D-069): how many; their total mana value, power, toughness
        // (each as it is now, or as it last was before it moved: CR 608.2h, which is what
        // `Remembered…` and `RememberedLKI…` come to here); how many are of a kind.
        if self.memory && !self.in_effect {
            let total = |m| Some(Amount::NotedTotal(m));
            match v {
                "Remembered$Amount" | "Count$RememberedSize" => {
                    return Some(Amount::Noted(Vec::new()));
                }
                "Remembered$CardTypes" => return Some(Amount::DistinctTypesDiscarded),
                "Remembered$CardManaCost" | "RememberedLKI$CardManaCost" => {
                    return total(Measure::ManaValue);
                }
                "Remembered$CardPower" | "RememberedLKI$CardPower" => return total(Measure::Power),
                "Remembered$CardToughness" | "RememberedLKI$CardToughness" => {
                    return total(Measure::Toughness);
                }
                _ => {}
            }
            if let Some(filter) = v.strip_prefix("Remembered$Valid ") {
                if filter.contains('$') {
                    self.block(format!("expr:{}", shape(whole)));
                    return None;
                }
                // CR 701.17c. Only count cards in a graveyard
                // after the moves and their replacements.
                if let Some(kind) = filter.strip_suffix(".inZoneGraveyard")
                    && (kind == "Card" || card_type(kind).is_some())
                {
                    return Some(Amount::NotedInGraveyard(card_type(kind)));
                }
                let cards = self.card_alts(filter, true)?;
                // Whose: the owner of a card, the controller of a permanent — those cards
                // can be either.
                if cards
                    .iter()
                    .any(|s| s.controller != Who::Any || s.owner != Who::Any)
                {
                    self.block("expr:Remembered$Valid whose");
                    return None;
                }
                return Some(Amount::Noted(cards));
            }
        }
        match v {
            "TriggeredActivator$SpellsCastThisTurn" if self.in_trigger && self.trig.spell => {
                return Some(Amount::TriggeringPlayerSpellCount);
            }
            "TriggeredCard$CastTotalManaSpent" if self.in_trigger && self.trig.spell => {
                return Some(Amount::TriggeringSpellManaSpent);
            }
            "TriggeredCard$CommanderCastFromCommandZone" if self.in_trigger && self.trig.spell => {
                return Some(Amount::TriggeringCommanderCasts);
            }
            "TriggeredCard$CardNumColors" if self.in_trigger && self.trig.spell => {
                return Some(Amount::TriggeringSpellColors);
            }
            "TriggeredCard$Converge" if self.in_trigger && self.trig.spell => {
                return Some(Amount::TriggeringSpellConverge);
            }
            // D-1826. A single sacrifice trigger saves the departed
            // permanent's characteristics even if a replacement changed
            // where it went (CR 603.10a, 608.2h).
            "TriggeredCard$CardManaCost" if self.in_trigger && self.trig.sacrificed => {
                return Some(Amount::EnteringManaValue);
            }
            // D-1703. This is the source of the chapter ability, using
            // current or last known characteristics on resolution.
            "TriggeredSpellAbility$CardManaCost" if self.in_trigger && self.trig.final_chapter => {
                return Some(Amount::EnteringManaValue);
            }
            // D-204. Only in the context of an actual spell event.
            "TriggeredSpellAbility$CardManaCostLKI" | "TriggeredCardLKI$CardManaCost"
                if self.in_trigger && self.trig.spell =>
            {
                return Some(Amount::TriggeringSpellManaValue);
            }
            v @ ("TriggerObjectsAttackers$GreatestCardPower"
            | "TriggerObjectsAttackers$CardPower")
                if self.trig.amount == Some("TriggerObjectsAttackers$Amount") =>
            {
                return Some(Amount::DeclaredGroupPower {
                    total: v.ends_with("$CardPower"),
                });
            }
            // CR 508.3, 603.2c. Repeating the declaration's token
            // restriction leaves the same group even if an attacker
            // has since left combat. A narrower filter is unsupported.
            "TriggerObjectsAttackers$Valid Creature.!token"
            | "TriggerObjectsAttackers$Valid Creature.nonToken"
                if self.trig.attacker_tokens == Some(false) =>
            {
                return Some(Amount::TriggeringAmount);
            }
            "TriggerObjectsAttackers$Valid Creature.token"
                if self.trig.attacker_tokens == Some(true) =>
            {
                return Some(Amount::TriggeringAmount);
            }
            // "That much damage", "that many", "that much life".
            v if self.trig.amount == Some(v) => return Some(Amount::TriggeringAmount),
            // D-164: the paid list is the permanents as they last existed.
            v if let Some(f) = v.strip_prefix("Discarded$Valid ") => {
                let Some(test) = paid_discard_test(f) else {
                    self.block("Discarded:unsupported type");
                    return None;
                };
                return Some(Amount::PaidDiscard(test));
            }
            "Sacrificed$CardPower" => return Some(Amount::SacrificedPower),
            v if v.starts_with("Sacrificed$") => {
                use card_model::SacrificeMeasure as S;
                let what = match &v["Sacrificed$".len()..] {
                    "CardManaCost" => S::ManaValue,
                    "CardToughness" => S::Toughness,
                    "CardNumColors" => S::Colors,
                    "Amount" => S::Number,
                    "Valid Card.Legendary" => S::Legendary,
                    "Valid Treasure" => S::Treasure,
                    "Valid Vehicle" => S::Vehicle,
                    k if k.starts_with("CardCounters.") => {
                        S::Counters(self.counter_kind(k.strip_prefix("CardCounters."))?)
                    }
                    f if let Some(name) = f.strip_prefix("Valid ")
                        && let Some(kind) = card_model::CreatureType::named(
                            name.strip_prefix("Card.").unwrap_or(name),
                        ) =>
                    {
                        S::OfType(kind)
                    }
                    _ => {
                        self.block(format!("expr:{}", shape(whole)));
                        return None;
                    }
                };
                return Some(Amount::PaidSacrifice(what));
            }
            // In what an effect object carries, "the card" is that effect (D-106).
            "Count$CardPower" | "Count$CardToughness" if self.in_effect => {
                self.block("expr:the card's power in an effect");
                return None;
            }
            // The card the ability is on.
            "Count$TotalDamageReceivedThisTurn"
                if self.in_trigger
                    && self.trig.died_self
                    && !self.in_effect
                    && !self.in_delayed =>
            {
                return Some(Amount::SourceDamageReceivedThisTurn);
            }
            "Count$CardPower" => return Some(Amount::SourcePower),
            "Count$CardToughness" => return Some(Amount::SourceToughness),
            "Count$Domain" => return Some(Amount::Domain),
            "Count$Party" => return Some(Amount::Party),
            "Count$CardsInYourHand" => return Some(Amount::HandSize),
            "Count$ThisTurnActivated_Activated.Loyalty+Planeswalker+YouCtrl" => {
                return Some(Amount::PlaneswalkerActivationsThisTurn);
            }
            v if let Some((scope @ ("PlayerCountPropertyYou" | "PlayerCount"), filter)) =
                v.split_once("$SacrificedThisTurn ") =>
            {
                use card_model::SacrificeKind::*;
                let kind = match filter {
                    "Permanent" => Permanent,
                    "Permanent.!token" => Nontoken,
                    "Artifact" => Artifact,
                    "Food" => Food,
                    "Clue" => Clue,
                    _ => {
                        self.block("expr:unsupported sacrifice history");
                        return None;
                    }
                };
                return Some(if scope == "PlayerCount" {
                    Amount::AllSacrificedThisTurn(kind)
                } else {
                    Amount::SacrificedThisTurn(kind)
                });
            }
            // D-2046. Forge's PlayerProperty.withAtLeast consumes one
            // digit, then a plural permanent type and the comparison seat.
            v if let Some(property) = v.strip_prefix("PlayerCountPropertywithAtLeast") => {
                if let Some((n, what)) = property
                    .strip_suffix("sThanYou$Amount")
                    .and_then(|words| words.split_once("More"))
                    && let [digit @ b'1'..=b'9'] = n.as_bytes()
                    && let Some(kind) = card_type(what)
                    && !matches!(
                        kind,
                        CardType::Sorcery | CardType::Instant | CardType::Kindred
                    )
                {
                    return Some(Amount::PlayersWithMore {
                        kind,
                        margin: *digit - b'0',
                    });
                }
                self.block("expr:unsupported permanent count comparison");
                return None;
            }
            "PlayerCountPropertyYou$OpponentsAttackedThisCombat" => {
                use card_model::AttackCount;
                // CR 508.6. Distinguish a live attack from declaration history.
                let scope = match (
                    self.oracle_says("player being attacked")
                        || self.oracle_says("players being attacked"),
                    self.oracle_says("opponents being attacked"),
                    self.oracle_says("opponent you're attacking"),
                    self.oracle_says("you attacked this combat"),
                ) {
                    (true, false, false, false) => AttackCount::Players,
                    (false, true, false, false) => AttackCount::Opponents,
                    (false, false, true, false) => AttackCount::ByYou,
                    (false, false, false, true) => {
                        return Some(Amount::OpponentsAttackedThisCombat);
                    }
                    _ => {
                        self.block("expr:ambiguous players being attacked");
                        return None;
                    }
                };
                return Some(Amount::PlayersBeingAttacked(scope));
            }
            "PlayerCountPropertyYou$OpponentsAttackedThisTurn" => {
                return Some(Amount::OpponentsAttackedThisTurn);
            }
            "Count$YouDrewThisTurn" => return Some(Amount::MostDrawnThisTurn(Who::You)),
            "Count$YourLifeTotal" => return Some(Amount::LifeTotal),
            "Count$Valid Creature.YouCtrl+IsRingbearer$CardPower" => {
                return Some(Amount::RingBearerPower);
            }
            "Count$ManaPool:All" => return Some(Amount::AllUnspentMana),
            "Count$ManaPool:white" => return Some(Amount::UnspentMana(Color::White)),
            "Count$ManaPool:blue" => return Some(Amount::UnspentMana(Color::Blue)),
            "Count$ManaPool:black" => return Some(Amount::UnspentMana(Color::Black)),
            "Count$ManaPool:red" => return Some(Amount::UnspentMana(Color::Red)),
            "Count$ManaPool:green" => return Some(Amount::UnspentMana(Color::Green)),
            "Count$YourStartingLife" => return Some(Amount::StartingLife),
            "Count$YourSpeed" => return Some(Amount::YourSpeed),
            "Count$DifferentCounterKinds_Card.Self"
                if self.in_trigger
                    && !self.in_effect
                    && !self.in_delayed
                    && (self.permanent() || self.granting > 0) =>
            {
                return Some(Amount::CounterKindsOnThis);
            }
            // "The Nth time this ability has resolved this turn" (Forge `SpellAbility.getResolvedThisTurn`).
            "Count$ResolvedThisTurn" => return Some(Amount::ResolvedThisTurn),
            // D-128. Forge's AbilityUtils counts distinct declared attackers.
            // CR 113.7a. A cast trigger can outlive the spell.
            "Count$CastTotalManaSpent" if self.trig.cast_this => {
                return Some(Amount::TriggeringSpellManaSpent);
            }
            "Count$Converge" if self.trig.cast_this => {
                return Some(Amount::TriggeringSpellConverge);
            }
            "Count$CastTotalManaSpent" => return Some(Amount::CastTotalManaSpent),
            "Count$CastTotalManaSpent Snow"
                if self.in_spell && !self.permanent() && !self.in_trigger && !self.in_effect =>
            {
                return Some(Amount::CastSnowMana);
            }
            "Count$Converge" => return Some(Amount::Converge),
            item if let Some(c) = item
                .strip_prefix("Count$NonCombatDamageThisTurn Card.")
                .and_then(|r| r.strip_suffix("+YouCtrl Any"))
                .and_then(color) =>
            {
                return Some(Amount::NoncombatDamageOfColor(c));
            }
            "Count$BloodthirstAmount" => return Some(Amount::DamageToOpponents),
            "Count$MaxOppDamageThisTurn" => return Some(Amount::MaxOpponentDamageThisTurn),
            "Count$AttackersDeclared" => return Some(Amount::AttackersDeclared),
            "PlayerCountPlayers$AttackersDeclared" => return Some(Amount::AllAttackersDeclared),
            // What the player(s) really gained or lost this turn (`Player.lifeGainedThisTurn`,
            // `lifeLostThisTurn`, `getOpponentLostLifeThisTurn`; D-104).
            "Count$LifeYouGainedThisTurn" => {
                return Some(Amount::LifeThisTurn {
                    players: Who::You,
                    gained: true,
                });
            }
            "Count$LifeYouLostThisTurn" | "PlayerCountPropertyYou$LifeLostThisTurn" => {
                return Some(Amount::LifeThisTurn {
                    players: Who::You,
                    gained: false,
                });
            }
            "PlayerCountPropertyYou$CardsDiscardedThisTurn" => {
                return Some(Amount::DiscardsThisTurn(Who::You));
            }
            "PlayerCountOpponents$CardsDiscardedThisTurn" => {
                return Some(Amount::DiscardsThisTurn(Who::Opponent));
            }
            "PlayerCountPlayers$CardsDiscardedThisTurn" => {
                return Some(Amount::DiscardsThisTurn(Who::Any));
            }
            "PlayerCountPlayers$ConditionGE1 CardsDiscardedThisTurn" => {
                return Some(Amount::PlayersWhoDiscardedThisTurn);
            }
            "PlayerCountHasLost$Amount" => return Some(Amount::PlayersWhoLost),
            "PlayerCountOpponents$CardsDrawn" => return Some(Amount::OpponentDrawsThisTurn),
            "Count$TotalCommanderCastFromCommandZone" => return Some(Amount::CommanderCasts),
            "PlayerCountPlayers$HasPropertyLostLifeThisTurn" => {
                return Some(Amount::PlayersWhoLostLife);
            }
            "PlayerCountRegisteredOpponents$HasPropertyLostLifeThisTurn"
            | "PlayerCountOpponents$HasPropertyLostLifeThisTurn" => {
                return Some(Amount::OpponentsWhoLostLife);
            }
            v if let Some(test) = v.strip_prefix("PlayerCountOpponents$HasProperty")
                && test.starts_with("hasFewer") =>
            {
                let Some(card_model::DefenderTest::FewerThanYou(kind)) = self.defender_test(test)
                else {
                    self.block("expr:unsupported permanent comparison");
                    return None;
                };
                return Some(Amount::Among {
                    of: Selector {
                        types: vec![kind],
                        ..Default::default()
                    },
                    what: card_model::Aggregate::OpponentsWithFewer,
                });
            }
            "PlayerCountOpponents$HasPropertylifeLTCount$YourLifeTotal" => {
                return Some(Amount::OpponentsWithLessLife);
            }
            "Count$YouDescendedThisTurn" => return Some(Amount::DescentsThisTurn),
            "Count$CountersRemovedThisTurn ENERGY You" => {
                return Some(Amount::EnergyRemovedThisTurn);
            }
            v if let Some(filter) = v.strip_prefix("Count$CountersAddedThisTurn ") => {
                use card_model::CounterHistory::*;
                let what = match filter {
                    "Any You Creature" => AnyOnCreatures,
                    "P1P1 You Creature" => PlusOnCreatures,
                    "P1P1 You Creature.YouCtrl" => PlusOnYourCreatures,
                    "P1P1 Player Permanent.YouCtrl" => PlusOnYourPermanents,
                    _ => {
                        self.block("expr:unsupported counter placement history");
                        return None;
                    }
                };
                return Some(Amount::CountersPlacedThisTurn(what));
            }
            "Count$LifeOppsLostThisTurn" => {
                return Some(Amount::LifeThisTurn {
                    players: Who::Opponent,
                    gained: false,
                });
            }
            // CR 122.1: counters on players.
            "Count$TotalOppPoisonCounters" => {
                return Some(Amount::PlayerCounters {
                    players: Who::Opponent,
                    kind: CounterKind::POISON,
                    highest: false,
                });
            }
            _ => {}
        }
        if let Some(kind) = v
            .strip_prefix("Count$YourCounters")
            .and_then(|k| player_counter_kind(Some(&k.to_ascii_uppercase())))
        {
            return Some(Amount::PlayerCounters {
                players: Who::You,
                kind,
                highest: false,
            });
        }
        // "The greatest number of cards a player discarded this way" (Windfall): of the
        // chain's "those cards" (D-069) in the zones they can have gone to, the most one
        // player owns (Forge: for each player, the remembered cards they own there; the
        // highest).
        if let Some(rest) = v.strip_prefix("PlayerCountPlayers$HighestValid")
            && let Some((zones, filter)) = rest.split_once(' ')
            && filter == "Card.IsRemembered+YouOwn"
            && zones
                .split(',')
                .all(|z| matches!(z, "Graveyard" | "Library" | "Exile" | "Hand"))
        {
            if !self.memory || self.in_effect {
                self.block("expr:the most of those cards a player owns outside a chain that notes");
                return None;
            }
            return Some(Amount::NotedMostOfOnePlayer);
        }
        // Over players in the game (docs/forge/script-format.md §6.5): how many there are,
        // the highest or lowest life total among them.
        if let Some((who, what)) = v
            .strip_prefix("PlayerCount")
            .and_then(|r| r.split_once('$'))
        {
            let who = match who {
                "" | "Players" => Some(Who::Any),
                "Opponents" => Some(Who::Opponent),
                _ => None,
            };
            let amount = who.and_then(|players| match what {
                "Amount" => Some(Amount::Players(players)),
                w if players == Who::Any
                    && w.starts_with("HasPropertyHasCardsInGraveyard_Card_GE") =>
                {
                    let n = w
                        .strip_prefix("HasPropertyHasCardsInGraveyard_Card_GE")?
                        .parse()
                        .ok()?;
                    Some(Amount::PlayersWithGraveyardAtLeast(n))
                }
                w if w.starts_with("HasPropertyHasCardsInHand_Card_LE") => {
                    let n = w
                        .strip_prefix("HasPropertyHasCardsInHand_Card_LE")?
                        .parse::<u32>()
                        .ok()?;
                    match players {
                        Who::Any => Some(Amount::PlayersWithHandAtMost(n)),
                        Who::Opponent => Some(Amount::OpponentsWithHandAtMost(n)),
                        Who::You => None,
                    }
                }
                w if players == Who::Opponent
                    && w.starts_with("HasPropertyHasCardsInHand_Card_GT") =>
                {
                    let other = w.strip_prefix("HasPropertyHasCardsInHand_Card_GT")?;
                    (self.svar(other)? == "Count$CardsInYourHand")
                        .then_some(Amount::OpponentsWithLargerHands)
                }
                "HighestValidGraveyard Card.YouOwn" | "HighestCardsInGraveyard" => {
                    Some(Amount::LargestGraveyard(players))
                }
                "HighestCardsDrawn" => Some(Amount::MostDrawnThisTurn(players)),
                // D-601. YouCtrl refers to the individual player.
                w if players == Who::Opponent && w.starts_with("ConditionGE") => {
                    let (n, expr) = w.strip_prefix("ConditionGE")?.split_once(' ')?;
                    let n = positive_keyword_number(n)?;
                    match expr {
                        "CardsDrawn" => Some(Amount::OpponentsWithDraws(n)),
                        "ThisTurnEntered_Battlefield_Land.YouCtrl" => {
                            Some(Amount::OpponentsWithLandEntries(n))
                        }
                        _ => None,
                    }
                }
                "HighestCardsInHand" => Some(Amount::LargestHand(players)),
                // D-135. Each player in turn supplies the "you" of YouCtrl.
                // Normalize it out of the selector. MostControlled tests
                // control by that player as well as the other properties.
                w if w.starts_with("HighestValid ") || w.starts_with("LowestValid ") => {
                    let (kind, filter) = w.split_once(' ')?;
                    let mut of = self.selector(filter)?;
                    if of.controller != Who::You || of.owner != Who::Any {
                        self.block(format!("expr:{kind} without a per-player control filter"));
                        return None;
                    }
                    of.controller = Who::Any;
                    Some(if kind == "LowestValid" {
                        Amount::FewestControlled { players, of }
                    } else {
                        Amount::MostControlled { players, of }
                    })
                }
                "HasPropertyisMonarch" => Some(Amount::Monarch(players)),
                "HighestLifeTotal" => Some(Amount::LifeAmong {
                    players,
                    highest: true,
                }),
                "LowestLifeTotal" => Some(Amount::LifeAmong {
                    players,
                    highest: false,
                }),
                // CR 122.1, 608.2h (2026-11-06). Count only
                // counters on players still in the game at resolution.
                w => {
                    let (key, kind) = w.split_once('.')?;
                    let highest = match key {
                        "Counters" => false,
                        "HighestCounters" => true,
                        _ => return None,
                    };
                    Some(Amount::PlayerCounters {
                        players,
                        kind: player_counter_kind(Some(&kind.to_ascii_uppercase()))?,
                        highest,
                    })
                }
            });
            if amount.is_some() {
                return amount;
            }
        }
        if self.in_spell
            && !self.in_trigger
            && !self.in_effect
            && !self.has_x_cost
            && let Some(query) = v.strip_prefix("Count$LastStateBattlefieldWithFallback ")
        {
            let measure = match query {
                "Creature.YouCtrl$GreatestCardPower" if whole == v => Amount::Greatest {
                    of: self.selector("Creature.YouCtrl")?,
                    what: Measure::Power,
                },
                "Creature.modified+YouCtrl" => Amount::Count(self.selector(query)?),
                f if f
                    .strip_prefix("Permanent.")
                    .and_then(|s| s.strip_suffix("+YouCtrl"))
                    .is_some_and(|t| card_model::CREATURE_TYPES.contains(&t)) =>
                {
                    Amount::Count(self.selector(f)?)
                }
                _ => {
                    self.block("expr:unsupported battlefield measurement at cast");
                    return None;
                }
            };
            return Some(Amount::AtCast(Box::new(measure)));
        }
        if let Some(c) = v.strip_prefix("Count$Devotion.").and_then(color) {
            return Some(Amount::Devotion(vec![c]));
        }
        // CR 700.5: "devotion to [color 1] and [color 2]".
        if let Some((a, b)) = v
            .strip_prefix("Count$DevotionDual.")
            .and_then(|r| r.split_once('.'))
            && let (Some(a), Some(b)) = (color(a), color(b))
            && a != b
        {
            let mut cs = vec![a, b];
            cs.sort();
            return Some(Amount::Devotion(cs));
        }
        // D-1570. Forge's default threshold is three. Require both
        // numeric branches and a specific mana type, including colorless.
        if self.in_spell
            && !self.in_trigger
            && !self.in_effect
            && self.granting == 0
            && !self.permanent()
            && let Some(spec) = v.strip_prefix("Count$Adamant.")
            && let Some((kind, numbers)) = spec.split_once('.')
            && let Some((yes, no)) = numbers.split_once('.')
            && let (Ok(then), Ok(otherwise)) = (yes.parse(), no.parse())
        {
            let mana = if kind == "Colorless" {
                Some(card_model::ManaType::Colorless)
            } else {
                color(kind).map(card_model::ManaType::from_color)
            };
            if let Some(mana) = mana {
                return Some(Amount::IfAtLeast {
                    test: Box::new(Amount::CastManaType(mana)),
                    at_least: 3,
                    then,
                    otherwise,
                });
            }
        }
        // CR 702.143c. Fixed branches of a printed foretell spell.
        if self.in_spell
            && !self.in_trigger
            && !self.in_effect
            && self.granting == 0
            && !self.permanent()
            && self
                .face
                .keywords
                .iter()
                .any(|k| k.starts_with("Foretell:"))
            && let Some((yes, no)) = v
                .strip_prefix("Count$Foretold.")
                .and_then(|s| s.split_once('.'))
            && let (Ok(then), Ok(otherwise)) = (yes.parse(), no.parse())
        {
            return Some(Amount::IfForetold { then, otherwise });
        }
        // CR 601.2a, 707.10: a spell on the stack knows where it was
        // cast from. An ability or a copy of a spell isn't a cast.
        if self.in_spell
            && !self.in_trigger
            && !self.in_effect
            && let Some(rest) = v.strip_prefix("Count$wasCastFrom")
            && let [where_, yes, no] = rest.split('.').collect::<Vec<_>>().as_slice()
            && let Some(zone) = match *where_ {
                "Graveyard" => Some(AffectZone::Graveyard),
                "Hand" => Some(AffectZone::Hand),
                "Exile" => Some(AffectZone::Exile),
                "Library" => Some(AffectZone::Library),
                "Command" => Some(AffectZone::Command),
                _ => None,
            }
            && let Ok(otherwise) = no.parse::<u32>()
        {
            let then = if let Ok(n) = yes.parse::<u32>() {
                Amount::Fixed(n)
            } else if *yes == "X"
                && let Some(inner) = self.svar("X")
                && inner.starts_with("Count$ValidGraveyard ")
            {
                self.expr_text(inner, depth + 1)?
            } else {
                self.block(format!("expr:{}", shape(whole)));
                return None;
            };
            return Some(Amount::IfCastFrom {
                zone,
                then: Box::new(then),
                otherwise,
            });
        }
        // AbilityUtils: count A if the controller has this designation,
        // otherwise B. Only compile literal branches.
        if let Some((test, values)) = v
            .strip_prefix("Count$Monarch.")
            .map(|tail| (Amount::Monarch(Who::You), tail))
            .or_else(|| {
                v.strip_prefix("Count$Initiative.")
                    .map(|tail| (Amount::HasInitiative, tail))
            })
            && let Some((yes, no)) = values.split_once('.')
            && let (Ok(then), Ok(otherwise)) = (yes.parse::<u32>(), no.parse::<u32>())
        {
            return Some(if (then, otherwise) == (1, 0) {
                test
            } else {
                Amount::IfAtLeast {
                    test: Box::new(test),
                    at_least: 1,
                    then,
                    otherwise,
                }
            });
        }
        // Forge's conditional expressions have exactly two outcomes.
        if let Some(body) = v.strip_prefix("Count$")
            && let Some((word, values)) = body.split_once('.')
            && let Some((a, b)) = values.split_once('.')
            && let (Ok(then), Ok(otherwise)) = (a.parse(), b.parse())
            && let Some(amount) = conditional_amount(word, then, otherwise)
        {
            return Some(amount);
        }
        // `Count$Compare <variable> GE<n>.<then>.<otherwise>` and D-630 equality.
        if let Some(rest) = v.strip_prefix("Count$Compare ") {
            let parsed = rest.split_once(' ').and_then(|(name, test)| {
                let equal = test.starts_with("EQ");
                let mut parts = test
                    .strip_prefix(if equal { "EQ" } else { "GE" })?
                    .split('.');
                let threshold = parts.next()?.parse::<u32>().ok()?;
                let then = parts.next()?.parse::<u32>().ok()?;
                let otherwise = parts.next()?.parse::<u32>().ok()?;
                parts
                    .next()
                    .is_none()
                    .then_some((name, equal, threshold, then, otherwise))
            });
            let Some((name, equal, threshold, then, otherwise)) = parsed else {
                self.block(format!("expr:{}", shape(whole)));
                return None;
            };
            let Some(inner) = self.svar(name) else {
                self.block(format!("expr:undefined {name}"));
                return None;
            };
            let test = self.expr_text(inner, depth + 1)?;
            if equal {
                // CR 107.1b. Never compare an already clamped signed quantity.
                use card_model::SacrificeMeasure as S;
                if !matches!(
                    test,
                    Amount::PaidSacrifice(S::Number | S::OfType(_) | S::Legendary)
                ) {
                    self.block("expr:unsupported equality count");
                    return None;
                }
                return Some(Amount::Calc(
                    Box::new(test),
                    Calc::IfEqual {
                        value: threshold,
                        then,
                        otherwise,
                    },
                ));
            }
            return Some(Amount::IfAtLeast {
                test: Box::new(test),
                at_least: threshold,
                then,
                otherwise,
            });
        }
        // D-144. List properties apply to the complete filtered list,
        // across the named graveyards (Forge AbilityUtils.handlePaid).
        if let Some((filter, property)) = v
            .strip_prefix("Count$ValidGraveyard ")
            .and_then(|s| s.split_once('$'))
        {
            use card_model::GraveyardProperty::*;
            let what = match property {
                "CardTypes" => CardTypes,
                "CardTypesPermanent" => PermanentTypes,
                "GreatestCardPower" if matches!(filter, "Creature" | "Creature.YouOwn") => {
                    GreatestPower
                }
                "DifferentCardManaCost" => ManaValues,
                "CardManaCost" => TotalManaValue,
                "DifferentCardNames" => Names,
                _ => {
                    self.block(format!("expr:{}", shape(whole)));
                    return None;
                }
            };
            if filter.is_empty() || filter.split(',').any(|s| s.trim().is_empty()) {
                self.block("expr:missing graveyard filter");
                return None;
            }
            let cards = self.card_alts(filter, true)?;
            return Some(Amount::InGraveyards { cards, what });
        }
        // D-1408. All cards in a player's hand are owned by
        // that player (CR 400.3). Keep the event player binding.
        if v == "Count$ValidHand Card.OwnedBy TriggeredAttackingPlayer"
            && self.in_trigger
            && self.trig.is_player("TriggeredAttackingPlayer")
            && !self.trig.player_is_you
        {
            return Some(Amount::HandOf(PlayerRef::TriggeringPlayer));
        }
        // D-2373. The two zones are disjoint, the alternatives need
        // not be. Test the union once per card in each zone.
        if let Some(filter) = v.strip_prefix("Count$ValidGraveyard,Exile ") {
            if !filter.split(',').all(|s| {
                s.strip_suffix(".YouOwn")
                    .is_some_and(|head| !head.contains(['.', '+']))
                    || s.strip_prefix("Card.YouOwn+named")
                        .is_some_and(|name| !name.contains(['+', '$']))
            }) {
                self.block("expr:expected owned cards by type or name in both zones");
                return None;
            }
            let mut choices = self.card_alts(filter, true)?;
            for s in &mut choices {
                s.controller = Who::Any;
            }
            let union = Selector {
                one_of: choices,
                controller: Who::You,
                ..Default::default()
            };
            let amount = Amount::CountPair {
                zones: [CardZone::Graveyard, CardZone::Exile],
                filters: Box::new([union.clone(), union]),
            };
            if amount.owned_graveyard_exile_filters().is_none() {
                self.block("expr:graveyard and exile alternatives need positive characteristics");
                return None;
            }
            return Some(amount);
        }
        // Cards in a zone other than the battlefield: every player's, unless the filter
        // says whose (`Card.YouOwn`).
        for (prefix, zone) in [
            ("Count$ValidGraveyard ", CardZone::Graveyard),
            ("Count$ValidHand ", CardZone::Hand),
            ("Count$ValidLibrary ", CardZone::Library),
        ] {
            if let Some(filter) = v.strip_prefix(prefix) {
                if filter.contains('$') {
                    self.block(format!("expr:{}", shape(whole)));
                    return None;
                }
                let cards = self.card_alts(filter, true)?;
                return Some(Amount::CardsIn { zone, cards });
            }
        }
        // "Creatures that died this turn": `Count$ThisTurnEntered_<to>[_from_<from>]_<filter>`
        // (Forge `CardUtil.getThisTurnEntered`: the cards added to a zone this turn, each as
        // it last was — a token too, whether or not it is still there).
        if let Some(rest) = v.strip_prefix("Count$ThisTurnEntered_") {
            return self.entered_this_turn(rest, whole);
        }
        // CR 406.3a. Ownership remains known with no characteristics.
        match v {
            "Count$ValidExile Card.YouOwn" => return Some(Amount::CardsInExileOwnedBy(Who::You)),
            "Count$ValidExile Card.OppOwn" => {
                return Some(Amount::CardsInExileOwnedBy(Who::Opponent));
            }
            _ => {}
        }
        if v == "Count$ValidExile Card$GreatestCardManaCost" {
            return Some(Amount::GreatestExileManaValue);
        }
        // CR 903.3e: the designated cards in every zone, rather than
        // only the permanents a plain Count$Valid would find.
        if greatest_commander_in_play_or_command(v) {
            return Some(Amount::GreatestCommanderInPlayOrCommand);
        }
        if v == "Count$ValidAll Card.IsCommander+YouOwn$GreatestCardManaCost" {
            return Some(Amount::GreatestCommanderManaValue);
        }
        if let Some(rest) = v.strip_prefix("Count$ThisTurnCast_") {
            return self.cast_this_turn(rest);
        }
        if let Some(filter @ ("Creature" | "Creature.YouCtrl" | "Creature.OppCtrl")) =
            v.strip_prefix("Count$MostProminentCreatureType ")
            && whole == v
        {
            return Some(Amount::Among {
                of: self.selector(filter)?,
                what: Aggregate::MostSameCreatureType,
            });
        }
        // D-135. MostCardName groups by name and returns the maximum
        // directly, bypassing Forge's ordinary arithmetic suffix handling.
        if let Some(filter) = v.strip_prefix("Count$MostCardName ")
            && whole == v
        {
            return Some(Amount::Among {
                of: self.selector(filter)?,
                what: Aggregate::MostSameName,
            });
        }
        if let Some(filter) = v.strip_prefix("Count$ValidBattlefield,Graveyard ")
            && !filter.contains('$')
        {
            let of = self.selector(filter)?;
            // A single shared selector has to mean the same thing on
            // battlefield objects and cards (CR 109.2, 110.4a).
            if of != self.card_selector(filter)?
                || of.token.is_some()
                || of.tapped.is_some()
                || of.attacking.is_some()
                || of.blocking.is_some()
                || of.entered.is_some()
            {
                self.block("expr:distinct battlefield and graveyard filters");
                return None;
            }
            return Some(Amount::BattlefieldAndGraveyards(of));
        }
        if let Some(rest) = v.strip_prefix("Count$Valid ") {
            if let Some(parts) = rest.strip_prefix("Creature.")
                && parts.split('+').any(|p| {
                    p.starts_with("!Triggered")
                        || p.starts_with("sharesCreatureTypeWith Triggered")
                        || p == "sharesCreatureTypeWith"
                })
            {
                // CR 608.2h. Bind only to one attacker or entrant.
                // "Other" must exclude that subject, not the source.
                // D-1679. With no explicit reference the comparison
                // is with the source. Only bind the two when identical.
                let self_event = self.in_trigger
                    && self.trig.it_is_this
                    && (self.trig.entered || self.trig.it.contains(&"TriggeredAttacker"));
                let bound = |name: &str| {
                    self.in_trigger
                        && self.trig.it.contains(&name)
                        && match name {
                            "TriggeredAttacker" => true,
                            "TriggeredCard" => self.trig.entered,
                            _ => false,
                        }
                };
                let mut of = Selector {
                    types: vec![CardType::Creature],
                    ..Selector::default()
                };
                let mut share_type = false;
                for part in parts.split('+') {
                    match part {
                        "attacking" if of.attacking.is_none() => of.attacking = Some(true),
                        "YouCtrl" if of.controller == Who::Any => of.controller = Who::You,
                        "OppCtrl" if of.controller == Who::Any => of.controller = Who::Opponent,
                        "Other" if self_event && !of.other => of.other = true,
                        "sharesCreatureTypeWith" if self_event && !share_type => share_type = true,
                        _ if !of.other && part.strip_prefix('!').is_some_and(bound) => {
                            of.other = true
                        }
                        _ if !share_type
                            && part
                                .strip_prefix("sharesCreatureTypeWith ")
                                .is_some_and(bound) =>
                        {
                            share_type = true
                        }
                        _ => {
                            self.block(format!("expr:triggering creature relationship {part}"));
                            return None;
                        }
                    }
                }
                return Some(Amount::CreaturesRelativeToTrigger { of, share_type });
            }
            return match rest.split_once('$') {
                None => {
                    if self.chain_targets.is_some()
                        && let Some(s) = self.battlefield_relation(rest)?
                    {
                        return Some(Amount::Count(s));
                    }
                    self.count_selector(rest).map(Amount::Count)
                }
                Some((f, "CardPower")) => self.selector(f).map(Amount::TotalPower),
                Some((f, "GreatestCardPower")) => self.selector(f).map(|of| Amount::Greatest {
                    of,
                    what: Measure::Power,
                }),
                Some((f, "GreatestCardToughness")) => self.selector(f).map(|of| Amount::Greatest {
                    of,
                    what: Measure::Toughness,
                }),
                Some((f, "GreatestCardManaCost")) => self.selector(f).map(|of| Amount::Greatest {
                    of,
                    what: Measure::ManaValue,
                }),
                Some((f, property)) => {
                    let what = match property {
                        "DifferentCardNames" => Aggregate::Names,
                        "DifferentCardPower" => Aggregate::Different(Measure::Power),
                        "DifferentCardToughness" => Aggregate::Different(Measure::Toughness),
                        "DifferentCardManaCost" => Aggregate::Different(Measure::ManaValue),
                        "Colors" => Aggregate::Colors,
                        "CardTypes" => Aggregate::CardTypes,
                        "CreatureType" => Aggregate::CreatureTypes,
                        "CardManaCost" => Aggregate::TotalManaValue,
                        "CardToughness" => Aggregate::TotalToughness,
                        "CardCounters.ALL" => Aggregate::Counters(None),
                        p if p.starts_with("CardCounters.") => Aggregate::Counters(Some(
                            self.counter_kind(p.strip_prefix("CardCounters."))?,
                        )),
                        _ => {
                            self.block(format!("expr:{}", shape(whole)));
                            return None;
                        }
                    };
                    let of = self.selector(f)?;
                    if matches!(
                        what,
                        Aggregate::Different(Measure::Power | Measure::Toughness)
                            | Aggregate::TotalToughness
                    ) && of.types != [CardType::Creature]
                        && !of.all_types.contains(&CardType::Creature)
                    {
                        self.block("expr:counting power or toughness of noncreatures");
                        return None;
                    }
                    Some(Amount::Among { of, what })
                }
            };
        }
        self.block(format!("expr:{}", shape(whole)));
        None
    }

    /// D-195, D-1612. Defined wins over targets for these APIs.
    /// Only the count depends on the targeted player.
    pub(super) fn count_for_controller(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        key: &'static str,
    ) -> Option<Amount> {
        if !chain.targets.is_empty()
            || rd.rec.get("TargetMin").unwrap_or("1") != "1"
            || rd.rec.get("TargetMax").unwrap_or("1") != "1"
            || !matches!(
                rd.rec.get("ValidTgts"),
                Some("Player" | "Opponent" | "Player.Opponent")
            )
        {
            self.block("targeted count needs a single player");
            return None;
        }
        rd.get("Defined");
        let index = self.target_slots(rd, chain, false)?;
        let amount = self.amount(rd.get(key).unwrap_or("1"), chain)?;
        if amount != Amount::HandOf(PlayerRef::Target(index))
            && !(key == "NumCards"
                && amount == Amount::X
                && matches!(&chain.x, Some((_, Amount::ForTargetedPlayer(_)))))
        {
            self.block("count must depend on the targeted player");
            return None;
        }
        Some(amount)
    }
}

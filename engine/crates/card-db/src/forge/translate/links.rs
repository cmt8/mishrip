//! Translate conditions on links in an effect chain. Preserve what each
//! link remembers and where subsequent instructions read it.

use super::{
    Chain, ENTERING_NAME_CHECK, Named, REMEMBER, Rd, Record, TEXT_ONLY, Tx, at_eot, card_type,
    color, controller_condition, event_controlled, noted_zone, paid_discard_test,
    positive_keyword_number, require_fields, shape, spell_cast_test,
};
use card_model::{
    ActivationZone, AltKindName, Amount, CardDest, CardType, CardZone, Cmp, Color, Condition,
    EachPlayerAction, Effect, Measure, ObjRef, Selector, TargetFilter, TargetRef, Who,
};

impl<'a> Tx<'a> {
    /// Does `Defined$ name` mean "those cards" (D-069)? `Remembered`; in a delayed ability
    /// that remembers objects also `DelayTriggerRemembered[LKI]` (CR 603.7c).
    pub(super) fn is_remembered(&self, name: &str) -> bool {
        name == "Remembered"
            || (self.in_delayed
                && matches!(name, "DelayTriggerRemembered" | "DelayTriggerRememberedLKI"))
    }

    /// A link that remembers what it does (D-069): its instruction, noted.
    pub(super) fn note(&mut self, out: Effect, api: &str, chain: &mut Chain) -> Option<Effect> {
        // Both clear the previous remembered set before recording these.
        if matches!(api, "DestroyAll" | "SacrificeAll") && chain.noted_at.is_some() {
            self.block(format!("remember:{api} forgets what came before"));
            return None;
        }
        if chain.noted_at.is_some() {
            self.block("remember:twice in one chain");
            return None;
        }
        // "You may search …": what is noted is what the search found, if there was one.
        let (out, may) = match out {
            Effect::May(inner) => (*inner, true),
            other => (other, false),
        };
        let out = match out {
            // A search whose cards stay in the library (Forge moves them to its top and
            // back) is a search whose found cards wait for what comes next.
            Effect::ChooseCards {
                from: CardZone::Library,
                to: CardDest::LibraryTop,
                shuffle: false,
                ..
            } => {
                let mut e = out;
                if let Effect::ChooseCards { to, .. } = &mut e {
                    *to = CardDest::Stay;
                }
                e
            }
            Effect::ChooseCards {
                from: CardZone::Library,
                to: CardDest::LibraryTop | CardDest::LibraryBottom,
                ..
            } => {
                self.block("remember:found cards put back in the library");
                return None;
            }
            Effect::Dig { to, rest, .. }
                if matches!(to, CardDest::LibraryTop | CardDest::LibraryBottom) || to == rest =>
            {
                self.block("remember:Dig that leaves what it takes in the library");
                return None;
            }
            other => other,
        };
        let Some(at) = noted_zone(&out) else {
            self.block(format!("remember:{api} of this shape"));
            return None;
        };
        chain.noted_at = Some(at);
        let noted = Effect::Note(Box::new(out));
        Some(if may {
            Effect::May(Box::new(noted))
        } else {
            noted
        })
    }

    /// CR 608.2c. This condition applies only as the instruction
    /// is reached and can be combined with its other test.
    pub(super) fn link_turn(&mut self, rd: &Rd<'a>) -> Option<Option<Condition>> {
        let turn = match (
            rd.get("ConditionPlayerTurn"),
            rd.get("ConditionOpponentTurn"),
        ) {
            (None, None) => None,
            (Some("True"), None) => Some(Condition::YourTurn),
            (Some("False"), None) => Some(Condition::NotYourTurn),
            (None, Some("True")) => Some(Condition::OpponentsTurn),
            _ => {
                self.block("condition:invalid turn");
                return None;
            }
        };
        if turn.is_some() {
            rd.get("ConditionDescription");
        }
        Some(turn)
    }

    /// `Condition…$` of one link of a chain: `ConditionPresent$` (+ `ConditionCompare$`)
    /// counts permanents on the battlefield — or, with `ConditionDefined$ Remembered`,
    /// "those cards" — and `ConditionCheckSVar$` (+ `ConditionSVarCompare$`) compares an
    /// amount; both are counted as the link is reached.
    pub(super) fn payment_test(
        &mut self,
        yes: Option<&str>,
        no: Option<&str>,
    ) -> Option<Condition> {
        let (text, paid) = match (yes, no) {
            (Some(s), None) => (s, true),
            (None, Some(s)) => (s, false),
            _ => {
                self.block("condition:multiple mana tests");
                return None;
            }
        };
        let mut colors = Vec::new();
        for word in text.split_whitespace() {
            if let Some(ty) = Color::ALL.into_iter().find(|&c| {
                card_model::ManaType::from_color(c)
                    .symbol()
                    .trim_matches(['{', '}'])
                    == word
            }) && !colors.contains(&ty)
            {
                colors.push(ty);
            } else {
                self.block("condition:mana spent symbols");
                return None;
            }
        }
        if colors.is_empty() {
            self.block("condition:mana spent symbols");
            return None;
        }
        Some(Condition::ManaSpent { colors, paid })
    }

    pub(super) fn link_condition(
        &mut self,
        rd: &Rd<'a>,
        chain: &Chain,
    ) -> Option<Option<Condition>> {
        let previous = chain.effects.as_slice();
        // D-1431, D-1772. A final comparison about the only spell
        // targeted by an immediately preceding counter instruction.
        let follows_counter = || {
            matches!(
                chain.targets.as_slice(),
                [TargetFilter::Spell | TargetFilter::SpellMatching(_)]
            ) && chain.groups.is_empty()
                && matches!(
                    previous,
                    [Effect::Counter {
                        what: TargetRef::Target(0)
                    } | Effect::CounterTo {
                        what: TargetRef::Target(0),
                        ..
                    }]
                )
                && rd.rec.get("ValidTgts").is_none()
                && rd.rec.get("SubAbility").is_none()
        };
        if self.trig.defender_life_checked {
            if rd.get("ConditionCheckSVar")
                != Some("PlayerCountDefinedTriggeredAttackedTarget$HasPropertylifeGTX")
                || rd.get("ConditionSVarCompare").unwrap_or("GE1") != "GE1"
            {
                self.block("condition:expected the same defender life comparison");
                return None;
            }
            return Some(None);
        }
        if self
            .entry_others
            .is_some_and(|root| std::ptr::eq(root, rd.rec))
        {
            // The pair was validated at the trigger. Leave any
            // additional conditions unread so they remain blocked.
            rd.get("ConditionPresent");
            rd.get("ConditionCompare");
            return Some(None);
        }
        let (present, check) = (
            rd.rec.get("ConditionPresent"),
            rd.rec.get("ConditionCheckSVar"),
        );
        let (yes, no) = (
            rd.get("ConditionManaSpent"),
            rd.get("ConditionManaNotSpent"),
        );
        if yes.is_some() || no.is_some() {
            if present.is_some() || check.is_some() || rd.rec.get("Condition").is_some() {
                self.block("condition:two");
                return None;
            }
            if self
                .entry_payment
                .is_some_and(|root| std::ptr::eq(root, rd.rec))
            {
                return Some(None);
            }
            if !self.in_spell
                || self.in_trigger
                || self.permanent()
                || rd.rec.get("ValidTgts").is_some()
            {
                self.block("condition:mana spent context or targets");
                return None;
            }
            return self.payment_test(yes, no).map(Some);
        }
        // CR 118.8, 707.10. Test the spell's actual additional cost,
        // including the choice inherited by a copy. This link only.
        if rd.rec.get("Condition") == Some("OptionalCost")
            && matches!(rd.rec.get("ConditionOptionalPaid"), Some("True" | "False"))
            && self.in_spell
            && !self.permanent()
            && !self.in_trigger
            && !self.in_delayed
            && !self.in_effect
            && self.granting == 0
            && present.is_none()
            && check.is_none()
        {
            let mut extras = self
                .face
                .statics
                .iter()
                .filter(|s| s.get("Mode") == Some("OptionalCost"));
            if matches!(
                extras
                    .next()
                    .and_then(|s| s.get("Cost"))
                    .and_then(Self::printed_optional_cost),
                Some((card_model::OptionalCostKind::Waterbend, _))
            ) && extras.next().is_none()
            {
                rd.get("Condition");
                return Some(Some(Condition::Compare {
                    amount: Amount::IfWaterbent {
                        then: 1,
                        otherwise: 0,
                    },
                    cmp: Cmp::Exactly,
                    n: u32::from(rd.get("ConditionOptionalPaid") == Some("True")),
                }));
            }
        }
        // CR 608.2i. This test belongs to the later instruction,
        // not the trigger. It can include bends made in response.
        if self.trig.bent
            && self.in_trigger
            && !self.in_delayed
            && !self.in_effect
            && self.granting == 0
            && present.is_none()
            && rd.rec.get("Condition").is_none()
            && let Some(name) = check
            && rd.rec.head() == Some(("DB", "SetState"))
            && rd.rec.get("Mode") == Some("Transform")
            && rd.rec.get("Defined") == Some("Self")
            && self.svar(name) == Some("Count$AllFourBend.1.0")
        {
            rd.get("ConditionCheckSVar");
            return Some(Some(Condition::BentAllThisTurn));
        }
        // D-2411. This checks an instruction of an unconditional
        // attack trigger, separately from "attacks while saddled".
        if present == Some("Card.IsSaddled")
            && rd.rec.get("ConditionDefined") == Some("Self")
            && self.in_trigger
            && self.trig.it_is_this
            && self.trig.it == ["TriggeredCard", "TriggeredAttacker"]
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && rd.rec.head() == Some(("DB", "LoseLife"))
            && check.is_none()
            && rd.rec.get("Condition").is_none()
        {
            rd.get("ConditionPresent");
            rd.get("ConditionDefined");
            let expected = match rd.get("ConditionCompare") {
                None | Some("GE1") => true,
                Some("EQ0") => false,
                _ => {
                    self.block("condition:source saddle comparison");
                    return None;
                }
            };
            return Some(Some(Condition::SourceSaddled(expected)));
        }
        if present == Some("Card.prowled")
            && rd.rec.get("ConditionDefined") == Some("Self")
            && self.in_spell
            && !self.permanent()
            && !self.in_trigger
            && self.has_prowl()
            && rd.rec.get("ValidTgts").is_none()
        {
            rd.get("ConditionPresent");
            rd.get("ConditionDefined");
            return Some(Some(Condition::CastFor(AltKindName::Prowl)));
        }
        if rd.rec.get("Condition") == Some("Bargain")
            && self.in_spell
            && !self.in_trigger
            && !self.in_effect
            && !self.in_delayed
            && !self.permanent()
            && self.face.keywords.iter().any(|k| k == "Bargain")
            && rd.rec.head() == Some(("DB", "Scry"))
            && present.is_none()
            && check.is_none()
            && rd.rec.get("ValidTgts").is_none()
        {
            rd.get("Condition");
            return Some(Some(Condition::Compare {
                amount: Amount::IfBargained {
                    times_x: false,
                    then: 1,
                    otherwise: 0,
                },
                cmp: Cmp::AtLeast,
                n: 1,
            }));
        }
        if rd.rec.get("Condition") == Some("Kicked")
            && self.has_kicker()
            && !self.permanent()
            && !self.in_trigger
        {
            // CR 702.33g. A target unique to this instruction must
            // disappear when the spell isn't kicked. Do not require it
            // on both paths.
            if present.is_some() || check.is_some() || rd.rec.get("ValidTgts").is_some() {
                self.block("condition:kicker with targets or another condition");
                return None;
            }
            rd.get("Condition");
            rd.get("ConditionDescription");
            return Some(Some(Condition::Compare {
                amount: Amount::IfKicked {
                    then: 1,
                    otherwise: 0,
                },
                cmp: Cmp::AtLeast,
                n: 1,
            }));
        }
        if let Some(named) = rd.rec.get("Condition").and_then(controller_condition) {
            rd.get("Condition");
            rd.get("ConditionDescription");
            if present.is_some() || check.is_some() {
                self.block("condition:two");
                return None;
            }
            return Some(Some(named));
        }
        if present.is_none() && check.is_none() {
            return Some(None);
        }
        rd.get("ConditionDescription");
        // D-2188, CR 610.3. The duration already checks the
        // original entrant when the granted ability resolves.
        if present == Some("Card.Self")
            && self.in_trigger
            && self.granting > 0
            && self.trig.entered
            && self.trig.it_is_this
            && !self.in_effect
            && !self.in_delayed
            && require_fields(
                rd.rec,
                &[
                    ("DB", "ChangeZone"),
                    ("Origin", "Battlefield"),
                    ("Destination", "Exile"),
                    ("ValidTgts", "Creature.OppCtrl"),
                    ("ConditionPresent", "Card.Self"),
                    ("Duration", "UntilHostLeavesPlay"),
                ],
            )
            .is_some()
        {
            rd.get("ConditionPresent");
            return Some(None);
        }
        // CR 701.54e. Both predicates must be true as this link resolves.
        // A strictly positive minimum allows zero to represent not the bearer.
        if present == Some("Card.Self+IsRingbearer")
            && let Some(name) = check
            && self.svar(name) == Some("PlayerCountPropertyYou$RingTemptedYou")
            && rd.get("ConditionCompare").unwrap_or("GE1") == "GE1"
            && let Some(n) = rd
                .get("ConditionSVarCompare")
                .unwrap_or("GE1")
                .strip_prefix("GE")
                .and_then(positive_keyword_number)
        {
            rd.get("ConditionPresent");
            rd.get("ConditionCheckSVar");
            return Some(Some(Condition::Compare {
                amount: Amount::TemptationsAsBearer,
                cmp: Cmp::AtLeast,
                n,
            }));
        }
        let mut out = None;
        if let Some(filter) = present {
            rd.get("ConditionPresent");
            // D-1697. The operand on the right measures an individual
            // opponent. The other operand must count the very same
            // permanents controlled by the resolving ability's controller.
            if check.is_none()
                && rd.rec.get("ConditionDefined").is_none()
                && matches!(rd.rec.get("ConditionZone"), None | Some("Battlefield"))
                && let Some(name) = rd
                    .rec
                    .get("ConditionCompare")
                    .and_then(|s| s.strip_prefix("LT"))
                && self
                    .face
                    .svars
                    .get(name)
                    .is_some_and(|s| s.starts_with("PlayerCountOpponents$HighestValid "))
            {
                rd.get("ConditionCompare");
                rd.get("ConditionZone");
                let own = self.selector(filter)?;
                if let Amount::MostControlled {
                    players: Who::Opponent,
                    of,
                } = self.expr(name)?
                    && !of.looks_at_pt()
                    && own
                        == (Selector {
                            controller: Who::You,
                            ..of.clone()
                        })
                {
                    return Some(Some(Condition::OpponentControlsMore(of)));
                }
                self.block("condition:inconsistent per-opponent comparison");
                return None;
            }
            let (cmp, n) = self.compare(rd.get("ConditionCompare").unwrap_or("GE1"))?;
            // D-1567. Test after any earlier control or type changes.
            if let Some(name) = filter
                .strip_prefix("Permanent.")
                .and_then(|s| s.strip_suffix("+YouCtrl+Other+NotDefinedTargeted"))
                .and_then(color)
                && (cmp, n) == (Cmp::AtLeast, 1)
                && check.is_none()
                && !self.in_effect
                && !self.in_delayed
                && chain.targets == [TargetFilter::Creature]
                && chain.groups.is_empty()
                && rd.rec.head() == Some(("DB", "PutCounter"))
                && rd.rec.get("Defined") == Some("Targeted")
            {
                return Some(Some(Condition::ControlExceptTarget(Selector {
                    other: true,
                    controller: Who::You,
                    colors: vec![name],
                    ..Selector::default()
                })));
            }
            // CR 400.7, 702.26b. This is a presence check. It
            // cannot use characteristics from a previous zone.
            if filter == "Card.Self"
                && self.in_trigger
                && self.permanent()
                && matches!(rd.rec.head(), Some(("DB", "Pump" | "Effect")))
                && !self.in_effect
                && !self.in_delayed
                && check.is_none()
                && matches!((cmp, n), (Cmp::AtLeast | Cmp::Exactly, 1))
                && matches!(rd.rec.get("ConditionZone"), None | Some("Battlefield"))
            {
                rd.get("ConditionZone");
                return Some(Some(Condition::SourceOnBattlefield));
            }
            // D-138. Read "this object with property P" through the
            // same LKI-aware path as "P of this object" (D-119).
            let this = filter
                .strip_prefix("Card.Self+")
                .filter(|p| {
                    !p.contains(',')
                        && matches!(rd.rec.get("ConditionDefined"), None | Some("Self"))
                })
                .map(|p| format!("Card.{p}"));
            let (defined, filter) = match &this {
                Some(text) => (Some("Self"), text.as_str()),
                None => (rd.rec.get("ConditionDefined"), filter),
            };
            out = Some(match defined {
                // D-1704. The positive test and the counter instruction
                // ask for the same equipped creature at resolution.
                Some("Equipped")
                    if self.equipment
                        && self.in_trigger
                        && !self.in_effect
                        && !self.in_delayed
                        && self.granting == 0
                        && matches!((cmp, n), (Cmp::AtLeast | Cmp::Exactly, 1))
                        && check.is_none()
                        && rd.rec.head() == Some(("DB", "PutCounter"))
                        && rd.rec.get("Defined") == Some("Equipped")
                        && let Some(c) = filter.strip_prefix("Creature.").and_then(color) =>
                {
                    rd.get("ConditionDefined");
                    Condition::Is {
                        what: ObjRef::Host,
                        matches: vec![Selector {
                            types: vec![CardType::Creature],
                            colors: vec![c],
                            ..Selector::default()
                        }],
                        negated: false,
                    }
                }
                // CR 118.12. The predicate belongs to this instruction.
                // D-779 validates a single paid discard in this body.
                Some("Discarded")
                    if !self.in_trigger
                        && !self.in_effect
                        && !self.in_delayed
                        && check.is_none()
                        && (cmp, n) == (Cmp::AtLeast, 1) =>
                {
                    let Some(test) = paid_discard_test(filter) else {
                        self.block("condition:unsupported discard test");
                        return None;
                    };
                    rd.get("ConditionDefined");
                    Condition::Compare {
                        amount: Amount::PaidDiscard(test),
                        cmp,
                        n,
                    }
                }
                // D-1593. Conditions can look back at a casting or activation
                // cost. Catalog validation requires a single applicable payment.
                Some("Sacrificed")
                    if !self.in_trigger
                        && !self.in_effect
                        && !self.in_delayed
                        && check.is_none()
                        && (cmp, n) == (Cmp::AtLeast, 1) =>
                {
                    use card_model::SacrificeMeasure as S;
                    let what = match filter {
                        "Card.Legendary" => S::Legendary,
                        "Creature.Legendary" => S::LegendaryCreature,
                        "Card.Outlaw" => S::Outlaw,
                        "Card.modified" => S::Modified,
                        "Vehicle" => S::Vehicle,
                        "Treasure" => S::Treasure,
                        name if let Some(c) = name.strip_prefix("Card.").and_then(color) => {
                            S::Color(c)
                        }
                        name if let Some(t) = card_type(name) => S::Type(t),
                        name if let Some(t) = card_model::CreatureType::named(
                            name.strip_prefix("Card.").unwrap_or(name),
                        ) =>
                        {
                            S::OfType(t)
                        }
                        _ => {
                            self.block("condition:unsupported sacrifice test");
                            return None;
                        }
                    };
                    rd.get("ConditionDefined");
                    Condition::Compare {
                        amount: Amount::PaidSacrifice(what),
                        cmp,
                        n,
                    }
                }
                // D-190. "Destroy target creature if it has mana
                // value X or less." Require that any type named here
                // is already guaranteed by this link's target.
                Some("Targeted")
                    if matches!((cmp, n), (Cmp::AtLeast | Cmp::Exactly, 1))
                        && let Some(name) = filter.strip_prefix("Card.cmcLE").or_else(|| {
                            // D-1481. A compound restriction can be reused
                            // only if the target already guarantees all of it.
                            let target = rd.rec.get("ValidTgts")?;
                            let suffix = filter.strip_prefix(target)?;
                            match target {
                                "Permanent.nonLand" => suffix.strip_prefix("+cmcLE"),
                                ty if card_type(ty).is_some() => suffix.strip_prefix(".cmcLE"),
                                _ => None,
                            }
                        })
                        && self.face.svars.contains_key(name) =>
                {
                    rd.get("ConditionDefined");
                    let count = self.expr(name)?;
                    if !count.stands_alone() {
                        self.block("condition:mana value of target needs a game count");
                        return None;
                    }
                    Condition::TargetAtMost {
                        what: Measure::ManaValue,
                        count,
                    }
                }
                // Once on the stack the spell can ask where it was cast
                // from, independently of any alternative price paid.
                Some("Self")
                    if self.in_spell
                        && !self.in_trigger
                        && !self.in_effect
                        && let Some(mut test) =
                            filter.strip_prefix("Card.").and_then(spell_cast_test) =>
                {
                    rd.get("ConditionDefined");
                    match (cmp, n) {
                        (Cmp::AtLeast | Cmp::Exactly, 1) => {}
                        (Cmp::AtMost | Cmp::Exactly, 0) => test.negated = !test.negated,
                        _ => {
                            self.block("condition:cast count of one spell");
                            return None;
                        }
                    }
                    let main_phase =
                        match (rd.get("ConditionPlayerTurn"), rd.get("ConditionPhases")) {
                            (None, None) => false,
                            (Some("True"), Some("Main1,Main2"))
                                if !test.negated && test.from.is_none() =>
                            {
                                test.by = Who::You;
                                true
                            }
                            _ => {
                                self.block("condition:unsupported phase of cast");
                                return None;
                            }
                        };
                    Condition::SpellWasCast { test, main_phase }
                }
                // CR 608.2i (2026-11-06). The historical wording
                // requires a declaration, not a live attacker count.
                None if filter == "Creature.attackingYou"
                    && (cmp, n) == (Cmp::Exactly, 0)
                    && self.in_trigger
                    && self.trig.is_player("TriggeredAttackingPlayer")
                    && self.oracle_says("if none of those creatures attacked you") =>
                {
                    Condition::NoneAttackedYou
                }
                // CR 608.2h. Count the controller's graveyard now, after
                // any previous instructions. Only a terminal instruction
                // here. Repeated guards on a chain may need one check.
                None if rd.rec.get("ConditionZone") == Some("Graveyard")
                    && rd.rec.get("SubAbility").is_none()
                    && filter.split(',').all(|word| {
                        word.trim()
                            .strip_suffix(".YouOwn")
                            .is_some_and(|name| name == "Card" || card_type(name).is_some())
                    }) =>
                {
                    rd.get("ConditionZone");
                    Condition::Compare {
                        amount: Amount::CardsIn {
                            zone: CardZone::Graveyard,
                            cards: self.card_alts(filter, true)?,
                        },
                        cmp,
                        n,
                    }
                }
                None if filter == "Creature.greatestPower+YouCtrl"
                    && (cmp, n) == (Cmp::AtLeast, 1) =>
                {
                    Condition::ControlGreatestPower
                }
                None if self.in_trigger
                    && self.trig.is_player("TriggeredPlayer")
                    && event_controlled(filter).is_some() =>
                {
                    self.event_player_count(filter, None, cmp, n)?
                }
                None => {
                    let what = self.selector(filter)?;
                    match cmp {
                        Cmp::AtLeast => Condition::Control { what, at_least: n },
                        Cmp::AtMost => Condition::ControlAtMost { what, at_most: n },
                        _ => Condition::Compare {
                            amount: Amount::Count(what),
                            cmp,
                            n,
                        },
                    }
                }
                // D-2141. CR 608.2b,h. Check the sole legal target's
                // color even if the move to hand was redirected.
                Some("Remembered")
                    if self.memory
                        && !self.in_effect
                        && chain.remembered_graveyard_target
                        && previous.len() == 1
                        && rd.rec.head() == Some(("DB", "Mana"))
                        && check.is_none()
                        && (cmp, n) == (Cmp::AtLeast, 1)
                        && let Some(c) = filter.strip_prefix("Card.").and_then(color) =>
                {
                    rd.get("ConditionDefined");
                    Condition::Is {
                        what: ObjRef::Target(0),
                        matches: vec![Selector {
                            colors: vec![c],
                            ..Selector::default()
                        }],
                        negated: false,
                    }
                }
                // D-745. CR 608.2h. In an immediate test of the
                // permanents that just left, YouCtrl names the controller
                // before departure. Every such object was a permanent.
                Some("Remembered")
                    if self.memory
                        && !self.in_effect
                        && matches!(previous,[Effect::Note(prior)] if matches!((prior.as_ref(),filter),
                    (Effect::EachPlayer(EachPlayerAction::SacrificeCreature(_))|Effect::Sacrifice{..}|Effect::SacrificeChoice{..},"Card.Permanent+YouCtrl")
                    | (Effect::MoveAll{from:CardZone::Battlefield,to:CardDest::Hand,..},"Permanent.!token+YouCtrl"))) =>
                {
                    rd.get("ConditionDefined");
                    Condition::Compare {
                        amount: Amount::Noted(vec![Selector {
                            controller: Who::You,
                            token: filter.contains("!token").then_some(false),
                            ..Selector::default()
                        }]),
                        cmp,
                        n,
                    }
                }
                // D-2804. CR 118.12. An unfiltered test on the
                // sacrifice just paid includes tokens and redirected
                // departures. It does not inspect a graveyard card.
                Some("RememberedLKI")
                    if self.memory
                        && self.in_spell
                        && !self.in_effect
                        && !self.in_delayed
                        && (filter, cmp, n) == ("Card", Cmp::AtLeast, 1)
                        && check.is_none()
                        && rd.rec.head() == Some(("DB", "Token"))
                        && matches!(previous,[Effect::Note(first)] if matches!(first.as_ref(),
                            Effect::Sacrifice{who:card_model::PlayerRef::You,amount:Amount::Fixed(1),..})) =>
                {
                    rd.get("ConditionDefined");
                    Condition::Compare {
                        amount: Amount::Noted(Vec::new()),
                        cmp,
                        n,
                    }
                }
                // D-2453. CR 701.8, 608.2h. Only a successful
                // destruction records the target's former types.
                Some("RememberedLKI")
                    if self.memory
                        && !self.in_effect
                        && (cmp, n) == (Cmp::AtLeast, 1)
                        && matches!(previous,[Effect::Note(first)] if matches!(first.as_ref(),Effect::Destroy{what:ObjRef::Target(0)}))
                        && let Some(ty) = card_type(filter)
                        && self.oracle_says("was destroyed this way") =>
                {
                    rd.get("ConditionDefined");
                    Condition::Compare {
                        amount: Amount::Noted(vec![Selector {
                            types: vec![ty],
                            ..Default::default()
                        }]),
                        cmp,
                        n,
                    }
                }
                // D-760. CR 608.2h. The controller and subtype
                // come from the permanent before its return.
                Some("RememberedLKI")
                    if self.memory
                        && !self.in_effect
                        && chain.returned_permanent
                        && chain.effects.len() == 1
                        && chain.noted_at == Some("Hand")
                        && matches!((cmp, n), (Cmp::AtLeast | Cmp::Exactly, 1)) =>
                {
                    rd.get("ConditionDefined");
                    // D-1495. The first instruction can only return
                    // a permanent. Even a token qualifies in this case.
                    let sel = if filter == "Card.Permanent"
                        && self.oracle_says("if a permanent was returned this way,")
                    {
                        Selector::default()
                    } else if filter == "Card.YouCtrl"
                        && (self.oracle_says("if you controlled that permanent,")
                            || self.oracle_says("if you controlled it,"))
                    {
                        Selector {
                            controller: Who::You,
                            ..Selector::default()
                        }
                    } else {
                        let (name, other) = filter
                            .strip_suffix(".Other")
                            .map_or((filter, false), |name| (name, true));
                        let word = name.to_lowercase();
                        if !self.known.subtypes.contains(name)
                            || if other {
                                !self.oracle_says(&format!(
                                    "if another {word} was returned this way,"
                                ))
                            } else {
                                !self.oracle_says(&format!("if it was a {word},"))
                                    && !self.oracle_says(&format!("if it was an {word},"))
                            }
                        {
                            self.block("condition:unsupported returned permanent comparison");
                            return None;
                        }
                        Selector {
                            subtypes: vec![name.into()],
                            other,
                            ..Selector::default()
                        }
                    };
                    Condition::Compare {
                        amount: Amount::Noted(vec![sel]),
                        cmp,
                        n,
                    }
                }
                Some(name) if self.memory && !self.in_effect && self.is_remembered(name) => {
                    rd.get("ConditionDefined");
                    let cards = self.card_alts(filter, true)?;
                    if cards
                        .iter()
                        .any(|s| s.controller != Who::Any || s.owner != Who::Any)
                    {
                        self.block("condition:remembered whose");
                        return None;
                    }
                    Condition::Compare {
                        amount: Amount::Noted(cards),
                        cmp,
                        n,
                    }
                }
                // D-118: "if it's a [type]", "if that creature has power 4 or greater": a test of
                // one object (the target, the object that triggered, the source) against a
                // filter. The vocabulary counts permanents (`Condition::Control`, `Compare`)
                // or "those cards", never one named object: needs a `Condition` about an
                // `ObjRef` (named by what the object is, to rank them).
                // D-119: "if it's an artifact creature", "if that creature was an Elemental":
                // one object — the target, the triggering object, this object — judged
                // against the filter (`Condition::Is`, named once the link's targets are
                // known: `object_condition`). Present (GE1/EQ1) or absent (EQ0).
                Some(
                    name @ ("Targeted"
                    | "ParentTarget"
                    | "ThisTargetedCard"
                    | "Self"
                    | "TriggeredCard"
                    | "TriggeredCardLKICopy"
                    | "TriggeredAttacker"
                    | "TriggeredAttackerLKICopy"
                    | "TriggeredBlocker"
                    | "TriggeredBlockerLKICopy"
                    | "TriggeredTarget"
                    | "TriggeredTargetLKICopy"),
                ) => {
                    rd.get("ConditionDefined");
                    let negated = match (cmp, n) {
                        (Cmp::AtLeast | Cmp::Exactly, 1) => false,
                        (Cmp::Exactly | Cmp::AtMost, 0) => true,
                        _ => {
                            self.block("condition:about one object, compared with a number");
                            return None;
                        }
                    };
                    // D-333. The counter instruction guarantees one
                    // spell. Its color is a test at resolution, not a
                    // restriction on which spell can be targeted.
                    let matches = if !negated
                        && filter == "Creature.greatestPower"
                        && ((name == "Targeted"
                            && rd.rec.get("ValidTgts") == Some("Creature")
                            && rd.rec.head().is_some_and(|(_, api)| api == "Destroy"))
                            || (name == "TriggeredAttackerLKICopy"
                                && self.in_trigger
                                && rd.rec.head() == Some(("DB", "Draw"))))
                    {
                        // D-1496. Check after earlier instructions in
                        // the chain, independent of target legality.
                        vec![Selector {
                            types: vec![CardType::Creature],
                            greatest_power: true,
                            ..Default::default()
                        }]
                    } else if name == "Targeted"
                        && rd.rec.head().is_some_and(|(_, api)| api == "Counter")
                        && rd.rec.get("TargetType") == Some("Spell")
                        && let Some(c) = filter.strip_prefix("Spell.").and_then(color)
                    {
                        vec![Selector {
                            colors: vec![c],
                            ..Selector::default()
                        }]
                    } else if name == "Targeted"
                        && !negated
                        && follows_counter()
                        && let Some(test) = filter.strip_prefix("Spell.")
                        && !test.contains(',')
                    {
                        // CR 608.2h. Use characteristics of the target on
                        // the stack, even after a successful counter.
                        let s = self.selector(&format!("Card.{test}"))?;
                        if s != (Selector {
                            types: s.types.clone(),
                            supertypes: s.supertypes.clone(),
                            subtypes: s.subtypes.clone(),
                            colors: s.colors.clone(),
                            ..Selector::default()
                        }) || s == Selector::default()
                        {
                            self.block("condition:expected spell characteristics");
                            return None;
                        }
                        vec![s]
                    } else if name == "Targeted"
                        && !negated
                        && filter == "Card"
                        && rd.rec.head().is_some_and(|(_, api)| api == "GenericChoice")
                        && rd.rec.get("ValidTgts").is_some()
                        && rd.rec.get("Defined") == Some("You")
                    {
                        // D-1120. A positive test for a chosen object.
                        // An unchosen slot has no object to match.
                        vec![Selector::default()]
                    } else {
                        self.card_alts(filter, false)?
                    };
                    if name == "TriggeredCardLKICopy"
                        && self.trig.spell
                        && matches.iter().any(|s| {
                            s != &Selector {
                                types: s.types.clone(),
                                supertypes: s.supertypes.clone(),
                                subtypes: s.subtypes.clone(),
                                not_types: s.not_types.clone(),
                                not_supertypes: s.not_supertypes.clone(),
                                not_subtypes: s.not_subtypes.clone(),
                                ..Selector::default()
                            }
                        })
                    {
                        self.block("condition:spell filter beyond types");
                        return None;
                    }
                    if matches.is_empty() {
                        self.block("condition:about one object, any card");
                        return None;
                    }
                    if matches.iter().any(|s| !s.asks_only_characteristics()) {
                        self.block(
                            "condition:about one object, a filter only a live object answers",
                        );
                        return None;
                    }
                    self.pending_is = Some(name);
                    Condition::Is {
                        what: ObjRef::This,
                        matches,
                        negated,
                    }
                }
                Some(name) => {
                    let what = match name {
                        "TriggeredNewCardLKICopy" => "the triggering object",
                        "TriggeredSourceLKICopy" => "this object",
                        "Remembered" | "RememberedLKI" | "Imprinted" | "Sacrificed"
                        | "Collected" => "remembered cards of a chain that doesn't note them",
                        _ => "another object",
                    };
                    self.block(format!("param:{}.ConditionDefined {what}", rd.what));
                    return None;
                }
            });
        }
        if let Some(name) = check {
            // D-568. Nonempty own group, with its maximum at least
            // that of the other group. Ties and negative power count.
            if self.in_trigger
                && present == Some("Creature.YouCtrl")
                && matches!(out, Some(Condition::Control { at_least: 1, .. }))
                && let Some(rhs) = rd
                    .rec
                    .get("ConditionSVarCompare")
                    .and_then(|v| v.strip_prefix("GE"))
                && let Some(test) = match (self.svar(name), self.svar(rhs)) {
                    (
                        Some("Count$Valid Creature.YouCtrl$GreatestCardPower"),
                        Some("Count$Valid Creature.YouDontCtrl$GreatestCardPower"),
                    ) => Some(Condition::ControlGreatestPower),
                    (
                        Some("Count$Valid Creature.YouCtrl$GreatestCardToughness"),
                        Some("Count$Valid Creature.YouDontCtrl$GreatestCardToughness"),
                    ) => Some(Condition::ControlGreatestToughness),
                    _ => None,
                }
            {
                rd.get("ConditionCheckSVar");
                rd.get("ConditionSVarCompare");
                return Some(Some(test));
            }
            if out.is_some() {
                self.block("condition:two");
                return None;
            }
            rd.get("ConditionCheckSVar");
            // D-1431. The comparison asks for the spell's last
            // mana value even if the counter attempt failed.
            if self
                .face
                .svars
                .get(name)
                .is_some_and(|v| v == "SpellTargeted$CardManaCostLKI")
            {
                if !follows_counter() {
                    self.block("condition:expected one preceding counter target");
                    return None;
                }
                self.svar(name)?;
                let (cmp, n) = self.compare(rd.get("ConditionSVarCompare").unwrap_or("GE1"))?;
                chain.refers_to_targets.set(true);
                return Some(Some(Condition::Compare {
                    amount: Amount::OfTarget {
                        slot: 0,
                        what: Measure::ManaValue,
                    },
                    cmp,
                    n,
                }));
            }
            if self.trig.name_checked
                && self.svar(name) == Some(ENTERING_NAME_CHECK)
                && rd.get("ConditionSVarCompare").unwrap_or("GE1") == "GE1"
            {
                // Already checked by the trigger on resolution.
                return Some(None);
            }
            out = Some(self.checked_amount(
                name,
                rd.get("ConditionSVarCompare").unwrap_or("GE1"),
                true,
            )?);
        }
        Some(out)
    }

    /// D-611. CR 608.2h. Require a single target and an
    /// explicit question about its characteristics before the
    /// first instruction moved it. A check on the new object
    /// would instead require following a card across zones.
    pub(super) fn past_target(
        &self,
        chain: &Chain,
        name: &str,
        filters: &[Selector],
        negated: bool,
    ) -> bool {
        if name != "Targeted" || negated || !chain.groups.is_empty() {
            return false;
        }
        let [filter] = filters else { return false };
        match (chain.targets.as_slice(), chain.effects.first()) {
            (
                [TargetFilter::CardInGraveyard { .. }],
                Some(Effect::Exile {
                    what: ObjRef::Target(0),
                }),
            ) => {
                *filter
                    == (Selector {
                        types: [CardType::Creature].into(),
                        ..Selector::default()
                    })
                    && self.oracle_says("if it was a creature card,")
            }
            (
                [target @ (TargetFilter::Permanent(_) | TargetFilter::Creature)],
                Some(Effect::ReturnToHand {
                    what: ObjRef::Target(0),
                }),
            ) => filter.mana_value_max.is_some_and(|n| {
                *filter
                    == (Selector {
                        mana_value_max: Some(n),
                        ..Selector::default()
                    })
                    && match target {
                        // D-2456. A past-tense test on the one
                        // creature just returned, never the new card.
                        TargetFilter::Creature => {
                            chain.effects.len() == 1
                                && self.oracle_says(&format!("if its mana value was {n} or less,"))
                        }
                        _ => self
                            .oracle_says(&format!("if that permanent had mana value {n} or less,")),
                    }
            }),
            _ => false,
        }
    }

    /// D-119: the one object `ConditionDefined$ <name>` names for a condition of the link
    /// whose own targets begin at slot `own`: the chain's one target (Forge's `Targeted` is
    /// every target of the chain), this link's own one target, this object, or the
    /// triggering object — as it last was for one that left the battlefield (`…LKICopy`;
    /// Forge's plain name follows the card to its new zone, which is not compiled).
    pub(super) fn object_condition(
        &mut self,
        name: &str,
        chain: &Chain,
        triggered: bool,
        own: usize,
        moved_before: bool,
    ) -> Option<ObjRef> {
        let slot = match name {
            "Self" if self.in_effect => {
                self.block("defined:Self in an effect");
                return None;
            }
            "Self" => return Some(ObjRef::This),
            "TriggeredCardLKICopy" if triggered && self.trig.spell => {
                return Some(ObjRef::Triggering);
            }
            "Targeted" | "ParentTarget" if chain.targets.len() == 1 => 0,
            "ThisTargetedCard" if chain.targets.len() == own + 1 => own,
            "Targeted" | "ParentTarget" | "ThisTargetedCard" => {
                self.block("condition:about one object, not the chain's one target");
                return None;
            }
            _ if triggered => {
                return match self.trig.named(name) {
                    Some(Named::This) => Some(ObjRef::This),
                    Some(Named::It) if self.trig.left && !name.ends_with("LKICopy") => {
                        self.block("condition:about the card a permanent became");
                        None
                    }
                    Some(Named::It) => Some(ObjRef::Triggering),
                    None => {
                        self.block(format!("condition:about one object, {}", shape(name)));
                        None
                    }
                };
            }
            _ => {
                self.block(format!("condition:about one object, {}", shape(name)));
                return None;
            }
        };
        if moved_before {
            self.block("condition:about a target a link moved");
            return None;
        }
        let object = matches!(
            chain.targets[slot],
            TargetFilter::Creature
                | TargetFilter::Spell
                | TargetFilter::Permanent(_)
                | TargetFilter::CardInGraveyard { .. }
                | TargetFilter::SpellMatching(_)
                | TargetFilter::OnStack {
                    abilities: false,
                    ..
                }
        );
        // CR 608.2b,h. A fixed optional slot still names at most one
        // object. Resolve::decides returns None for an unchosen slot,
        // even for a negative test like "wasn't dealt damage".
        let grouped = chain.groups.iter().any(|g| {
            (g.first as usize..g.first as usize + g.count as usize).contains(&slot)
                && (g.count != 1 || g.variable.is_some())
        });
        if !object || grouped {
            self.block("condition:about one object, variable or several targets");
            return None;
        }
        // ThisTargetedCard belongs to this link alone, even when a later
        // instruction (e.g. Fight) adds another target (D-133).
        if name != "ThisTargetedCard" {
            chain.refers_to_targets.set(true);
        }
        Some(ObjRef::Target(slot as u8))
    }

    /// Does a link after `rec` in its `SubAbility$` chain mention `word` in a parameter?
    pub(super) fn later_link_mentions(&self, rec: &Record, word: &str) -> bool {
        let mut next = rec.get("SubAbility");
        for _ in 0..32 {
            let Some(name) = next else {
                return false;
            };
            let Some((_, r)) = self.records.iter().find(|(n, _)| n == name) else {
                return false;
            };
            if r.params.iter().any(|(_, v)| v.contains(word)) {
                return true;
            }
            next = r.get("SubAbility");
        }
        true
    }

    /// D-1121. The remembered set has one card in exile plus
    /// every new token from this particular copy instruction.
    pub(super) fn excludes_created_tokens(&mut self, copy: &Record) -> Option<()> {
        let next = self.sub(copy.get("SubAbility")?)?;
        let filter = next.get("ChangeType")?;
        let clear = next.get("SubAbility")?;
        require_fields(
            next,
            &[
                ("DB", "ChangeZoneAll"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("ChangeType", filter),
                ("SubAbility", clear),
            ],
        )?;
        let set = self.selector(filter)?;
        if set.token != Some(true) || set.noted != Some(false) {
            return None;
        }
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )
    }

    /// D-229. A lone triggered copy with a delayed ending can
    /// explicitly record its tokens. The delayed trigger already
    /// keeps those identities. Do not allow another memory reader.
    pub(super) fn copy_memory_only(&self, first: &Record) -> bool {
        let face = self.face;
        self.in_trigger
            && self.trig.entered
            && matches!(first.head(), Some(("AB" | "DB", "CopyPermanent")))
            && first.get("RememberTokens") == Some("True")
            && first.get("SubAbility").is_none()
            && first.get("AtEOT").and_then(at_eot).is_some()
            && face.abilities.is_empty()
            && face.statics.is_empty()
            && face.replacements.is_empty()
            && face.keywords.is_empty()
            && face.triggers.len() == 1
            && !face.triggers[0]
                .params
                .iter()
                .any(|(_, v)| v.contains("Remembered"))
            && !face.svars.values().any(|v| v.contains("Remembered"))
    }

    /// D-589. CR 400.7, 603.7c. Some two-link chains give
    /// the exiled card straight to a return instruction or to its
    /// delayed ability. There is no persistent set to clear.
    pub(super) fn local_exile_return(&self, first: &Record) -> bool {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || first.get("Origin") != Some("Battlefield")
            || first.get("Destination") != Some("Exile")
        {
            return false;
        }
        let read = |key: &str| self.records.iter().find(|(n, _)| n == key).map(|(_, r)| r);
        let Some(next) = first.get("SubAbility").and_then(read) else {
            return false;
        };
        if next.get("SubAbility").is_some() {
            return false;
        }
        let triggered_self = self.in_trigger
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("Defined") == Some("Self");
        let returns = |r: &Record, defined: &str| {
            r.head() == Some(("DB", "ChangeZone"))
                && (r.get("Origin") == Some("Exile")
                    || (triggered_self && r.get("Origin") == Some("Exile,Command")))
                && r.get("Destination") == Some("Battlefield")
                && r.get("Defined") == Some(defined)
                && r.get("SubAbility").is_none()
                && !REMEMBER.iter().any(|k| r.get(k).is_some())
        };
        match first.head() {
            Some((root @ ("AB" | "DB"), "ChangeZone"))
                if ((!self.in_trigger && root == "AB") || triggered_self)
                    && first.get("Defined") == Some("Self")
                    && first.get("RememberChanged") == Some("True")
                    && first.get("ValidTgts").is_none() =>
            {
                // D-2308. The source has left, and the delayed
                // ability keeps the only exiled object independently.
                if root == "AB"
                    && self.oracle_says("return it to the battlefield under your control at the beginning of the next end step")
                    && let Some(exec) = next.get("Execute")
                    && require_fields(next, &[
                        ("DB","DelayedTrigger"), ("Mode","Phase"), ("Phase","End of Turn"),
                        ("RememberObjects","Remembered"), ("Execute",exec),
                    ]).is_some()
                {
                    return read(exec).is_some_and(|r| require_fields(r, &[
                        ("DB","ChangeZone"), ("Defined","DelayTriggerRememberedLKI"),
                        ("Origin","Exile"), ("Destination","Battlefield"),
                    ]).is_some());
                }
                next.head() == Some(("DB", "DelayedTrigger"))
                    && next.get("Mode") == Some("Phase")
                    && next
                        .get("Phase")
                        .is_some_and(|phase| phase.eq_ignore_ascii_case("End of Turn"))
                    && next.get("ConditionDefined") == Some("Remembered")
                    && next.get("ConditionPresent") == Some("Card")
                    && next.get("RememberObjects") == Some("Remembered")
                    && next
                        .get("Execute")
                        .and_then(read)
                        .is_some_and(|r| returns(r, "DelayTriggerRememberedLKI"))
            }
            // D-973. The same immediate return can be part of
            // an activated ability, including an explicit minimum
            // of one. Each resolution has its own exile object.
            Some((head @ ("AB" | "DB"), "ChangeZone"))
                if (head == "DB") == self.in_trigger
                    && first.get("RememberTargets") == Some("True")
                    && first.get("ForgetOtherTargets") == Some("True")
                    && first.get("ValidTgts").is_some()
                    && matches!(first.get("TargetMin"), None | Some("1"))
                    && first.get("TargetMax").is_none()
                    && first.get("Defined").is_none() =>
            {
                returns(next, "Remembered")
            }
            _ => false,
        }
    }

    /// D-623. CR 113.7a, 400.7j. The grant recipient exiles itself.
    /// The return is part of that activation, with a fresh record of
    /// the actual exiled object and no subsequent read.
    pub(super) fn granted_self_return(&self, first: &Record) -> bool {
        if self.granting != 1
            || self.in_effect
            || self.in_delayed
            || self.in_trigger
            || self.from_zone != ActivationZone::Battlefield
            || first.head() != Some(("AB", "ChangeZone"))
        {
            return false;
        }
        let (Some(cost), Some(next)) = (
            first.get("Cost").filter(|c| !c.is_empty()),
            first.get("SubAbility"),
        ) else {
            return false;
        };
        require_fields(
            first,
            &[
                ("AB", "ChangeZone"),
                ("Cost", cost),
                ("Defined", "Self"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("SubAbility", next),
                ("RememberChanged", "True"),
                ("ForgetOtherRemembered", "True"),
            ],
        )
        .is_some()
            && self
                .records
                .iter()
                .find(|(n, _)| n == next)
                .is_some_and(|(_, r)| {
                    require_fields(
                        r,
                        &[
                            ("DB", "ChangeZone"),
                            ("Defined", "Remembered"),
                            ("Origin", "All"),
                            ("Destination", "Battlefield"),
                            ("GainControl", "True"),
                        ],
                    )
                    .is_some()
                })
    }

    /// D-660. DigEffect records the same cards twice. The sole
    /// permission consumes the remembered list, then the host spell
    /// leaves the stack. No other ability may read the second list.
    pub(super) fn duplicate_exile_record(&mut self, dig: &'a Record) -> Option<()> {
        if self.permanent()
            || self.face.abilities.len() != 1
            || !self.in_spell
            || !self.face.triggers.is_empty()
            || !self.face.statics.is_empty()
            || !self.face.replacements.is_empty()
            || !self.face.keywords.is_empty()
            || dig.get("RememberChanged") != Some("True")
            || dig.get("DestinationZone") != Some("Exile")
            || dig.get("ChangeNum") != Some("All")
        {
            return None;
        }
        let permit = self.sub(dig.get("SubAbility")?)?;
        let grant = permit.get("StaticAbilities")?;
        let end = permit.get("SubAbility")?;
        let remembered = permit.get("RememberObjects")?;
        if !matches!(remembered, "Remembered" | "RememberedCard") {
            return None;
        }
        require_fields(
            permit,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", grant),
                ("RememberObjects", remembered),
                ("ForgetOnMoved", "Exile"),
                ("Duration", "UntilTheEndOfYourNextTurn"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(grant)?,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
                ("MayPlay", "True"),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )
    }

    /// Does the chain starting at `first` keep its "remembered" cards to itself (D-069)?
    /// It remembers some, and its only `Cleanup` forgets them. Then
    /// whatever reads them is in the chain, between the two (Forge's memory lives on the
    /// card, and no other chain of a compiled card leaves anything in it).
    pub(super) fn local_memory(&self, first: &'a Record) -> (bool, bool) {
        let mut links = vec![first];
        while let Some(name) = links.last().and_then(|r| r.get("SubAbility")) {
            match self.records.iter().find(|(n, _)| n == name) {
                Some((_, r)) if links.len() < 32 => links.push(r),
                _ => break,
            }
        }
        // D-2813. The token loop also uses the lowercase flag.
        // The complete repetition and its token action are checked
        // together by destroyed_permanent_tokens.
        if let [destroy, repeat, clear] = links.as_slice()
            && destroy.head() == Some(("SP", "DestroyAll"))
            && destroy.get("RememberDestroyed") == Some("True")
            && repeat.head() == Some(("DB", "RepeatEach"))
            && repeat.get("DefinedCards") == Some("DirectRemembered")
            && require_fields(clear, &[("DB", "Cleanup"), ("ClearRemembered", "true")]).is_some()
        {
            return (true, true);
        }
        // D-2375. Only a complete chain can consume the cards
        // moved by a surveil. A missing filter would recover the
        // whole graveyard, including unrelated cards.
        if first.head().is_some_and(|(_, api)| api == "Surveil")
            && first.get("RememberMoved").is_some()
        {
            if let [_, take, clear] = links.as_slice()
                && first.get("RememberMoved") == Some("True")
                && let Some(filter) = take.get("ChangeType")
                && !filter.contains(',')
                && filter
                    .strip_suffix("+IsRemembered")
                    .is_some_and(|s| !s.contains("IsRemembered"))
                && let Some(next) = take.get("SubAbility")
                && require_fields(
                    take,
                    &[
                        ("DB", "ChangeZoneAll"),
                        ("Origin", "Graveyard"),
                        ("Destination", "Hand"),
                        ("ChangeType", filter),
                        ("SubAbility", next),
                    ],
                )
                .is_some()
                && require_fields(clear, &[("DB", "Cleanup"), ("ClearRemembered", "True")])
                    .is_some()
            {
                return (true, true);
            }
            return (false, true);
        }
        // D-1525. This terminal instruction only needs the target's
        // mana value on the stack. It lowers to OfTarget, so nothing
        // remains on the spell for a later ability to observe.
        if let [counter, energy] = links.as_slice()
            && self.face.abilities.len() == 1
            && let Some(after) = counter.get("SubAbility")
            && require_fields(
                counter,
                &[
                    ("SP", "Counter"),
                    ("TargetType", "Spell"),
                    ("ValidTgts", "Card"),
                    ("RememberCounteredCMC", "True"),
                    ("SubAbility", after),
                ],
            )
            .is_some()
            && let Some(num) = energy.get("CounterNum")
            && require_fields(
                energy,
                &[
                    ("DB", "PutCounter"),
                    ("Defined", "You"),
                    ("CounterType", "ENERGY"),
                    ("CounterNum", num),
                ],
            )
            .is_some()
            && self
                .face
                .svars
                .get(num)
                .is_some_and(|n| n == "Count$RememberedNumber")
        {
            return (true, true);
        }
        // D-2109. The choice shrinks the batch to the chosen card,
        // which is then forgotten. one_exiled_permission validates
        // the full sequence including the grant's linked permission.
        if let [_, dig, choose, grant, clear] = links.as_slice()
            && first.head() == Some(("AB", "Mana"))
            && first.get("Planeswalker") == Some("True")
            && dig.head() == Some(("DB", "Dig"))
            && dig.get("RememberChanged") == Some("True")
            && choose.head() == Some(("DB", "ChooseCard"))
            && choose.get("ForgetOtherRemembered") == Some("True")
            && choose.get("ChoiceZone") == Some("Exile")
            && grant.get("RememberObjects") == Some("ChosenCard")
            && require_fields(clear, &[("DB", "Cleanup"), ("ClearChosenCard", "True")]).is_some()
        {
            return (true, true);
        }
        // D-1376. One consumer of the revealed group, then forget it.
        if first.get("RememberRevealed").is_some()
            && first.head().is_some_and(|(_, api)| api == "Dig")
        {
            let linked = || -> Option<()> {
                let [_, create, clear] = links.as_slice() else {
                    return None;
                };
                let n = create.get("TokenAmount")?;
                if first.get("Reveal") != Some("True")
                    || first.get("RememberRevealed") != Some("True")
                    || first.get("DestinationZone").unwrap_or("Hand") != "Hand"
                    || first.get("DestinationZone2") != Some("Graveyard")
                    || self.face.svars.get(n)? != "Count$ValidGraveyard Card.IsRemembered"
                {
                    return None;
                }
                require_fields(
                    create,
                    &[
                        ("DB", "Token"),
                        ("TokenAmount", n),
                        ("TokenScript", create.get("TokenScript")?),
                        ("TokenOwner", "You"),
                        ("SubAbility", create.get("SubAbility")?),
                    ],
                )?;
                require_fields(clear, &[("DB", "Cleanup"), ("ClearRemembered", "True")])
            };
            return (linked().is_some(), true);
        }
        // D-1098. Actual damage has one reader, the immediately
        // linked replacement. The only possible continuation after
        // cleanup is an independent shuffle of the resolving spell.
        if first.get("RememberDamaged").is_some() {
            let local = match links.as_slice() {
                [_, clear] => {
                    require_fields(clear, &[("DB", "Cleanup"), ("ClearRemembered", "True")])
                        .is_some()
                }
                // D-1517. A conditional scry reads the spell's cost,
                // leaving the actual damage recipients intact.
                [_, scry, clear]
                    if self.in_spell
                        && self.face.keywords.iter().any(|k| k == "Bargain")
                        && scry.head() == Some(("DB", "Scry")) =>
                {
                    scry.get("SubAbility").is_some_and(|end| {
                        require_fields(
                            scry,
                            &[
                                ("DB", "Scry"),
                                ("ScryNum", "1"),
                                ("Condition", "Bargain"),
                                ("SubAbility", end),
                            ],
                        )
                        .is_some()
                            && require_fields(
                                clear,
                                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
                            )
                            .is_some()
                    })
                }
                [_, clear, tail] if self.in_spell => clear.get("SubAbility").is_some_and(|next| {
                    require_fields(
                        clear,
                        &[
                            ("DB", "Cleanup"),
                            ("ClearRemembered", "True"),
                            ("SubAbility", next),
                        ],
                    )
                    .is_some()
                        && require_fields(
                            tail,
                            &[
                                ("DB", "ChangeZone"),
                                ("Origin", "Stack"),
                                ("Defined", "Parent"),
                                ("Destination", "Library"),
                                ("Shuffle", "True"),
                            ],
                        )
                        .is_some()
                }),
                _ => false,
            };
            return (local, true);
        }
        let writes = links.iter().any(|r| {
            REMEMBER.iter().any(|k| r.get(k).is_some())
                || ((r.head() == Some(("DB", "PutCounter")) && r.get("Choices").is_some()
                    || matches!(r.head(), Some(("DB" | "SP" | "AB", "PutCounter")))
                        && r.get("Bolster").is_some())
                    && r.get("RememberCards") == Some("True"))
        });
        let cleanup = |r: &Record| r.head().map(|h| h.1) == Some("Cleanup");
        // D-1058, D-1060. The only continuations after cleanup
        // are single instructions independent of the old list.
        let fixed_tokens = |r: &Record| -> Option<()> {
            let n = r.get("TokenAmount")?;
            n.parse::<u32>().ok()?;
            require_fields(
                r,
                &[
                    ("DB", "Token"),
                    ("TokenScript", r.get("TokenScript")?),
                    ("TokenAmount", n),
                ],
            )
        };
        // D-1572. The amount and color choice are independent
        // of remembered objects, as is the spell's cast origin.
        let hand_mana = |r: &Record| -> Option<()> {
            let amount = r.get("Amount")?;
            amount.parse::<u32>().ok().filter(|&n| n > 0)?;
            require_fields(
                r,
                &[
                    ("DB", "Mana"),
                    ("Produced", "Any"),
                    ("Amount", amount),
                    ("ConditionDefined", "Self"),
                    ("ConditionPresent", "Card.wasCastFromYourHand"),
                    ("ConditionCompare", "EQ1"),
                ],
            )
        };
        let scope = match links.as_slice() {
            [scope @ .., tail]
                if require_fields(tail, &[("DB", "Draw")]).is_some()
                    || self.in_spell
                        && !self.in_trigger
                        && !self.permanent()
                        && hand_mana(tail).is_some()
                    || fixed_tokens(tail).is_some()
                    || require_fields(tail, &[("DB", "RingTemptsYou")]).is_some()
                    || tail.get("ConditionCheckSVar").is_some_and(|check| {
                        require_fields(
                            tail,
                            &[
                                ("DB", "AddPhase"),
                                ("ExtraPhase", "End of Turn"),
                                ("AfterPhase", "End of Turn"),
                                ("ConditionCheckSVar", check),
                                ("ConditionSVarCompare", "LT1"),
                            ],
                        )
                        .is_some()
                    }) =>
            {
                scope
            }
            all => all,
        };
        let forgets = scope.last().is_some_and(|r| {
            cleanup(r)
                && r.get("ClearRemembered") == Some("True")
                && !r.params.iter().any(|(k, _)| k.starts_with("Condition"))
        }) && links.iter().filter(|r| cleanup(r)).count() == 1;
        // D-1123. The only consumer counts the permanents exiled
        // by the first instruction. The spell has no later reader.
        let incubate = self.in_spell
            && !self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && matches!(links.as_slice(), [exile,last] if
                exile.head()==Some(("SP","ChangeZoneAll"))
                && exile.get("Origin")==Some("Battlefield")
                && exile.get("Destination")==Some("Exile")
                && exile.get("RememberChanged")==Some("True")
                && exile.get("ValidTgts").is_none()
                && last.get("Amount").is_some_and(|n| self.face.svars.get(n).is_some_and(|v|v=="Remembered$Amount")
                    && require_fields(last,&[("DB","Incubate"),("Amount",n)]).is_some()));
        // D-1060. This two-link spell has no further readers.
        // The final instruction sees only actual battlefield arrivals.
        let untap = self.in_spell
            && !self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && matches!(links.as_slice(),[dig,last] if dig.head()==Some(("SP","Dig"))
                && dig.get("Reveal")==Some("True") && dig.get("ChangeNum")==Some("All")
                && dig.get("DestinationZone")==Some("Battlefield")
                && dig.get("Tapped")==Some("True") && dig.get("RememberChanged")==Some("True")
                && last.head()==Some(("DB","Untap")) && last.get("Defined")==Some("Remembered")
                && last.get("ConditionZone")==Some("Graveyard") && last.get("ConditionPresent").is_some()
                && last.params.iter().all(|(k,_)| matches!(k.as_str(),"DB"|"Defined"|"ConditionPresent"|"ConditionZone"|"ConditionCompare")||TEXT_ONLY.contains(&k.as_str())));
        (
            writes
                && (forgets
                    || incubate
                    || untap
                    || self.local_exile_return(first)
                    || self.granted_self_return(first)),
            writes,
        )
    }
}

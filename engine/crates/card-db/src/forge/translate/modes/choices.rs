//! Choosing cards, creature types and sources.

use super::super::{Rd, Record, Tx, keywords, require_fields};
use super::{ModeInput, ModeMatch};
use card_model::{
    Amount, CardZone, ChoiceOf, ContinuousEffect, CounterKind, Effect, Mode, ObjRef, OfChosen,
    PlayerRef, TargetFilter,
};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn initial_choices(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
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
            && first.head() == Some(("SP", "ChooseCard"))
            && first.get("TgtZone") == Some("Graveyard")
            && first.get("TargetMin") == Some("0")
        {
            let mode = self.graveyard_target_damage(first);
            if mode.is_none() {
                self.block("ChooseCard:unsupported graveyard target group");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "ChooseCard"))
            && first.get("ValidTgts") == Some("Creature.YouCtrl")
            && first.get("SubAbility").is_some_and(|sub| {
                self.records
                    .iter()
                    .any(|(n, r)| n == sub && r.head() == Some(("DB", "DestroyAll")))
            })
        {
            let mode = self.destroy_weaker(first);
            if mode.is_none() {
                self.block("ChooseCard:unsupported power comparison");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn linked_choices(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if triggered
            && !priced_mode
            && root == "DB"
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && first.head() == Some(("DB", "ChooseType"))
            && first.get("Type") == Some("Creature")
            && first.get("Defined") == Some("You")
        {
            let mode = self.local_creature_type(first);
            if mode.is_none() {
                self.block("ChooseType:unsupported local trigger follow-up");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn remaining_choices(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && !triggered
            && root == "SP"
            && first.head() == Some(("SP", "ChooseSource"))
            && !self.permanent()
        {
            let mode = self.reflect_next(first);
            if mode.is_none() {
                self.block("ChooseSource:unsupported prevention or follow-up damage");
            }
            return Break(mode);
        }

        if triggered
            && !priced_mode
            && self.permanent()
            && root == "DB"
            && first.head() == Some(("DB", "ChooseCard"))
            && first.get("Defined") == Some("TriggeredDefendingPlayer & You")
        {
            let mode = self.discard_or_sacrifice_for_lands(first);
            if mode.is_none() {
                self.block("ChooseCard:unsupported joint discard or sacrifice");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "ChooseCard"))
            && first.get("ChoiceZone") == Some("Graveyard")
            && first.get("Choices") == Some("Card.YouOwn")
            && first.get("AtRandom") == Some("True")
        {
            let mode = self.recover_random_graveyard(first);
            if mode.is_none() {
                self.block("ChooseCard:unsupported random graveyard follow-up");
            }
            return Break(mode);
        }
        if !triggered
            && root == "SP"
            && first.head() == Some(("SP", "ChooseCard"))
            && first.get("Choices").is_some()
            && first.get("Mandatory") == Some("True")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.get("ReplacementEffects").is_some())
            })
        {
            let parsed = self.choose_damage_redirect(first);
            if parsed.is_none() {
                self.block("ChooseCard:unsupported damage redirection");
            }
            return Break(parsed);
        }
        // D-683. A mode chooses its permanent on resolution. Mode
        // prices have already been read by the enclosing Charm.
        if !triggered
            && root == "DB"
            && first.head() == Some(("DB", "ChooseCard"))
            && first.get("Choices").is_some()
            && (first.get("Mandatory") == Some("True")
                || !priced_mode
                    && self.in_spell
                    && first.get("Choices") == Some("Creature")
                    && first.get("SubAbility").is_some_and(|name| {
                        self.records
                            .iter()
                            .any(|(n, r)| n == name && r.head() == Some(("DB", "PutCounter")))
                    }))
        {
            let parsed = self.choose_for_keywords(first, priced_mode);
            if parsed.is_none() {
                self.block("ChooseCard:unsupported permanent choice or keyword grant");
            }
            return Break(parsed);
        }
        if !triggered
            && root == "AB"
            && first.head() == Some(("AB", "ChooseCard"))
            && first.get("Choices") == Some("Creature.YouCtrl+equipped")
        {
            let parsed = self.unattach_grant(first);
            if parsed.is_none() {
                self.block("ChooseCard:unsupported equipment detachment");
            }
            return Break(parsed);
        }
        if !triggered
            && root == "AB"
            && first.head() == Some(("AB", "ChooseCard"))
            && first.get("ChoiceZone") == Some("Hand,Library")
        {
            let parsed = self.reveal_hand_or_top(first);
            if parsed.is_none() {
                self.block("ChooseCard:unsupported reveal from hand or library");
            }
            return Break(parsed);
        }
        if !triggered
            && root == "AB"
            && first.head() == Some(("AB", "ChooseCard"))
            && first.get("ChoiceZone") == Some("Exile")
        {
            let parsed = self.choose_marked_exile(first);
            if parsed.is_none() {
                self.block("ChooseCard:unsupported exile choice or permission");
            }
            return Break(parsed);
        }
        if triggered
            && root == "DB"
            && first.head() == Some(("AB", "ChooseCard"))
            && first.get("Choices") == Some("Card.YouOwn+DrawnThisTurn")
        {
            let parsed = self.drawn_card_price(first);
            if parsed.is_none() {
                self.block("ChooseCard:unsupported draw and return sequence");
            }
            return Break(parsed);
        }
        // D-1685. This is a public choice during resolution. The
        // departure trigger is linked to the chosen permanent.
        if triggered
            && root == "DB"
            && first.head() == Some(("DB", "ChooseCard"))
            && first.get("Choices") == Some("Creature.OppCtrl")
            && first.get("Mandatory") == Some("True")
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.trig.it_is_this
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name && r.get("ValidCards") == Some("Creature.Other+!ChosenCardStrict")
                })
            })
        {
            let parsed = (|| {
                let next = first.get("SubAbility")?;
                require_fields(
                    first,
                    &[
                        ("DB", "ChooseCard"),
                        ("Choices", "Creature.OppCtrl"),
                        ("Mandatory", "True"),
                        ("SubAbility", next),
                    ],
                )?;
                let change = self.sub(next)?;
                let p = change.get("NumAtt")?;
                let t = change.get("NumDef")?;
                require_fields(
                    change,
                    &[
                        ("DB", "PumpAll"),
                        ("NumAtt", p),
                        ("NumDef", t),
                        ("ValidCards", "Creature.Other+!ChosenCardStrict"),
                    ],
                )?;
                Some(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::ChooseCreatureAndModifyOthers {
                        power: p.parse().ok()?,
                        toughness: t.parse().ok()?,
                    },
                })
            })();
            if parsed.is_none() {
                self.block("ChooseCard:unsupported exclusion from group modifier");
            }
            return Break(parsed);
        }
        Continue(())
    }

    /// D-1394. One choice consumed by a single follow-up. No target
    /// or delayed ability can need a choice not made until resolution.
    fn local_creature_type(&mut self, first: &'a Record) -> Option<Mode> {
        let after = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChooseType"),
                ("Defined", "You"),
                ("Type", "Creature"),
                ("SubAbility", after),
            ],
        )?;
        let next = self.sub(after)?;
        if next.get("SubAbility").is_some()
            || !matches!(
                next.head(),
                Some(("DB", "PumpAll" | "Draw" | "Token" | "ChangeZoneAll"))
            )
        {
            return None;
        }
        let mut mode = self.chain_mode(next, true, "DB", false)?;
        let typed = match &mode.effect {
            Effect::Seq(parts) => matches!(
                parts.as_slice(),
                [Effect::SetX(Amount::Count(s)),
                    Effect::Draw { who: PlayerRef::You, amount: Amount::X }
                    | Effect::CreateToken {who: PlayerRef::You, count: Amount::X, ..}]
                    if s.chosen == Some(OfChosen::Type)
            ),
            Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::Count(s),
            }
            | Effect::CreateToken {
                who: PlayerRef::You,
                count: Amount::Count(s),
                ..
            }
            | Effect::ApplyAll {
                affected: s,
                until_end_of_turn: true,
                ..
            } => s.chosen == Some(OfChosen::Type),
            Effect::MoveAll {
                from: CardZone::Graveyard,
                cards,
                shuffle: true,
                ..
            } => matches!(cards.as_slice(),[s] if s.chosen==Some(OfChosen::Type)),
            _ => false,
        };
        if !typed || !mode.targets.is_empty() || !mode.groups.is_empty() {
            return None;
        }
        mode.effect = Effect::Seq(vec![Effect::Choose(ChoiceOf::CreatureType), mode.effect]);
        Some(mode)
    }

    /// D-1348. The first link declares the sole target of the comparison.
    fn destroy_weaker(&mut self, first: &'a Record) -> Option<Mode> {
        let sub = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChooseCard"),
                ("ValidTgts", "Creature.YouCtrl"),
                ("SubAbility", sub),
            ],
        )?;
        let destroy = self.sub(sub)?;
        let filter = destroy.get("ValidCards")?;
        require_fields(destroy, &[("DB", "DestroyAll"), ("ValidCards", filter)])?;
        let power = filter.strip_prefix("Creature.powerLT")?;
        (self.svar(power)? == "Targeted$CardPower").then_some(())?;
        Some(Mode {
            targets: vec![TargetFilter::Permanent(vec![
                self.selector("Creature.YouCtrl")?,
            ])],
            groups: Vec::new(),
            effect: Effect::DestroyWeaker,
        })
    }

    /// D-683. This choice belongs to the resolving mode.
    fn choose_for_keywords(&mut self, first: &'a Record, priced: bool) -> Option<Mode> {
        let rd = Rd::new(first, "ChooseCard");
        if priced {
            rd.get("ModeCost");
        }
        rd.get("ChoiceTitle");
        let mandatory = rd.get("Mandatory");
        let choices = rd.get("Choices")?;
        let what = self.permanent_selector(choices)?;
        let next = self.sub(rd.get("SubAbility")?)?;
        // D-2251. Remember the creature selected on resolution. Its
        // keyword grant is independent of the counters being placed.
        let (pump, count) = if next.head() == Some(("DB", "PutCounter")) {
            if priced
                || !self.in_spell
                || choices != "Creature"
                || mandatory.is_some()
                || !self.oracle_says("up to one creature")
            {
                return None;
            }
            let n = next.get("CounterNum")?;
            let grant = next.get("SubAbility")?;
            require_fields(
                next,
                &[
                    ("DB", "PutCounter"),
                    ("Defined", "ChosenCard"),
                    ("CounterType", "P1P1"),
                    ("CounterNum", n),
                    ("SubAbility", grant),
                ],
            )?;
            (
                self.sub(grant)?,
                Some(super::super::positive_keyword_number(n)?),
            )
        } else if mandatory == Some("True") {
            (next, None)
        } else {
            return None;
        };
        let kw = pump.get("KW")?;
        require_fields(
            pump,
            &[("DB", "Pump"), ("Defined", "ChosenCard"), ("KW", kw)],
        )?;
        let keywords = keywords(kw)?;
        rd.finish(&mut self.blockers);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: if let Some(count) = count {
                Effect::Seq(vec![
                    Effect::Note(Box::new(Effect::ChooseCounterRecipient {
                        what,
                        kind: CounterKind::PlusOne,
                        count,
                        optional: true,
                    })),
                    Effect::Apply {
                        what: ObjRef::Noted,
                        effects: vec![ContinuousEffect::AddKeywords(keywords)],
                        until_end_of_turn: true,
                    },
                ])
            } else {
                Effect::ChooseForKeywords { what, keywords }
            },
        })
    }
}

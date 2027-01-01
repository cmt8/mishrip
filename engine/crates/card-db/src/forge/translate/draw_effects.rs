//! Translate draw and discard sequences, including instructions that
//! use the amount drawn or what was discarded.

use super::{Chain, Rd, Record, Tx, positive_keyword_number, require_fields};
use card_model::{
    AltKindName, Amount, Body, CardDest, CardType, CardZone, Cmp, Condition, ContinuousEffect,
    Effect, HandShown, Mode, ObjRef, Picker, PlayerRef, Selector, TargetFilter, TargetGroup, Who,
};

impl<'a> Tx<'a> {
    /// CR 101.4. Both players choose before either card changes zones.
    /// Require the same player set, exactly one choice each and a draw
    /// based on the cards as they exist in graveyards.
    pub(super) fn discard_or_sacrifice_for_lands(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.trig.it_is_this
            || !self.trig.it.contains(&"TriggeredAttacker")
            || !self.trig.is_player("TriggeredDefendingPlayer")
            || self.optional_trigger
            || self.in_effect
            || self.in_delayed
            || self.granting != 0
        {
            return None;
        }
        let both = "TriggeredDefendingPlayer & You";
        let discard = first.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChooseCard"),
            ("Defined", both),
            ("Mandatory", "True"),
            ("Choices", "Card.inZoneHand,Permanent.CanBeSacrificedBy"),
            ("ChoiceZone", "Hand,Battlefield"),
            ("ControlledByPlayer", "Chooser"),
            ("SubAbility", discard),
        ];
        if let Some(title) = first.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(first, &fields)?;
        let discard = self.sub(discard)?;
        let sacrifice = discard.get("SubAbility")?;
        require_fields(
            discard,
            &[
                ("DB", "Discard"),
                ("Mode", "TgtChoose"),
                ("Defined", both),
                ("DiscardValid", "Card.ChosenCard"),
                ("SubAbility", sacrifice),
            ],
        )?;
        let sacrifice = self.sub(sacrifice)?;
        let draw = sacrifice.get("SubAbility")?;
        require_fields(
            sacrifice,
            &[
                ("DB", "SacrificeAll"),
                ("ValidCards", "Card.ChosenCardStrict"),
                ("SubAbility", draw),
            ],
        )?;
        let draw = self.sub(draw)?;
        let amount = draw.get("NumCards")?;
        let clear = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[("DB", "Draw"), ("NumCards", amount), ("SubAbility", clear)],
        )?;
        if self.svar(amount)? != "Count$ValidGraveyard Land.ChosenCard" {
            return None;
        }
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearChosenCard", "True")],
        )?;
        Some(Mode::discard_or_sacrifice_for_lands())
    }

    /// D-2477. Only the size of the final top group is needed.
    pub(super) fn surveil_for_kept(&mut self, first: &'a Record) -> Option<Mode> {
        let amount = first.get("Amount")?;
        let count = positive_keyword_number(amount)?;
        let draw = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Surveil"),
                ("Amount", amount),
                ("RememberKept", "True"),
                ("SubAbility", draw),
            ],
        )?;
        let draw = self.sub(draw)?;
        let kept = draw.get("NumCards")?;
        let loss = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[("DB", "Draw"), ("NumCards", kept), ("SubAbility", loss)],
        )?;
        if self.svar(kept)? != "Remembered$Amount" {
            return None;
        }
        let loss = self.sub(loss)?;
        let scaled = loss.get("LifeAmount")?;
        let end = loss.get("SubAbility")?;
        require_fields(
            loss,
            &[
                ("DB", "LoseLife"),
                ("LifeAmount", scaled),
                ("SubAbility", end),
            ],
        )?;
        let per = positive_keyword_number(
            self.svar(scaled)?
                .strip_prefix("SVar$")?
                .strip_prefix(kept)?
                .strip_prefix("/Times.")?,
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let kept = Amount::Outcome(card_model::Outcome::KeptOnTop);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::SurveilForResult {
                count,
                then: Box::new(Effect::Seq(vec![
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: kept.clone(),
                    },
                    Effect::LoseLife {
                        who: PlayerRef::You,
                        amount: Amount::Calc(Box::new(kept), card_model::Calc::Times(per)),
                    },
                ])),
            },
        })
    }

    /// CR 608.2h,k. The counter test uses the actual damage
    /// source at resolution, even if it stopped being a creature.
    pub(super) fn draw_or_counter_source(&mut self, first: &'a Record) -> Option<Mode> {
        let source = "TriggeredSourceLKICopy";
        if !matches!(self.trig.named(source), Some(super::Named::It)) {
            return None;
        }
        let present = first.get("ConditionPresent")?;
        let kind = present.strip_prefix("Creature.counters_GE1_")?;
        let next = first.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "Draw"),
            ("ConditionDefined", source),
            ("ConditionPresent", present),
            ("SubAbility", next),
        ];
        if first.get("NumCards").is_some() {
            fields.push(("NumCards", "1"));
        }
        require_fields(first, &fields)?;
        let absent = format!("Creature.counters_EQ0_{kind}");
        require_fields(
            self.sub(next)?,
            &[
                ("DB", "PutCounter"),
                ("Defined", source),
                ("ConditionDefined", source),
                ("ConditionPresent", &absent),
                ("CounterType", kind),
                ("CounterNum", "1"),
            ],
        )?;
        let kind = self.counter_kind(Some(kind))?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::IfElse {
                test: Condition::Compare {
                    amount: Amount::TriggeringMatches {
                        departed: false,
                        matches: vec![Selector {
                            counters: vec![card_model::CounterTest {
                                kind,
                                min: 1,
                                max: None,
                            }],
                            ..Selector::default()
                        }],
                    },
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
                then: Box::new(Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(1),
                }),
                otherwise: Box::new(Effect::PutCounters {
                    what: ObjRef::Triggering,
                    kind,
                    count: Amount::Fixed(1),
                }),
            },
        })
    }

    /// CR 121.6c. Measure the one revealed, unreplaced draw.
    pub(super) fn draw_remove_counters(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        let mut fields = vec![
            ("AB", "Draw"),
            ("Cost", first.get("Cost")?),
            ("NumCards", "1"),
            ("Reveal", "True"),
            ("RememberDrawn", "True"),
            ("SubAbility", next),
        ];
        for key in ["Planeswalker", "Ultimate"] {
            if first.get(key).is_some() {
                fields.push((key, "True"));
            }
        }
        require_fields(first, &fields)?;
        let remove = self.sub(next)?;
        let kind = remove.get("CounterType")?;
        let count = remove.get("CounterNum")?;
        let clear = remove.get("SubAbility")?;
        require_fields(
            remove,
            &[
                ("DB", "RemoveCounter"),
                ("Defined", "Self"),
                ("CounterType", kind),
                ("CounterNum", count),
                ("SubAbility", clear),
            ],
        )?;
        if self.svar(count)? != "Remembered$CardManaCost" {
            return None;
        }
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::RevealDrawRemoveCounters(self.counter_kind(Some(kind))?),
        })
    }

    /// D-2100. Both follow-ups read the one revealed card. They
    /// disappear together when a replacement substitutes a draw.
    pub(super) fn reveal_draw_for_attacker(&mut self, first: &'a Record) -> Option<Mode> {
        let boost = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Draw"),
                ("Reveal", "True"),
                ("RememberDrawn", "True"),
                ("SubAbility", boost),
            ],
        )?;
        let pump = self.sub(boost)?;
        let amount = pump.get("NumAtt")?;
        let loss = pump.get("SubAbility")?;
        require_fields(
            pump,
            &[
                ("DB", "Pump"),
                ("Defined", "TriggeredAttackerLKICopy"),
                ("NumAtt", amount),
                ("NumDef", amount),
                ("SubAbility", loss),
            ],
        )?;
        if self.svar(amount.strip_prefix('+')?) != Some("Remembered$CardManaCost") {
            return None;
        }
        let life = self.sub(loss)?;
        let clear = life.get("SubAbility")?;
        require_fields(
            life,
            &[
                ("DB", "LoseLife"),
                ("LifeAmount", amount.strip_prefix('+')?),
                ("Defined", "You"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::RevealDrawForAttacker,
        })
    }

    /// D-1173. Only an opponent who accepts the draw receives a
    /// rule. The player remembered by that rule is the controller
    /// of the original ability.
    pub(super) fn draw_with_restriction(&mut self, first: &'a Record) -> Option<Mode> {
        let name = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Draw"),
                ("Defined", "Player"),
                ("NumCards", "1"),
                ("OptionalDecider", "True"),
                ("RememberDrawn", "True"),
                ("SubAbility", name),
            ],
        )?;
        let effect = self.sub(name)?;
        let rule = effect.get("StaticAbilities")?;
        let clear = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("EffectOwner", "RememberedOwner.Opponent"),
                ("RememberObjects", "You"),
                ("StaticAbilities", rule),
                ("Duration", "UntilTheEndOfYourNextTurn"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "CantAttack"),
                ("ValidCard", "Creature.YouCtrl"),
                (
                    "Target",
                    "Player.IsRemembered,Permanent.RememberedPlayerCtrl",
                ),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let rule = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(card_model::draw_attack_restriction());
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::EachMayDrawWithRestriction { rule },
        })
    }

    /// CR 121.5, 508.5. Only this attacker can supply the defender.
    /// The fallback tests draws, independently of hand size changes.
    pub(super) fn draw_defender_difference(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.trig.it_is_this
            || !self.trig.it.contains(&"TriggeredAttacker")
            || !self.trig.is_player("TriggeredDefendingPlayer")
            || self.optional_trigger
            || self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.oracle_says(
                "if you didn't draw cards this way, you may put a creature card from your hand",
            )
        {
            return None;
        }
        let amount = first.get("NumCards")?;
        let follow = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Draw"),
                ("Defined", "You"),
                ("NumCards", amount),
                ("RememberDrawn", "AllReplaced"),
                ("SubAbility", follow),
            ],
        )?;
        let minus = self
            .svar(amount)?
            .strip_prefix("TriggeredDefendingPlayer$CardsInHand/Minus.")?;
        if self.svar(minus)? != "Count$ValidHand Card.YouOwn" {
            return None;
        }
        let choice = self.sub(follow)?;
        let clean = choice.get("SubAbility")?;
        require_fields(
            choice,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Hand"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Creature"),
                ("ChangeNum", "1"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "EQ0"),
                ("SubAbility", clean),
            ],
        )?;
        require_fields(
            self.sub(clean)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::MatchDefenderHandOrPutCreature,
        })
    }

    /// D-672. Each player decides independently. The gain is
    /// measured by actual draws, including redirection.
    pub(super) fn draw_and_gain(&mut self, first: &'a Record) -> Option<Mode> {
        let gain = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "Draw"),
                ("Cost", first.get("Cost")?),
                ("Defined", "Player"),
                ("OptionalDecider", "True"),
                ("RememberDrawn", "AllReplaced"),
                ("SubAbility", gain),
            ],
        )?;
        let reward = self.sub(gain)?;
        let cleanup = reward.get("SubAbility")?;
        let life = reward.get("LifeAmount")?;
        require_fields(
            reward,
            &[
                ("DB", "GainLife"),
                ("Defined", "RememberedController"),
                ("LifeAmount", life),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let life = life.parse::<u32>().ok().filter(|n| *n > 0)?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::EachMayDrawAndGain { life },
        })
    }

    /// D-1321. Count every actual draw and keep the two counter
    /// placements separate even if a replacement changes either amount.
    pub(super) fn draw_and_count_on_source(&mut self, first: &'a Record) -> Option<Mode> {
        let max = first.get("TargetMax")?;
        let initial = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Draw"),
                ("ValidTgts", "Opponent"),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("RememberDrawn", "AllReplaced"),
                ("SubAbility", initial),
            ],
        )?;
        if self.svar(max)? != "PlayerCountOpponents$Amount" {
            return None;
        }
        let add = self.sub(initial)?;
        let kind = add.get("CounterType")?;
        let rest = add.get("SubAbility")?;
        require_fields(
            add,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Self"),
                ("CounterType", kind),
                ("CounterNum", "1"),
                ("SubAbility", rest),
            ],
        )?;
        let bonus = self.sub(rest)?;
        let x = bonus.get("CounterNum")?;
        let clear = bonus.get("SubAbility")?;
        require_fields(
            bonus,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Self"),
                ("CounterType", kind),
                ("CounterNum", x),
                ("SubAbility", clear),
            ],
        )?;
        if self.svar(x)? != "Remembered$Amount" {
            return None;
        }
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mut chain = Chain::default();
        self.target_slots_of("Opponent", 0, 1, &mut chain, false, false)?;
        chain.groups[0].variable = Some(card_model::VariableTargets::AnyNumber);
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::DrawThenCountOnSource(self.counter_kind(Some(kind))?),
        })
    }

    /// CR 121.2, 614.6. This form counts actual draws instead of
    /// counting the number of distinct opponents who drew.
    pub(super) fn cards_drawn_by_opponents(&mut self, first: &'a Record) -> Option<Mode> {
        let name = first.get("SubAbility")?;
        let draw = self.sub(name)?;
        let clear = draw.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Draw"),
                ("Defined", "Opponent"),
                ("NumCards", "1"),
                ("RememberDrawn", "True"),
                ("SubAbility", name),
            ],
        )?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("Defined", "You"),
                ("NumCards", "Remembered$Amount"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::DrawForCardsDrawn,
        })
    }

    /// D-591. The next instruction counts opponents who drew,
    /// not the cards drawn or every opponent at the table.
    pub(super) fn drawing_opponents(&mut self, first: &'a Record) -> Option<Mode> {
        let opponents = Rd::new(first, "Draw");
        let draw = Rd::new(self.sub(opponents.get("SubAbility")?)?, "Draw");
        let cleanup = Rd::new(self.sub(draw.get("SubAbility")?)?, "Cleanup");
        if opponents.get("Defined") != Some("Opponent")
            || opponents.get("RememberDrawn") != Some("AllReplaced")
            || opponents.get("NumCards").unwrap_or("1") != "1"
            || draw.rec.head() != Some(("DB", "Draw"))
            || draw.get("Defined").unwrap_or("You") != "You"
            || self.svar(draw.get("NumCards")?)?
                != "PlayerCountOpponents$HasPropertyIsRememberedOrController"
            || cleanup.rec.head() != Some(("DB", "Cleanup"))
            || cleanup.get("ClearRemembered") != Some("True")
        {
            return None;
        }
        for rd in [opponents, draw, cleanup] {
            rd.finish(&mut self.blockers);
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::DrawForEachDrawingOpponent,
        })
    }

    // D-1864. Imprinted identifies the actual cards to return. The
    // independent LKI test asks what was exiled, including tokens.
    pub(super) fn return_and_draw_for_subtype(&mut self, first: &'a Record) -> Option<Mode> {
        let valid = first.get("ValidTgts")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("ValidTgts", valid),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("RememberLKI", "True"),
                ("Imprint", "True"),
                ("SubAbility", next),
            ],
        )?;
        let put = self.sub(next)?;
        let draw = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Imprinted"),
                ("Origin", "All"),
                ("Destination", "Battlefield"),
                ("SubAbility", draw),
            ],
        )?;
        let draw = self.sub(draw)?;
        let kind = draw.get("ConditionPresent")?;
        let clear = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", kind),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearImprinted", "True"),
            ],
        )?;
        Some(Mode {
            targets: vec![TargetFilter::Permanent(vec![
                self.permanent_selector(valid)?,
            ])],
            groups: Vec::new(),
            effect: Effect::return_and_draw_for_subtype(card_model::CreatureType::named(kind)?),
        })
    }

    /// D-2354. Both later instructions read the same actual discard count.
    pub(super) fn discard_hand_for_mana(&mut self, first: &'a Record) -> Option<Mode> {
        let mana = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Discard"),
                ("Mode", "Hand"),
                ("RememberDiscarded", "True"),
                ("SubAbility", mana),
            ],
        )?;
        let mana = self.sub(mana)?;
        let count = mana.get("Amount")?;
        let draw = mana.get("SubAbility")?;
        require_fields(
            mana,
            &[
                ("DB", "Mana"),
                ("Produced", "R"),
                ("Amount", count),
                ("SubAbility", draw),
            ],
        )?;
        if self.svar(count)? != "Remembered$Amount" {
            return None;
        }
        let draw = self.sub(draw)?;
        let end = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("NumCards", &format!("SVar${count}/Plus.1")),
                ("SubAbility", end),
            ],
        )?;
        let end = self.sub(end)?;
        let separator = end.get("SubAbility")?;
        require_fields(
            end,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("SubAbility", separator),
            ],
        )?;
        let separator = self.sub(separator)?;
        let vote = self.planeswalk_vote(separator)?;
        let n = Amount::Noted(Vec::new());
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::DiscardHand {
                    who: PlayerRef::You,
                    cards: Vec::new(),
                    reveal: false,
                })),
                Effect::AddMana {
                    who: PlayerRef::You,
                    mana: card_model::ManaType::Red,
                    amount: n.clone(),
                },
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Calc(Box::new(n), card_model::Calc::Plus(1)),
                },
                vote,
            ]),
        })
    }

    /// CR 101.4. Forge stores the public participants in notes on the
    /// source. Return the instruction which uses those participants.
    fn discard_participants(&mut self, first: &'a Record, root: &str) -> Option<&'a Record> {
        let choices = first.get("Choices")?;
        let redraw = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                (root, "GenericChoice"),
                ("Defined", "Player"),
                ("TempRemember", "Chooser"),
                ("ShowChoice", "ExceptSelf"),
                ("Choices", choices),
                ("SubAbility", redraw),
            ],
        )?;
        let (yes, no) = choices.split_once(',')?;
        require_fields(
            self.sub(yes)?,
            &[
                ("DB", "Pump"),
                ("Defined", "Remembered"),
                ("NoteCards", "Self"),
                ("NoteCardsFor", "Discard"),
            ],
        )?;
        require_fields(self.sub(no)?, &[("DB", "Pump")])?;
        self.sub(redraw)
    }

    /// D-2439. Draw for actual discards. The two independent effects
    /// each test the full group and run at most once, in printed order.
    pub(super) fn each_may_discard_to_draw(&mut self, first: &'a Record) -> Option<Mode> {
        let discard = self.discard_participants(first, "DB")?;
        let draw = discard.get("SubAbility")?;
        require_fields(
            discard,
            &[
                ("DB", "Discard"),
                ("Defined", "Player.NotedForDiscard"),
                ("Mode", "TgtChoose"),
                ("RememberDiscarded", "True"),
                ("SubAbility", draw),
            ],
        )?;
        let draw = self.sub(draw)?;
        let create = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("Defined", "RememberedOwner"),
                ("SubAbility", create),
            ],
        )?;
        let create = self.sub(create)?;
        let token = create.get("TokenScript")?;
        let ty = create.get("ConditionPresent")?;
        let kind = super::card_type(ty)?;
        let counters = create.get("SubAbility")?;
        require_fields(
            create,
            &[
                ("DB", "Token"),
                ("TokenScript", token),
                ("TokenOwner", "You"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", ty),
                ("SubAbility", counters),
            ],
        )?;
        let counters = self.sub(counters)?;
        let valid = counters.get("ValidCards")?;
        let counter = counters.get("CounterType")?;
        let count = counters.get("CounterNum")?;
        let clear = counters.get("SubAbility")?;
        require_fields(
            counters,
            &[
                ("DB", "PutCounterAll"),
                ("ValidCards", valid),
                ("CounterType", counter),
                ("CounterNum", count),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", &format!("Card.non{ty}")),
                ("SubAbility", clear),
            ],
        )?;
        let clear = self.sub(clear)?;
        let forget = clear.get("SubAbility")?;
        require_fields(
            clear,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("SubAbility", forget),
            ],
        )?;
        require_fields(
            self.sub(forget)?,
            &[
                ("DB", "Pump"),
                ("Defined", "Player"),
                ("ClearNotedCardsFor", "Discard"),
            ],
        )?;
        let what = self.permanent_selector(valid)?;
        if token.is_empty() || token.contains(',') || what.controller != Who::You
            || what.chosen.is_some() || what.noted.is_some()
            || !self.oracle_says("each player may discard a card. each player who discarded a card this way draws a card.")
        { return None; }
        self.ordinary_token(token);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::EachMayDiscardToDraw {
                kind,
                on_match: Box::new(Effect::CreateToken {
                    token: token.to_string(),
                    count: Amount::Fixed(1),
                    who: PlayerRef::You,
                }),
                on_other: Box::new(Effect::PutCountersAll {
                    controller: None,
                    by_target: false,
                    what,
                    kind: self.counter_kind(Some(counter))?,
                    count: Amount::Fixed(positive_keyword_number(count)?),
                }),
            },
        })
    }

    /// D-2353. Forge records public participants first, then repeats
    /// a discard and draw pair. CR 101.4 groups all discards together.
    pub(super) fn commander_redraw(&mut self, first: &'a Record) -> Option<Mode> {
        let group = self.discard_participants(first, "SP")?;
        let discard = group.get("RepeatSubAbility")?;
        let clear = group.get("SubAbility")?;
        require_fields(
            group,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Player.NotedForDiscard"),
                ("RepeatSubAbility", discard),
                ("SubAbility", clear),
            ],
        )?;
        let discard = self.sub(discard)?;
        let draw = discard.get("SubAbility")?;
        require_fields(
            discard,
            &[
                ("DB", "Discard"),
                ("Mode", "Hand"),
                ("Defined", "Player.IsRemembered"),
                ("SubAbility", draw),
            ],
        )?;
        let draw = self.sub(draw)?;
        let count = draw.get("NumCards")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("Defined", "Player.IsRemembered"),
                ("NumCards", count),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[
                ("DB", "Pump"),
                ("Defined", "Player"),
                ("ClearNotedCardsFor", "Discard"),
            ],
        )?;
        if self.svar(count)?
            != "Count$ValidBattlefield,Command Card.IsCommander+RememberedPlayerOwn$GreatestCardManaCost"
        {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::EachMayRedrawByCommanderValue,
        })
    }

    /// D-663. The following draw refers to the participants,
    /// even when a chosen hand was empty.
    pub(super) fn optional_hand_redraw(&mut self, first: &'a Record, root: &str) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                (root, "Discard"),
                ("Defined", "Player"),
                ("Mode", "Hand"),
                ("Optional", "True"),
                ("RememberDiscardingPlayers", "True"),
                ("SubAbility", next),
            ],
        )?;
        let draw = self.sub(next)?;
        let count = draw.get("NumCards")?;
        let end = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("Defined", "Remembered"),
                ("NumCards", count),
                ("SubAbility", end),
            ],
        )?;
        let draws = count.parse::<u32>().ok().filter(|n| *n > 0)?;
        let tail = self.sub(end)?;
        let (effect, cleanup) = if root == "SP" && tail.head() == Some(("DB", "DamageAll")) {
            // D-1239. The same players, narrowed to opponents.
            let amount = tail.get("NumDmg")?;
            let finish = tail.get("SubAbility")?;
            require_fields(
                tail,
                &[
                    ("DB", "DamageAll"),
                    ("ValidPlayers", "Opponent.IsRemembered"),
                    ("NumDmg", amount),
                    ("SubAbility", finish),
                ],
            )?;
            let damage = amount.parse::<u32>().ok().filter(|n| *n > 0)?;
            (
                Effect::EachMayRedrawAndDamage { draws, damage },
                self.sub(finish)?,
            )
        } else {
            (Effect::EachMayRedraw { draws }, tail)
        };
        require_fields(cleanup, &[("DB", "Cleanup"), ("ClearRemembered", "True")])?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        })
    }

    /// D-633. Keep the entire hand move and the redraw together, with
    /// one player and one remembered count for both instructions.
    pub(super) fn bottom_hand_draw(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        let draw = self.sub(next)?;
        let count = draw.get("NumCards")?;
        let clear = draw.get("SubAbility")?;
        if self.svar(count)? != "Remembered$Amount" {
            return None;
        }
        let mut moves = vec![
            ("DB", "ChangeZoneAll"),
            ("Origin", "Hand"),
            ("Destination", "Library"),
            ("LibraryPosition", "-1"),
            ("RememberChanged", "True"),
            ("SubAbility", next),
        ];
        let mut draws = vec![("DB", "Draw"), ("NumCards", count), ("SubAbility", clear)];
        let who = match first.get("Defined") {
            Some("TriggeredPlayer") => {
                moves.extend([
                    ("Defined", "TriggeredPlayer"),
                    ("DefinedPlayer", "TriggeredPlayer"),
                    ("ForgetOtherRemembered", "True"),
                ]);
                draws.push(("Defined", "TriggeredPlayer"));
                self.named_player("TriggeredPlayer", &Chain::default(), true)?
            }
            None => {
                moves.push(("ChangeType", "Card.YouOwn"));
                PlayerRef::You
            }
            _ => return None,
        };
        require_fields(first, &moves)?;
        require_fields(draw, &draws)?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::MoveAll {
                    stat: None,
                    from: CardZone::Hand,
                    whose: who,
                    cards: Vec::new(),
                    to: CardDest::LibraryBottom,
                    shuffle: false,
                    random_bottom: false,
                    controller: None,
                })),
                Effect::Draw {
                    who,
                    amount: Amount::Noted(Vec::new()),
                },
            ]),
        })
    }

    /// D-1854. The first record only remembers a set. Removing
    /// abilities and destroying those permanents are separate steps.
    pub(super) fn strip_then_destroy(&mut self, first: &'a Record) -> Option<Mode> {
        let valid = first.get("ValidCards")?;
        let strip = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "PumpAll"),
                ("ValidCards", valid),
                ("RememberPumped", "True"),
                ("SubAbility", strip),
            ],
        )?;
        let strip = self.sub(strip)?;
        let destroy = strip.get("SubAbility")?;
        require_fields(
            strip,
            &[
                ("DB", "AnimateAll"),
                ("ValidCards", "Card.IsRemembered"),
                ("RemoveAllAbilities", "True"),
                ("SubAbility", destroy),
            ],
        )?;
        let destroy = self.sub(destroy)?;
        let clear = destroy.get("SubAbility")?;
        require_fields(
            destroy,
            &[
                ("DB", "DestroyAll"),
                ("ValidCards", "Card.IsRemembered"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mut affected = Selector {
            types: vec![CardType::Creature],
            ..Selector::default()
        };
        match valid.strip_prefix("Creature.cmcLE")? {
            "X" if self.has_x_cost && self.svar("X")? == "Count$xPaid" => {
                affected.mana_value_at_most = Some(Box::new(Amount::X));
            }
            amount => affected.mana_value_max = Some(amount.parse().ok()?),
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::ApplyAll {
                    affected,
                    effects: vec![ContinuousEffect::LoseAllAbilities],
                    until_end_of_turn: true,
                })),
                Effect::DestroyAll(Selector {
                    noted: Some(true),
                    ..Selector::default()
                }),
            ]),
        })
    }

    // D-1295. Forget the original characteristics. The check is
    // about the returned permanent as it exists on the battlefield.
    pub(super) fn return_type_draw(&mut self, first: &'a Record) -> Option<Mode> {
        let back = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("ValidTgts", "Creature.YouCtrl"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("RememberTargets", "True"),
                ("SubAbility", back),
            ],
        )?;
        let r = self.sub(back)?;
        let follow = r.get("SubAbility")?;
        require_fields(
            r,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("RememberChanged", "True"),
                ("ForgetOtherRemembered", "True"),
                ("SubAbility", follow),
            ],
        )?;
        let draw = self.sub(follow)?;
        let kinds = draw.get("ConditionPresent")?;
        let cleanup = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("Defined", "You"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", kinds),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mut subtypes = Vec::new();
        for name in kinds.split(',') {
            let kind = card_model::CreatureType::named(name)?.name().to_string();
            if subtypes.contains(&kind) {
                return None;
            }
            subtypes.push(kind);
        }
        let returned = Selector {
            noted: Some(true),
            subtypes,
            ..Selector::default()
        };
        Some(Mode {
            targets: vec![TargetFilter::Permanent(vec![Selector {
                types: vec![CardType::Creature],
                controller: Who::You,
                ..Selector::default()
            }])],
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::Exile {
                    what: ObjRef::Target(0),
                })),
                Effect::PutInto {
                    what: ObjRef::Noted,
                    to: CardDest::Battlefield { tapped: false },
                    controller: None,
                    shuffle: false,
                    counters: Vec::new(),
                    transformed: false,
                    below: 0,
                    entering: Vec::new(),
                },
                Effect::If {
                    test: Condition::Compare {
                        amount: Amount::Count(returned),
                        cmp: Cmp::AtLeast,
                        n: 1,
                    },
                    then: Box::new(Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(1),
                    }),
                },
            ]),
        })
    }

    /// CR 118.12, 508.5. The defending player chooses, but the
    /// attack trigger's controller draws. Replacing the draw does
    /// not cancel the remaining instructions.
    pub(super) fn defender_draw_payment(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.trig.it_is_this
            || !self.trig.it.contains(&"TriggeredAttacker")
            || !self.trig.is_player("TriggeredDefendingPlayer")
        {
            return None;
        }
        let cost = first.get("UnlessCost")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Untap"),
                ("Defined", "Self"),
                ("UnlessCost", cost),
                ("UnlessPayer", "DefendingPlayer"),
                ("UnlessSwitched", "True"),
                ("UnlessResolveSubs", "WhenPaid"),
                ("SubAbility", next),
            ],
        )?;
        let count = positive_keyword_number(
            cost.strip_prefix("Draw<")?
                .strip_suffix("/Player.Activator>")?,
        )?;
        require_fields(
            self.sub(next)?,
            &[("DB", "RemoveFromCombat"), ("Defined", "Self")],
        )?;
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::PlayerMay {
                who: PlayerRef::DefendingPlayer,
                effect: Box::new(Effect::Seq(vec![
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(count),
                    },
                    Effect::Untap { what: ObjRef::This },
                    Effect::RemoveFromCombat { what: ObjRef::This },
                ])),
            },
        })
    }

    /// CR 118.12. Offer the draw for the target before the
    /// controller's draw. A replacement still pays this cost.
    pub(super) fn offer_target_draw(&mut self, first: &'a Record) -> Option<Mode> {
        let n = first.get("NumCards")?;
        let cost = first.get("UnlessCost")?;
        require_fields(
            first,
            &[
                ("DB", "Draw"),
                ("Defined", "You"),
                ("ValidTgts", "Opponent"),
                ("NumCards", n),
                ("UnlessCost", cost),
                ("UnlessPayer", "You"),
                ("UnlessSwitched", "True"),
            ],
        )?;
        let price = cost
            .strip_prefix("Draw<")?
            .strip_suffix("/Player.targetedBy>")?;
        Some(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: vec![],
            effect: Effect::May(Box::new(Effect::Seq(vec![
                Effect::Draw {
                    who: PlayerRef::Target(0),
                    amount: Amount::Fixed(positive_keyword_number(price)?),
                },
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(positive_keyword_number(n)?),
                },
            ]))),
        })
    }

    /// D-1529. One simultaneous discard, ordered draws for the
    /// surviving targets, and one instruction outside the group.
    pub(super) fn targeted_wheel(&mut self, first: &'a Record) -> Option<Mode> {
        let bound = first.get("TargetMax")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Discard"),
                ("ValidTgts", "Opponent"),
                ("TargetMin", "0"),
                ("TargetMax", bound),
                ("Mode", "Hand"),
                ("SubAbility", next),
            ],
        )?;
        if self.svar(bound)? != "PlayerCountPlayers$Amount" {
            return None;
        }
        let draws = self.sub(next)?;
        let count = draws.get("NumCards")?;
        let last = draws.get("SubAbility")?;
        require_fields(
            draws,
            &[
                ("DB", "Draw"),
                ("Defined", "Targeted"),
                ("NumCards", count),
                ("SubAbility", last),
            ],
        )?;
        let n = count.parse::<u32>().ok().filter(|n| *n > 0)?;
        require_fields(self.sub(last)?, &[("DB", "Draw")])?;
        Some(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: vec![TargetGroup {
                first: 0,
                min: 0,
                count: 1,
                pair: None,
                one_graveyard: false,
                division: None,
                variable: Some(card_model::VariableTargets::AnyNumber),
            }],
            effect: Effect::Seq(vec![
                Effect::DiscardHand {
                    who: PlayerRef::TargetedPlayers,
                    cards: vec![],
                    reveal: false,
                },
                Effect::EachTarget(Box::new(Effect::Draw {
                    who: PlayerRef::Target(0),
                    amount: Amount::Fixed(n),
                })),
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(1),
                },
            ]),
        })
    }

    // D-1541. Forge puts this optional discard on the immediate
    // trigger. Choose and discard now, then queue a separate ability.
    pub(super) fn draw_discard_for_damage(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[("SP", "Draw"), ("NumCards", "2"), ("SubAbility", next)],
        )?;
        let pay = self.sub(next)?;
        let exec = pay.get("Execute")?;
        let clear = pay.get("SubAbility")?;
        require_fields(
            pay,
            &[
                ("DB", "ImmediateTrigger"),
                ("UnlessCost", "Discard<2/Card>"),
                ("UnlessPayer", "You"),
                ("RememberDiscarded", "True"),
                ("RememberObjects", "Remembered"),
                ("SubAbility", clear),
                ("UnlessSwitched", "True"),
                ("Execute", exec),
            ],
        )?;
        let damage = self.sub(exec)?;
        let n = damage.get("NumDmg")?;
        require_fields(
            damage,
            &[
                ("DB", "DamageAll"),
                ("ValidCards", "Creature"),
                ("NumDmg", n),
            ],
        )?;
        if self.svar(n)? != "TriggerRemembered$GreatestCardManaCost" {
            return None;
        }
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let each = self.permanent_selector("Creature")?;
        let trigger = self.reflexive_action(
            Mode {
                targets: vec![],
                groups: vec![],
                effect: Effect::DamageEach {
                    each,
                    amount: Amount::TriggeringAmount,
                },
            },
            Some(Amount::GreatestManaValueDiscarded),
        );
        let discard = Effect::Discard {
            who: PlayerRef::You,
            amount: Amount::Fixed(2),
            cards: vec![],
            by: Picker::Owner,
            shown: HandShown::No,
            unless: vec![],
        };
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::Seq(vec![
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(2),
                },
                // "When you do" observes the chosen discard. It is not
                // an "if you do" resolution cost (CR 118.12, 603.12).
                Effect::May(Box::new(Effect::Seq(vec![
                    Effect::Note(Box::new(discard)),
                    trigger,
                ]))),
            ]),
        })
    }

    /// D-696. Each round is its own simultaneous discard, followed by a
    /// loss for that round's nonpayers. Bound expansion of input scripts.
    pub(super) fn repeat_opponent_discard(&mut self, first: &'a Record) -> Option<Mode> {
        let repeat = first.get("RepeatSubAbility")?;
        let count = first.get("MaxRepeat")?;
        require_fields(
            first,
            &[
                ("AB", "Repeat"),
                ("Cost", first.get("Cost")?),
                ("Planeswalker", "True"),
                ("Ultimate", "True"),
                ("RepeatSubAbility", repeat),
                ("MaxRepeat", count),
            ],
        )?;
        let count = count
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=16).contains(n))?;
        let discard = self.sub(repeat)?;
        let loss = discard.get("SubAbility")?;
        require_fields(
            discard,
            &[
                ("DB", "Discard"),
                ("Defined", "Player.Opponent"),
                ("Mode", "TgtChoose"),
                ("Optional", "True"),
                ("RememberDiscardingPlayers", "True"),
                ("SubAbility", loss),
            ],
        )?;
        let loss = self.sub(loss)?;
        let amount = loss.get("LifeAmount")?;
        let end = loss.get("SubAbility")?;
        require_fields(
            loss,
            &[
                ("DB", "LoseLife"),
                ("Defined", "Opponent.!IsRemembered"),
                ("LifeAmount", amount),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearChosenCard", "True"),
            ],
        )?;
        let life = amount.parse::<u32>().ok().filter(|&n| n > 0)?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::OpponentsDiscardOrLose { cards: 1, life };
                count
            ]),
        })
    }

    /// D-860. Pump carries a target for the common instruction.
    /// The alternative branch inserts a choice and a draw before it.
    pub(super) fn alternative_draw(&mut self, first: &'a Record) -> Option<Mode> {
        let target = Rd::new(first, "Pump");
        let branch = Rd::new(self.sub(target.get("SubAbility")?)?, "Branch");
        let choice = Rd::new(self.sub(branch.get("TrueSubAbility")?)?, "ChoosePlayer");
        let draw = Rd::new(self.sub(choice.get("SubAbility")?)?, "Draw");
        let common = branch.get("FalseSubAbility")?;
        if self
            .face
            .statics
            .iter()
            .filter(|s| s.get("Mode") == Some("AlternativeCost"))
            .count()
            != 1
            || self.svar(branch.get("BranchConditionSVar")?)? != "Count$AltCost.1.0"
            || !matches!(
                branch.get("BranchConditionSVarCompare"),
                None | Some("GE1" | "EQ1")
            )
            || choice.rec.head() != Some(("DB", "ChoosePlayer"))
            || !matches!(choice.get("Defined"), None | Some("You"))
            || choice.get("Choices") != Some("Player.Opponent")
            || draw.rec.head() != Some(("DB", "Draw"))
            || draw.get("Defined") != Some("ChosenPlayer")
            || draw.get("SubAbility") != Some(common)
        {
            return None;
        }
        choice.get("ChoiceTitle");
        let mut chain = Chain::default();
        let slot = self.target(&target, &mut chain, false)?;
        if !matches!(
            chain.targets.as_slice(),
            [TargetFilter::Creature | TargetFilter::Permanent(_)]
        ) || !chain.groups.is_empty()
        {
            return None;
        }
        require_fields(
            self.sub(common)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Targeted"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
            ],
        )?;
        let n = draw
            .get("NumCards")
            .unwrap_or("1")
            .parse::<u32>()
            .ok()
            .filter(|n| *n > 0)?;
        for rd in [target, branch, choice, draw] {
            rd.finish(&mut self.blockers);
        }
        Some(Mode {
            targets: chain.targets,
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::If {
                    test: Condition::CastFor(AltKindName::Rather),
                    then: Box::new(Effect::ChooseOpponent(card_model::OpponentAction::Draw(n))),
                },
                Effect::Exile {
                    what: ObjRef::Target(slot),
                },
            ]),
        })
    }

    /// D-804. CR 118.12. The loop's memory lasts for one
    /// placement. Choosing the land is the optional payment.
    pub(super) fn repeat_land_draw(&mut self, first: &'a Record) -> Option<Body> {
        let reset = first.get("RepeatSubAbility")?;
        let clear = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Repeat"),
                ("RepeatSubAbility", reset),
                ("RepeatDefined", "Remembered"),
                ("RepeatPresent", "Card"),
                ("RepeatSVarCompare", "EQ1"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let start = self.sub(reset)?;
        let place = start.get("SubAbility")?;
        require_fields(
            start,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("SubAbility", place),
            ],
        )?;
        let land = self.sub(place)?;
        let draw = land.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChangeZone"),
            ("Origin", "Hand"),
            ("Destination", "Battlefield"),
            ("ChangeType", "Land.YouOwn"),
            ("RememberChanged", "True"),
            ("ForgetOtherRemembered", "True"),
            ("SubAbility", draw),
        ];
        let tapped = land.get("Tapped").is_some();
        if tapped {
            fields.push(("Tapped", "True"));
        }
        require_fields(land, &fields)?;
        let reward = self.sub(draw)?;
        let count = reward.get("NumCards")?;
        require_fields(
            reward,
            &[
                ("DB", "Draw"),
                ("Defined", "You"),
                ("NumCards", count),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
            ],
        )?;
        let draws = count.parse::<u8>().ok().filter(|&n| n > 0)?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::RepeatLandDraw { tapped, draws },
        }))
    }
}

//! CR 608.2c. Dispatch one instruction after binding choices and applying
//! the frame's substitutions. A handler can enqueue work or propose events.
//! Only the work loop processes the returned batch or requests a decision.

use super::*;

impl ResolveFrame {
    /// One instruction. Returns the events it would cause (empty if none or done directly).
    pub(super) fn eval(
        &mut self,
        st: &mut GameState,
        k: usize,
        mut effect: Effect,
    ) -> Vec<Proposed> {
        // "Of the chosen type": this resolution's choice, or its source's (CR 607.2d) — as
        // each instruction is carried out (instructions that only hold others hand them on
        // to be carried out later, after a "choose" before them).
        let holds_others = matches!(
            effect,
            Effect::Seq(_)
                | Effect::ReturnOneDealer(_)
                | Effect::PayTargetEnergy(_)
                | Effect::May(_)
                | Effect::PlayerMay { .. }
                | Effect::EachMayDiscardToDraw { .. }
                | Effect::IfDone { .. }
                | Effect::SurveilForResult { .. }
                | Effect::RemoveForResult { .. }
                | Effect::Clash { .. }
                | Effect::RemoveAllButForResult { .. }
                | Effect::RemoveAmongForResult { .. }
                | Effect::RemoveChosenForResult { .. }
        );
        if !holds_others && !self.chosen.is_empty() && effect.refers_to_chosen() {
            let chosen = self.chosen.clone();
            effect.selectors_mut(&mut |s| {
                if let alloc::borrow::Cow::Owned(b) = crate::chosen::bind(s, &chosen) {
                    *s = b;
                }
            });
        }
        // CR 729.1. Change only radiation's own life instruction.
        // Check at resolution, after milling. Counter removal still
        // uses the number of nonland cards, independent of actual gain.
        // A sourceless trigger has no per-object ability tally.
        // Its reserved definition survives onto the frame.
        if self.card == card_model::CardDefId::RADIATION
            && let Effect::LoseLife { who, ref amount } = effect
            && let Some(player) = self.player(st, k, who)
            && crate::players::radiation_gain(st, player)
        {
            effect = Effect::GainLife {
                who,
                amount: amount.clone(),
            };
        }
        let while_controlled = matches!(effect, Effect::SourceControlLasting { .. });
        match effect {
            Effect::ChooseColorEvasion {
                toxic,
                restrictions,
            } => {
                self.work.push(Work::ColorEvasion {
                    k,
                    toxic,
                    restrictions,
                });
                self.work.push(Work::Choose {
                    what: card_model::ChoiceOf::Color,
                });
                Vec::new()
            }
            Effect::ReturnChosenTypes => {
                self.work.push(Work::ReturnChosenTypes {
                    pending: st.apnap_order().into_iter().rev().collect(),
                    types: Vec::new(),
                });
                Vec::new()
            }
            Effect::Choose(what) => {
                self.work.push(Work::Choose { what });
                Vec::new()
            }
            Effect::Seq(v) => self.eval_seq(st, k, v),
            Effect::Extort => self.eval_extort(k),
            Effect::AllowNextAdapt => {
                if let Some(Target::Object(object)) = self.target_at(st, k, 0) {
                    execute(
                        st,
                        GameAction::SetNextAdapt {
                            object,
                            active: true,
                        },
                    );
                }
                Vec::new()
            }
            Effect::Adapt(count) => self.eval_adapt(st, k, count),
            Effect::Saddle => {
                if let Some(object) = self.obj(st, k, ObjRef::This) {
                    execute(st, GameAction::Saddle { object });
                }
                Vec::new()
            }
            Effect::GainControlOfCastTargets => self.eval_apply(
                st,
                k,
                ObjRef::Noted,
                vec![ContinuousEffect::GainControl],
                false,
            ),
            Effect::Renown(count) => {
                if !st.zones.battlefield.contains(&self.source) || st.object(self.source).renowned {
                    return Vec::new();
                }
                // CR 702.112a. Even when placement is replaced or
                // prohibited, the permanent still becomes renowned.
                self.work.push(Work::BecomeRenowned);
                vec![Proposed::PutCounters {
                    object: self.source,
                    count,
                    kind: card_model::CounterKind::PlusOne,
                    by: Some(self.controller),
                    from_effect: true,
                }]
            }
            Effect::Monstrosity(n) => self.eval_monstrosity(st, k, n),
            Effect::SolveCase => {
                execute(
                    st,
                    GameAction::SolveCase {
                        object: self.source,
                    },
                );
                Vec::new()
            }
            Effect::SetClassLevel(level) => {
                execute(
                    st,
                    GameAction::SetClassLevel {
                        object: self.source,
                        level,
                    },
                );
                Vec::new()
            }
            Effect::Station { .. } => {
                // CR 702.184a, 608.2h. Check power as the ability
                // resolves, even if the creature is now untapped.
                let power = self.subject_chars(st).and_then(|c| c.power).unwrap_or(0);
                if power <= 0 {
                    return Vec::new();
                }
                self.eval(
                    st,
                    k,
                    Effect::PutCounters {
                        what: ObjRef::This,
                        kind: card_model::CounterKind::CHARGE,
                        count: Amount::Fixed(power as u32),
                    },
                )
            }
            Effect::Divide { first } => self.eval_divide(st, k, first),
            Effect::EachTarget(inner) => self.eval_each_target(st, k, inner),
            // One event: what each instruction would do, all at once.
            Effect::Together(v) => self.eval_together(st, k, v),
            Effect::MeasureExcess { damage, only } => {
                self.work.push(Work::MeasureExcess { k, damage, only });
                Vec::new()
            }
            Effect::DamageOpponentsAndGain(amount) => {
                self.work.push(Work::DamageOpponentsAndGain { amount });
                Vec::new()
            }
            Effect::OpponentsChoose(choices) => {
                self.work.push(Work::OpponentsChoose {
                    k,
                    choices,
                    answers: Vec::new(),
                });
                Vec::new()
            }
            Effect::AttackRolls { sides, rule } => {
                let players = self.players_apnap(st, k, PlayerRef::Each);
                self.work.push(Work::AttackRolls {
                    k,
                    rule,
                    sides,
                    players,
                    results: Vec::new(),
                });
                Vec::new()
            }
            Effect::EachMayDiscardToDraw { .. } => {
                self.work.push(Work::OfferDiscardForDraw {
                    k,
                    next: 0,
                    chosen: Vec::new(),
                    effect: Box::new(effect),
                });
                Vec::new()
            }
            Effect::EachMayRedrawByCommanderValue => {
                self.work.push(Work::OfferCommanderRedraw {
                    players: Vec::new(),
                    next: 0,
                });
                Vec::new()
            }
            Effect::EachMayDrawWithRestriction { rule } => {
                self.work.push(Work::OfferRedraw {
                    players: Vec::new(),
                    next: 0,
                    draws: 1,
                    life: None,
                    exclude: None,
                    restriction: Some(rule),
                    damage: None,
                });
                Vec::new()
            }
            Effect::EachMayDrawExceptCaster => {
                if let Some(caster) = self.facts.player {
                    self.work.push(Work::OfferRedraw {
                        players: Vec::new(),
                        next: 0,
                        draws: 1,
                        life: None,
                        exclude: Some(caster),
                        restriction: None,
                        damage: None,
                    });
                }
                Vec::new()
            }
            Effect::EachMayDrawAndGain { life } => {
                self.work.push(Work::OfferRedraw {
                    players: Vec::new(),
                    next: 0,
                    draws: 1,
                    life: Some(life),
                    exclude: None,
                    restriction: None,
                    damage: None,
                });
                Vec::new()
            }
            Effect::EachMayRedraw { draws } | Effect::EachMayRedrawAndDamage { draws, .. } => {
                let damage = match effect {
                    Effect::EachMayRedrawAndDamage { damage, .. } => Some(damage),
                    _ => None,
                };
                self.work.push(Work::OfferRedraw {
                    players: Vec::new(),
                    next: 0,
                    draws,
                    life: None,
                    exclude: None,
                    restriction: None,
                    damage,
                });
                Vec::new()
            }
            Effect::MayReturnSharingPermanentType => {
                self.work.push(Work::MayReturnSharingPermanentType);
                Vec::new()
            }
            Effect::FriendOrFoe(rule) => {
                self.work.push(Work::ChooseFriends(rule));
                Vec::new()
            }
            Effect::ChooseSweepNumber { min, max, action } => {
                self.work.push(Work::ChooseSweepNumber {
                    k,
                    min,
                    max,
                    action,
                });
                Vec::new()
            }
            Effect::SecretNumbers { draws } => {
                self.work.push(Work::SecretNumbers {
                    choices: Vec::new(),
                    draws,
                });
                Vec::new()
            }
            Effect::TokenFights { token } => {
                let rivals: Vec<_> = st
                    .zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|&id| {
                        let c = chars(st, id);
                        c.controller != self.controller && c.is(CardType::Creature)
                    })
                    .collect();
                if rivals.is_empty() {
                    return Vec::new();
                }
                let count = Amount::Fixed(rivals.len() as u32);
                self.work.push(Work::FightCreatedTokens {
                    rivals,
                    tokens_from: st.next_card_instance,
                });
                self.create_tokens(st, k, token, count, PlayerRef::You, (false, false))
            }
            Effect::GainCastActivations => self.gain_activations(st, self.subject_lki.as_ref()),
            Effect::GainTargetActivations => {
                let donor = self.obj(st, k, ObjRef::Target(0)).map(|id| chars(st, id));
                self.gain_activations(st, donor.as_ref())
            }
            Effect::SacrificeUnlessEnergy => self.eval_sacrifice_unless_energy(st, k),
            Effect::ExchangeForEnergy { grant } | Effect::ReturnForEnergy { grant } => {
                if matches!(effect, Effect::ReturnForEnergy { .. }) {
                    self.work.push(Work::PayForReturn { k });
                } else {
                    if !self.exchange_control(st, k, ObjRef::This, ObjRef::Target(0)) {
                        return Vec::new();
                    }
                    self.work.push(Work::PayForExchanged { k });
                }
                self.eval(
                    st,
                    k,
                    Effect::PlayerCounters {
                        who: PlayerRef::You,
                        kind: card_model::CounterKind::ENERGY,
                        count: Amount::Fixed(grant),
                    },
                )
            }
            Effect::SacrificeTargetOrDamage { amount } => {
                if let Some(object) = self.obj(st, k, ObjRef::Target(0)) {
                    self.work
                        .push(Work::SacrificeTargetOrDamage { object, amount });
                }
                Vec::new()
            }
            Effect::ExchangeOrSacrifice => {
                if self.exchange_control(st, k, ObjRef::This, ObjRef::Target(0)) {
                    Vec::new()
                } else {
                    self.eval(st, k, Effect::SacrificeThis)
                }
            }
            Effect::ExchangeControl { first, second } => {
                self.exchange_control(st, k, first, second);
                Vec::new()
            }
            Effect::Fight { first, second } => {
                // CR 701.14a–d (2026-11-06): one batch, using both creatures'
                // powers and abilities before either has dealt any damage.
                let (Some(a), Some(b)) = (self.fighter(st, k, first), self.fighter(st, k, second))
                else {
                    return Vec::new();
                };
                crate::triggers::detect_fights(st, &[a.chars.controller, b.chars.controller]);
                Self::fight_damage(st, a, b)
            }
            Effect::DealDamage {
                to: TargetRef::Target(j),
                amount,
                by: by @ (DamageBy::TramplingTarget(_) | DamageBy::ThisWithExcess),
            } => self.eval_excess_damage(st, k, j, amount, by),
            Effect::DealDamage { to, amount, by } => self.eval_deal_damage(st, k, to, amount, by),
            Effect::DivideXEvenly => {
                // CR 608.2b. No division at announcement. Use only
                // targets still legal, including for the denominator.
                let targets: Vec<_> = (0..self.targets[k].len())
                    .filter_map(|i| {
                        Some(match self.target_at(st, k, i)? {
                            Target::Player(p) => DamageTarget::Player(p),
                            Target::Object(o) => DamageTarget::Object(o),
                        })
                    })
                    .collect();
                let share = self.x.checked_div(targets.len() as u32).unwrap_or(0);
                if share == 0 {
                    return Vec::new();
                }
                targets
                    .into_iter()
                    .map(|to| self.damage(st, to, share))
                    .collect()
            }
            Effect::DamageEachPlayer { amount } => {
                let amount = self.amount(st, k, &amount);
                st.apnap_order()
                    .into_iter()
                    .map(|p| self.damage(st, DamageTarget::Player(p), amount))
                    .collect()
            }
            Effect::BecomeMonarch { who } => self
                .players(st, k, who)
                .into_iter()
                .map(|player| Proposed::BecomeMonarch { player })
                .collect(),
            Effect::ChooseLinkedCreatureForX => {
                self.work.push(Work::ChooseLinkedCreatureForX);
                Vec::new()
            }
            Effect::ChooseLinkedCard => {
                self.work.push(Work::ChooseLinkedCard);
                Vec::new()
            }
            Effect::ChooseMarkedExile(kind) => {
                self.work.push(Work::ChooseMarkedExile(kind));
                Vec::new()
            }
            Effect::ReturnDestroyedTargets => {
                let cards = self.take_destroyed_cards(st, false);
                self.return_targets(cards, Some(self.controller), &[], None, false);
                Vec::new()
            }
            Effect::ReturnAllWithChanges {
                all_graveyards,
                entering,
                counters,
            } => self.eval_return_all_with_changes(st, k, all_graveyards, entering, counters),
            Effect::ReturnDestroyedCreatures {
                choose_one,
                entering,
            } => {
                let cards = self.take_destroyed_cards(st, true);
                if choose_one {
                    self.work.push(Work::ChooseEntry {
                        cards,
                        tapped: false,
                        up_to: None,
                        counters: None,
                        entering,
                    });
                } else {
                    self.return_targets(cards, Some(self.controller), &entering, None, false);
                }
                Vec::new()
            }
            Effect::PutMilledPermanent(filters) => {
                self.offer_milled_entry(st, &filters, None, false);
                Vec::new()
            }
            Effect::PutMilledPermanents { cards, up_to } => {
                self.offer_milled_entry(st, &cards, Some(usize::from(up_to)), false);
                Vec::new()
            }
            Effect::PutAnyMilledTapped(cards) => {
                self.offer_milled_entry(st, &cards, Some(self.noted.len()), true);
                Vec::new()
            }
            Effect::RecoverAllMilled(cards) => {
                let cards = self.fix_mana_values(st, k, cards);
                self.findable_noted(st)
                    .into_iter()
                    .filter(|&id| self.fits(st, id, &cards))
                    .map(|id| Proposed::moving(id, Zone::Hand, MoveCause::Rule))
                    .collect()
            }
            Effect::RecoverAnyMilled(cards) => {
                let cards = self.fix_mana_values(st, k, cards);
                self.work.push(Work::RecoverMilled {
                    cards,
                    must: false,
                    up_to: Some(self.noted.len()),
                });
                Vec::new()
            }
            Effect::RecoverMilled { cards, must, up_to } => {
                let cards = self.fix_mana_values(st, k, cards);
                self.work.push(Work::RecoverMilled {
                    cards,
                    must,
                    up_to: up_to.map(usize::from),
                });
                Vec::new()
            }
            Effect::RingTempts => {
                let owner = self.controller;
                if st.in_game(owner) {
                    if st.player(owner).ring.is_none() {
                        execute(
                            st,
                            GameAction::CreateEmblem {
                                card: card_model::CardDefId::RING,
                                abilities: vec![0],
                                owner,
                            },
                        );
                    }
                    self.work.push(Work::ChooseRingBearer);
                }
                Vec::new()
            }
            Effect::VillainousChoice(choice) => {
                let mut players = match choice {
                    card_model::VillainousChoice::DrawOrDiscardAfterLoss { at_least } => {
                        // CR 608.2c, 701.55d. Determine participants once, after
                        // the preceding instruction and all its replacements.
                        let mut opponents = self.players_apnap(st, k, PlayerRef::EachOpponent);
                        opponents.retain(|&p| st.player(p).life_lost_this_turn >= at_least);
                        opponents
                    }
                    card_model::VillainousChoice::DiscardOrCast { .. } => {
                        self.players(st, k, PlayerRef::Target(0))
                    }
                };
                players.reverse();
                self.work
                    .push(Work::VillainousChoice { k, players, choice });
                Vec::new()
            }
            Effect::VillainousExile { count } => {
                let mut players = self.players_apnap(st, k, PlayerRef::EachOpponent);
                players.reverse();
                self.work.push(Work::VillainousExile { players, count });
                Vec::new()
            }
            Effect::CastExiledNonlands
            | Effect::CastOpponentsExiledNonlands
            | Effect::CastOtherExiled(_) => {
                let after_exclusion = if let Effect::CastOtherExiled(count) = effect {
                    Some(count)
                } else {
                    None
                };
                let players = if matches!(effect, Effect::CastOpponentsExiledNonlands) {
                    self.players_apnap(st, k, PlayerRef::EachOpponent)
                } else {
                    st.apnap_order()
                };
                self.work.push(Work::ExileNonlands {
                    players,
                    pending: Vec::new(),
                    found: Vec::new(),
                    after_exclusion,
                });
                Vec::new()
            }
            Effect::SearchWhileBehind(kind) => self.eval_search_while_behind(k, kind),
            Effect::OfferTokens { token, count, draw } => {
                let remaining = st
                    .turn_order_from(self.controller)
                    .into_iter()
                    .filter(|&p| {
                        p != self.controller && (!draw || crate::players::draw_allowance(st, p) > 0)
                    })
                    .collect();
                let token = st.catalog.find(&token).expect("validated token");
                let count = self.amount(st, k, &count);
                self.work.push(Work::Offer {
                    remaining,
                    accepted: Vec::new(),
                    tokens: Some(TokenReward { token, count, draw }),
                });
                Vec::new()
            }
            Effect::OfferLandSearch => {
                let remaining = st
                    .turn_order_from(self.controller)
                    .into_iter()
                    .filter(|p| *p != self.controller)
                    .collect();
                self.work.push(Work::ShuffleSearchers(Vec::new()));
                self.work.push(Work::Offer {
                    remaining,
                    accepted: Vec::new(),
                    tokens: None,
                });
                self.land_search(vec![self.controller]);
                Vec::new()
            }
            Effect::SearchGraveyardName => {
                if let Some(id) = self.obj(st, k, ObjRef::Target(0)) {
                    let names = chars(st, id).name.split(" // ").map(Into::into).collect();
                    self.search_names(st.object(id).owner, names, u32::MAX);
                }
                Vec::new()
            }
            Effect::SearchNamedCards(count) | Effect::SearchNamedAndDraw(count) => {
                if let Some(owner) = self.player(st, k, PlayerRef::Target(0)) {
                    if matches!(effect, Effect::SearchNamedAndDraw(_)) {
                        self.work.push(Work::DrawForHandExiles {
                            owner,
                            cards: Vec::new(),
                        });
                    }
                    self.work.push(Work::ChooseCardName {
                        count,
                        k,
                        search: Some(owner),
                    });
                }
                Vec::new()
            }
            Effect::ExileThenRevealNamed(count) => {
                self.work.push(Work::ChooseCardName {
                    count,
                    k,
                    search: None,
                });
                Vec::new()
            }
            Effect::IncreaseSpeed => vec![Proposed::IncreaseSpeed {
                player: self.controller,
            }],
            Effect::MeldAttacking(pair) => {
                self.work.push(Work::MeldAttacking { pair, other: None });
                Vec::new()
            }
            Effect::Meld {
                primary,
                partner,
                kind,
                result,
            } => {
                self.work.push(Work::Meld {
                    primary,
                    partner,
                    kind,
                    result,
                });
                Vec::new()
            }
            Effect::RepeatExileCast { limit } => {
                self.noted.clear();
                self.work.push(Work::RepeatExileCast { k, limit });
                self.work.push(Work::Shuffle {
                    players: vec![self.controller],
                });
                Vec::new()
            }
            Effect::RepeatLook { count, life } => {
                self.work.push(Work::RepeatLook {
                    count,
                    life,
                    looking: Vec::new(),
                });
                Vec::new()
            }
            Effect::RepeatMillForColor { nonland } => {
                let Some(player) = self.player(st, k, PlayerRef::Target(0)) else {
                    return Vec::new();
                };
                self.noted.clear();
                self.noting = Some(Noting {
                    tokens_from: st.next_card_instance,
                    only_to: None,
                    follow_actual: true,
                    count_permanents: false,
                });
                self.work.push(Work::RepeatForColor { k, nonland });
                self.work.push(Work::EndNote);
                vec![Proposed::Mill {
                    player,
                    count: 2,
                    order: true,
                }]
            }
            Effect::RepeatTokenMill { token, subtype } => {
                self.eval_repeat_token_mill(k, token, subtype)
            }
            Effect::ExileExceptChosenColors => {
                self.work.push(Work::ExileExceptChosenColors {
                    pending: st.apnap_order().into_iter().rev().collect(),
                    choices: Vec::new(),
                });
                Vec::new()
            }
            Effect::ExchangeArtifact => {
                self.noted.clear();
                self.work.push(Work::SearchAfterArtifact { k });
                self.queue_effect(
                    k,
                    Effect::Note(Box::new(Effect::Sacrifice {
                        who: PlayerRef::You,
                        what: Selector {
                            types: vec![CardType::Artifact],
                            ..Default::default()
                        },
                        amount: Amount::Fixed(1),
                    })),
                );
                Vec::new()
            }
            Effect::RepeatDoublePower => {
                // D-2507. A switch in layer 7d can make the next
                // doubling use a different value than twice the last.
                if let Some(id) = self.obj(st, k, ObjRef::Target(0)) {
                    for _ in 0..self.x {
                        self.add_continuous(
                            st,
                            k,
                            vec![id],
                            vec![ContinuousEffect::DoublePT {
                                power: true,
                                toughness: false,
                            }],
                            true,
                            None,
                        );
                    }
                }
                Vec::new()
            }
            Effect::RepeatExileReturn => {
                self.work.push(Work::RepeatExileReturn(self.x));
                Vec::new()
            }
            Effect::RepeatLandDraw { tapped, draws } => {
                self.work.push(Work::RepeatLandDraw { k, tapped, draws });
                Vec::new()
            }
            Effect::RepeatRevealLoss => self.eval_repeat_reveal_loss(st, k),
            Effect::ExileThroughType(kind) => {
                if let Some(player) = self.player(st, k, PlayerRef::Target(0)) {
                    self.work.push(Work::ExileThroughType {
                        player,
                        kind,
                        seen: self.noted.len(),
                        previous: None,
                    });
                }
                Vec::new()
            }
            Effect::OpponentsExileToManaValue(remaining) => {
                let progress = self
                    .players_apnap(st, k, PlayerRef::EachOpponent)
                    .into_iter()
                    .map(|p| (p, remaining, None))
                    .collect();
                self.work.push(Work::OpponentsExileToManaValue {
                    progress,
                    seen: self.noted.len(),
                });
                Vec::new()
            }
            Effect::ExileToPermanents => {
                self.work.push(Work::ExileToPermanents {
                    remaining: self.amount(st, k, &Amount::X),
                    previous: None,
                    found: Vec::new(),
                });
                Vec::new()
            }
            Effect::ExileToManaValue(remaining) => {
                self.work.push(Work::ExileToManaValue {
                    remaining,
                    seen: self.noted.len(),
                    previous: None,
                });
                Vec::new()
            }
            Effect::ExileToHandDamage { repeat_at } => {
                self.work.push(Work::ExileToHandDamage {
                    repeat_at,
                    received: 0,
                    step: ExileToHandStep::Next,
                });
                Vec::new()
            }
            Effect::ExileUntilDuplicate => {
                self.work.push(Work::UniqueExile {
                    seen: Vec::new(),
                    step: UniqueStep::Next,
                });
                Vec::new()
            }
            Effect::AssignFoundLand => {
                let mut cards = self.findable_noted(st);
                cards.retain(|id| st.object(*id).zone == Zone::Library);
                if !cards.is_empty() {
                    self.work.push(Work::Piles {
                        cards,
                        step: PileStep::AssignLand,
                    });
                }
                Vec::new()
            }
            Effect::DivideSearch {
                limit,
                choose,
                different_names,
                to_hand,
            } => self.eval_divide_search(st, k, limit, choose, different_names, to_hand),
            Effect::OpponentsDivideCreatures => self.eval_opponents_divide_creatures(st, k),
            Effect::SacrificePile => {
                if let Some(player) = self.player(st, k, PlayerRef::Target(0)) {
                    let cards: Vec<_> = st
                        .zones
                        .battlefield
                        .iter()
                        .copied()
                        .filter(|&id| crate::layers::controller_of(st, id) == player)
                        .collect();
                    if !cards.is_empty() {
                        self.work.push(Work::DividePermanents {
                            player,
                            cards,
                            first: None,
                        });
                    }
                }
                Vec::new()
            }
            Effect::ExilePiles { first, second } => {
                self.exile_pile(st, first, Vec::new(), PrivatePileStep::ExileNext(second))
            }
            Effect::PrivatePiles { count, separator } => {
                use card_model::PileSeparator;
                let step = match separator {
                    PileSeparator::You => PrivatePileStep::Separate(self.controller),
                    PileSeparator::Opponent => PrivatePileStep::Opponent { separates: true },
                    PileSeparator::TargetOpponent => {
                        let Some(by) = self.player(st, k, PlayerRef::Target(0)) else {
                            return Vec::new();
                        };
                        PrivatePileStep::Separate(by)
                    }
                };
                let mut cards = top_cards(st, self.controller, count);
                cards.sort_by(|a, b| (&st.card_def(*a).name, *a).cmp(&(&st.card_def(*b).name, *b)));
                self.work.push(Work::PrivatePiles {
                    cards,
                    face_up: Vec::new(),
                    step,
                });
                Vec::new()
            }
            Effect::RevealPiles(n) => self.reveal_piles(st, n, false),
            Effect::DivideRevealed {
                count,
                rest_to_bottom,
            } => self.reveal_piles(st, self.amount(st, k, &count), rest_to_bottom),
            Effect::OfferTopForDamage => {
                if let Some(card) = crate::players::library_top(st, self.controller) {
                    st.emit(Event::Revealed {
                        player: self.controller,
                        cards: vec![card],
                    });
                    self.work.push(Work::OfferTopForDamage {
                        card,
                        players: st
                            .turn_order_from(self.controller)
                            .into_iter()
                            .filter(|&p| p != self.controller)
                            .collect(),
                    });
                }
                Vec::new()
            }
            Effect::OpponentsPayLifeToExileTop => {
                self.work.push(Work::OfferExileByLife {
                    players: st
                        .turn_order_from(self.controller)
                        .into_iter()
                        .filter(|&p| p != self.controller)
                        .collect(),
                    revealed: None,
                });
                Vec::new()
            }
            Effect::LifeRoundsForTokens { token } => {
                self.work.push(Work::LifeRoundsForTokens {
                    token: st.catalog.find(&token).expect("validated token"),
                    totals: st
                        .turn_order_from(self.controller)
                        .into_iter()
                        .map(|p| (p, 0))
                        .collect(),
                    next: 0,
                    any_paid: false,
                });
                Vec::new()
            }
            Effect::PayManaForDraw(mana) => {
                self.work.push(Work::PayManaForDraw { k, mana });
                Vec::new()
            }
            Effect::PayLifeForDraw => {
                self.work.push(Work::PayLifeForDraw { k });
                Vec::new()
            }
            Effect::AddLoreToCopies { max } => self.eval_add_lore_to_copies(st, max),
            Effect::TapThenPayEnergyToStun => {
                if let Some(player) = self.player(st, k, PlayerRef::Target(0)) {
                    let view = crate::layers::view(st);
                    let mut tapped: Vec<_> = st
                        .zones
                        .battlefield
                        .iter()
                        .copied()
                        .filter(|id| {
                            !st.object(*id).tapped
                                && view.get(id).is_some_and(|c| {
                                    c.controller == player && c.is(CardType::Creature)
                                })
                        })
                        .collect();
                    Self::tap_together(st, tapped.clone(), Some(self.controller));
                    tapped.retain(|&id| st.object(id).tapped);
                    self.work.push(Work::EnergyForStun {
                        k,
                        tapped,
                        paid: None,
                    });
                }
                Vec::new()
            }
            Effect::SpendEnergy(action) => {
                self.work.push(Work::SpendEnergy { k, action });
                Vec::new()
            }
            Effect::PayEnergyForToken { token } => {
                self.work.push(Work::PayEnergyForToken { k, token });
                Vec::new()
            }
            Effect::PayToLook => {
                self.work.push(Work::PayToLook { k });
                Vec::new()
            }
            Effect::PayForLifeGainDraw => {
                self.work.push(Work::PayForLifeGainDraw { k });
                Vec::new()
            }
            Effect::OfferTargetExileForLands => self.eval_offer_target_exile_for_lands(st, k),
            Effect::EachMayPutLand => {
                self.begin_player_choices(PlayerChoice::OfferLand, 1, st.apnap_order());
                Vec::new()
            }
            Effect::DrawThenCountOnSource(kind) => {
                let before = st
                    .apnap_order()
                    .into_iter()
                    .map(|p| (p, st.player(p).drawn_this_turn))
                    .collect();
                self.work.push(Work::CountDrawingOpponents {
                    before,
                    per_card: true,
                    counters: Some((k, kind)),
                });
                self.players_apnap(st, k, PlayerRef::TargetedPlayers)
                    .into_iter()
                    .map(|player| Proposed::Draw { player })
                    .collect()
            }
            Effect::DrawForEachDrawingOpponent | Effect::DrawForCardsDrawn => {
                let players = self.players(st, k, PlayerRef::EachOpponent);
                let per_card = matches!(effect, Effect::DrawForCardsDrawn);
                let mut before: Vec<_> = players
                    .iter()
                    .map(|&p| (p, st.player(p).drawn_this_turn))
                    .collect();
                if per_card {
                    before.push((self.controller, st.player(self.controller).drawn_this_turn));
                }
                self.work.push(Work::CountDrawingOpponents {
                    before,
                    per_card,
                    counters: None,
                });
                players
                    .into_iter()
                    .map(|player| Proposed::Draw { player })
                    .collect()
            }
            Effect::PayForDrawn { count, life } => {
                self.work.push(Work::ChooseDrawn { count, life });
                Vec::new()
            }
            Effect::DistributeDepartedCounters(kind) => {
                self.distribute_counters(st, k, kind, &Amount::DepartedCounters(Some(kind)))
            }
            Effect::DistributeCounters { kind, count } => {
                self.distribute_counters(st, k, kind, &count)
            }
            // D-2100, D-2335. The original save name also covers
            // the shared reveal step for removing counters.
            Effect::RevealDrawForAttacker | Effect::RevealDrawRemoveCounters(_) => {
                self.work.push(Work::DrawForAttacker(None));
                Vec::new()
            }
            Effect::MatchDefenderHandOrPutCreature => self.eval_defender_hand_draw(st, k),
            Effect::DrawWithDamageControllers(count) => {
                self.eval_draw_with_damage_controllers(st, count)
            }
            Effect::DrawIfMaintainedLife => {
                let ability = self.ability.expect("linked upkeep ability");
                let previous = if st.still_there(self.source) {
                    st.object(self.source)
                        .noted_life(st.catalog.printed_ability(ability))
                } else {
                    self.last_source(st).and_then(|last| last.noted_life)
                }
                .unwrap_or(0);
                self.work.push(Work::NoteLife(ability));
                if st.player(self.controller).life >= previous {
                    Proposed::draws(self.controller, 1).into_iter().collect()
                } else {
                    Vec::new()
                }
            }
            Effect::Draw { who, amount } => {
                let players = self.players(st, k, who);
                if let Amount::Calc(base, card_model::Calc::TwoToPower) = &amount
                    && **base == Amount::X
                {
                    return players
                        .into_iter()
                        .map(|player| Proposed::exponential_draws(player, self.x))
                        .collect();
                }
                self.amounts_for(st, k, &amount, players)
                    .into_iter()
                    .filter_map(|(player, n)| Proposed::draws(player, n))
                    .collect()
            }
            Effect::GainLife { who, amount } => {
                let players = self.players(st, k, who);
                self.amounts_for(st, k, &amount, players)
                    .into_iter()
                    .map(|(player, amount)| Proposed::GainLife { player, amount })
                    .collect()
            }
            Effect::ExchangeLifeTotals(rule) => self.eval_exchange_totals(st, k, rule),
            Effect::ExchangeLifeWithStat { who, stat } => {
                self.eval_exchange_life_with_stat(st, k, who, stat)
            }
            Effect::SetLife { who, amount } => self.eval_set_life(st, k, who, amount),
            Effect::NamedCombatLifeLoss { name, amount } => {
                let players = st
                    .opponents(self.controller)
                    .into_iter()
                    .filter(|p| {
                        st.named_combat_damage
                            .get(&name)
                            .is_some_and(|hits| hits.contains(p))
                    })
                    .collect();
                self.lose_life_for(st, k, players, &amount)
            }
            Effect::LoseLife { who, amount } => {
                let players = self.players(st, k, who);
                self.lose_life_for(st, k, players, &amount)
            }
            Effect::JoinForces => {
                // The contribution instruction specifies its own start.
                // Subsequent simultaneous choices use ordinary APNAP.
                let mut players = st.apnap_order();
                if let Some(start) = players.iter().position(|&p| p == self.controller) {
                    players.rotate_left(start);
                }
                players.reverse();
                self.work.push(Work::JoinForces { players, paid: 0 });
                Vec::new()
            }
            Effect::ChooseCommanderManaValue => {
                self.work.push(Work::ChooseCommanderManaValue);
                Vec::new()
            }
            Effect::SetX(amount) => {
                self.x = self.amount(st, k, &amount);
                Vec::new()
            }
            // CR 106.4: the mana goes to the player's pool. (Not a mana ability: this is
            // a spell or an ability on the stack, CR 605.5.)
            Effect::PersistentMana(m) => {
                self.queue_effect(k, m.add);
                Vec::new()
            }
            Effect::AddMana { who, mana, amount } => {
                let amount = self.amount(st, k, &amount);
                for player in self.players(st, k, who) {
                    for _ in 0..amount {
                        self.add_mana(st, player, mana);
                    }
                    if amount > 0 {
                        self.mana_added(st, player, 1 << mana.index());
                        if st.is_over() {
                            break;
                        }
                    }
                }
                // CR 702.189b. Count the resolution even at zero mana.
                if self
                    .ability
                    .is_some_and(|id| st.catalog.ability(id).is_firebending())
                {
                    crate::actions::bend(st, self.controller, crate::turn::Bend::Fire);
                }
                Vec::new()
            }
            Effect::AddManaCombination { who, of, amount } => {
                let count = self.amount(st, k, &amount);
                if count > 0
                    && let Some(player) = self.players(st, k, who).into_iter().next()
                {
                    self.work.push(if count == 1 {
                        Work::AddManaOf {
                            player,
                            of,
                            count,
                            chooser: None,
                        }
                    } else {
                        Work::AddManaCombination { player, of, count }
                    });
                }
                Vec::new()
            }
            Effect::ChooseManaFor { who, amount } => {
                let count = self.amount(st, k, &amount);
                if count > 0
                    && let Some(player) = self.player(st, k, who)
                {
                    self.work.push(Work::AddManaOf {
                        player,
                        of: card_model::Color::ALL
                            .into_iter()
                            .map(crate::mana::ManaType::from_color)
                            .collect(),
                        count,
                        chooser: Some(self.controller),
                    });
                }
                Vec::new()
            }
            Effect::AddManaOf { who, of, amount } => {
                let count = self.amount(st, k, &amount);
                if count > 0 {
                    // Each player chooses as their mana is added (last pushed = first).
                    for player in self.players_apnap(st, k, who).into_iter().rev() {
                        self.work.push(Work::AddManaOf {
                            player,
                            chooser: None,
                            of: of.clone(),
                            count,
                        });
                    }
                }
                Vec::new()
            }
            Effect::TapForX { what, paid } => {
                self.work.push(Work::TapForX { k, what, paid });
                Vec::new()
            }
            Effect::PayTargetEnergy(paid) => {
                // CR 608.2b,h. Fix the current price after target
                // revalidation, including an optional zero payment.
                let Some(id) = self.obj(st, k, ObjRef::Target(0)) else {
                    return Vec::new();
                };
                let cost = card_model::Cost {
                    energy: chars(st, id).mana_value(),
                    ..Default::default()
                };
                self.eval_pay(
                    st,
                    k,
                    PlayerRef::You,
                    cost,
                    paid,
                    Box::new(Effect::Seq(Vec::new())),
                )
            }
            Effect::May(effect) => self.eval_may(st, k, effect),
            // CR 608.2c, 704.4. First change what this source can
            // enchant. SBAs won't check it until all instructions
            // (including the attachment) have finished.
            Effect::ReanimateAura {
                targeted,
                tapped,
                enchant,
                leave,
            } => self.eval_reanimate_aura(st, k, targeted, tapped, enchant, leave),
            Effect::ReturnWithAttachments => self.eval_return_with_attachments(st, k),
            Effect::ReturnAuraOnEntrant => self
                .return_graveyard_aura(st, k, ObjRef::Triggering)
                .into_iter()
                .collect(),
            Effect::ReturnAuraOnTarget => self
                .return_graveyard_aura(st, k, ObjRef::Target(0))
                .into_iter()
                .collect(),
            Effect::ReturnDepartedAura => self.eval_return_departed_aura(st, k),
            Effect::ReturnAttachedToHost => {
                // CR 303.4m, 608.2b,h. Test the complete set
                // before any of the attachments enter.
                let Some(host) = self.obj(st, k, ObjRef::Host) else {
                    return Vec::new();
                };
                (0..self.targets[k].len())
                    .filter_map(|i| {
                        let Target::Object(id) = self.target_at(st, k, i)? else {
                            return None;
                        };
                        let mut mv = Proposed::moving(id, Zone::Battlefield, MoveCause::Rule);
                        if let Proposed::Move { attach_to, .. } = &mut mv {
                            *attach_to = Some(Target::Object(host));
                        }
                        Some(mv)
                    })
                    .collect()
            }
            Effect::NameSticker(reward) => {
                self.work.push(Work::NameSticker {
                    reward,
                    selected: None,
                });
                Vec::new()
            }
            Effect::TimeTravel => self.eval_time_travel(st),
            Effect::ShuffleOwnedPermanents => self.shuffle_owned_permanents(st),
            Effect::AdjustTargetCounter(kind) => {
                self.eval_adjust_counters(st, k, false, Some(kind))
            }
            Effect::AdjustCounters { each } => self.eval_adjust_counters(st, k, each, None),
            // D-2151. Check actual counters before placement replacements.
            Effect::RandomMissingCounter(kinds) => self.eval_random_missing_counter(st, k, kinds),
            // D-893. Reuse the suspended counter choice, with the
            // printed options even if the permanent has no counters.
            Effect::PutChosenCounter { what, fixed, kinds } => {
                self.eval_put_chosen_counter(st, k, what, fixed, kinds)
            }
            Effect::AddExistingCounter { each } => {
                let Some(target) = self.target_at(st, k, 0) else {
                    return Vec::new();
                };
                let counters = existing_counters(st, target, None);
                if !each && counters.len() > 1 {
                    self.work.push(Work::AddExistingCounter {
                        target,
                        others: Vec::new(),
                        fixed: None,
                        kinds: counters.into_iter().map(|(kind, _)| kind).collect(),
                    });
                    return Vec::new();
                }
                counters
                    .into_iter()
                    .map(|(kind, _)| add_existing_counter(self.controller, target, kind))
                    .collect()
            }
            Effect::TakeInitiative { who } => {
                if let Some(player) = self.player(st, k, who) {
                    execute(st, GameAction::TakeInitiative { player });
                }
                Vec::new()
            }
            Effect::ChangeDayNight(change) => {
                crate::day_night::change(st, change);
                Vec::new()
            }
            Effect::Venture => {
                self.work.push(Work::Venture(self.controller));
                Vec::new()
            }
            Effect::DungeonAction(action) => {
                self.dungeon_action(st, k, action);
                Vec::new()
            }
            Effect::VentureUndercity => {
                if let Some(player) = self.facts.player {
                    self.work.push(Work::VentureUndercity(player));
                }
                Vec::new()
            }
            Effect::ReturnThenShuffleNonlands => {
                if let Some(player) = self.player(st, k, PlayerRef::Target(0)) {
                    self.work.push(Work::ReturnBeforeShuffle(player));
                }
                Vec::new()
            }
            Effect::ShuffleTargetPlayersCards => {
                if let Some(Target::Player(player)) = self.target_at(st, k, 0) {
                    let moves = (1..self.targets[k].len())
                        .filter_map(|i| {
                            let Target::Object(card) = self.target_at(st, k, i)? else {
                                return None;
                            };
                            Some(move_to(card, CardDest::LibraryTop))
                        })
                        .collect();
                    // CR 701.24d. Work is LIFO. Shuffle even
                    // when there are no cards left to move.
                    self.work.push(Work::Shuffle {
                        players: vec![player],
                    });
                    self.queue_moves(moves);
                }
                Vec::new()
            }
            Effect::SacrificeAndReturn => {
                // D-810. Target legality, not whether the sacrifice
                // can happen, governs the simultaneous instruction.
                if let (Some(Target::Object(permanent)), Some(Target::Object(card))) =
                    (self.target_at(st, k, 0), self.target_at(st, k, 1))
                {
                    self.queue_moves(vec![
                        Proposed::moving(permanent, Zone::Graveyard, MoveCause::Sacrifice),
                        Proposed::moving(card, Zone::Battlefield, MoveCause::Rule),
                    ]);
                }
                Vec::new()
            }
            Effect::ReturnFaceDownForest { what } => {
                self.eval_return_face_down(st, k, what, card_model::FaceDown::Forest)
            }
            Effect::ReturnThisCardFaceDown => {
                self.eval_return_face_down(st, k, ObjRef::ThisCard, card_model::FaceDown::Turned)
            }
            Effect::ReturnToBattlefield { what } => {
                // Through `Work::Move`: an Aura returning this way needs something to
                // enchant (CR 303.4f–g).
                let moves: Vec<Proposed> = self
                    .objs(st, k, what)
                    .into_iter()
                    .filter(|o| st.objects.get(o).is_some_and(|o| o.zone == Zone::Graveyard))
                    .map(|o| Proposed::moving(o, Zone::Battlefield, MoveCause::Rule))
                    .collect();
                if !moves.is_empty() {
                    self.queue_moves(moves);
                }
                Vec::new()
            }
            // CR 608.2c, 701.8a: judge every permanent before destroying
            // anything, once even if it satisfies several alternatives.
            Effect::DestroyMatching {
                what,
                attached_to_target,
            } => self.eval_destroy_matching(st, k, what, attached_to_target),
            Effect::ChooseCreatureAndModifyOthers { power, toughness } => {
                self.work.push(Work::ChooseExcludedCreature {
                    k,
                    power,
                    toughness,
                });
                Vec::new()
            }
            Effect::DestroyStronger { .. } | Effect::DestroyWeaker => {
                self.eval_destroy_by_strength(st, k, effect)
            }
            Effect::DestroyByCombatHistory(mut sel) => {
                let Some(history) = self.source_chars(st).and_then(|c| c.damage_history) else {
                    return Vec::new();
                };
                self.fix_mana_value(st, k, &mut sel);
                self.matching(st, &sel)
                    .into_iter()
                    .filter(|&id| {
                        history
                            .combat_players_this_turn
                            .contains(&crate::layers::controller_of(st, id))
                    })
                    .map(|id| Proposed::moving(id, Zone::Graveyard, MoveCause::Destroy))
                    .collect()
            }
            // D-938. Only the target was checked for legality.
            // No name, including face down, means no peers.
            Effect::RemoveWithSameName { other_type, action } => {
                self.eval_remove_with_same_name(st, k, other_type, action)
            }
            Effect::DestroyRandomFromOpponents(mut sel) => {
                self.fix_mana_value(st, k, &mut sel);
                let matches = self.matching(st, &sel);
                let groups = self
                    .players_apnap(st, k, PlayerRef::EachOpponent)
                    .into_iter()
                    .filter_map(|opponent| {
                        let cards: Vec<_> = matches
                            .iter()
                            .copied()
                            .filter(|&id| crate::layers::controller_of(st, id) == opponent)
                            .collect();
                        (!cards.is_empty()).then_some((opponent, cards))
                    })
                    .collect();
                self.work.push(Work::NominateForDestruction {
                    groups,
                    chosen: Vec::new(),
                });
                Vec::new()
            }
            Effect::DestroyOnTails(mut sel) => {
                self.fix_mana_value(st, k, &mut sel);
                let objects = self.matching(st, &sel);
                if objects.is_empty() {
                    return Vec::new();
                }
                vec![Proposed::FlipForDestruction {
                    player: self.controller,
                    objects,
                    doublers: 0,
                }]
            }
            Effect::DestroyCreaturesByStat(test) => self.destroy_creatures_by_stat(st, k, &test),
            Effect::DestroyAll(mut sel) => {
                self.fix_mana_value(st, k, &mut sel);
                self.matching(st, &sel)
                    .into_iter()
                    .map(|o| Proposed::moving(o, Zone::Graveyard, MoveCause::Destroy))
                    .collect()
            }
            // CR 120.4, 608.2h. The permanents are not targets.
            // Take one snapshot of their types and current control,
            // then apply the whole instruction as a single batch.
            Effect::DamagePlayerAndPermanents {
                amount,
                planeswalkers,
                only_permanents,
            } => self.eval_damage_player_and_permanents(
                st,
                k,
                amount,
                planeswalkers,
                only_permanents,
            ),
            // CR 120.1, 120.4. Use each creature's own characteristics.
            // All the proposals belong to the same replacement batch.
            Effect::DamageByEach {
                sources,
                recipient,
                fixed,
            } => self.eval_damage_by_each(st, k, sources, recipient, fixed),
            Effect::EachCreatureDamagesController(n) => st
                .zones
                .battlefield
                .iter()
                .filter_map(|&id| TargetInfo::now(st, id))
                .filter(|src| src.chars.is(CardType::Creature))
                .map(|src| src.damage(st, DamageTarget::Player(src.controller), n))
                .collect(),
            Effect::AirbendOtherCreatures { except } => {
                let keep = self.target_at(st, k, usize::from(except));
                st.zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|&id| {
                        Some(Target::Object(id)) != keep && chars(st, id).is(CardType::Creature)
                    })
                    .map(|id| Proposed::moving(id, Zone::Exile, MoveCause::Airbend))
                    .collect()
            }
            Effect::AmassedPowerDamage(each) => self.eval_amassed_power_damage(st, &each),
            Effect::CreatureDamagesOthers { source, opponents } => {
                self.eval_creature_damages_others(st, k, source, opponents)
            }
            Effect::DamageEach { each, amount } => {
                let amount = self.amount(st, k, &amount);
                self.matching(st, &each)
                    .into_iter()
                    .map(|o| self.damage(st, DamageTarget::Object(o), amount))
                    .collect()
            }
            Effect::Harness => {
                execute(
                    st,
                    GameAction::Harness {
                        object: self.source,
                    },
                );
                Vec::new()
            }
            Effect::Prepare { what, prepared } => {
                for object in self.objs(st, k, what) {
                    execute(
                        st,
                        if prepared {
                            GameAction::Prepare { object }
                        } else {
                            GameAction::Unprepare { object }
                        },
                    );
                }
                Vec::new()
            }
            Effect::Miracle => self.eval_miracle(st),
            Effect::Madness => {
                // CR 702.35a. Use the cost paired with this printed
                // ability. Other costs on that card are unavailable.
                let index = st
                    .catalog
                    .get(self.card)
                    .abilities
                    .iter()
                    .position(|a| a.madness_trigger_index().is_some())
                    .expect("the validated madness cost");
                self.work.push(Work::Madness {
                    card: self.source,
                    ability: card_model::AbilityId::printed(self.card, index as u16),
                });
                Vec::new()
            }
            // CR 701.13a
            Effect::WarpExile { permission } => {
                // CR 603.7c, 702.185a. The remembered permanent,
                // even if its characteristics or controller changed.
                let cause = MoveCause::Warp {
                    source: self.source,
                    permission: card_model::AbilityId::granted(self.card, permission),
                };
                self.findable_noted(st)
                    .into_iter()
                    .filter(|o| st.object(*o).zone == Zone::Battlefield)
                    .map(|o| Proposed::moving(o, Zone::Exile, cause))
                    .collect()
            }
            Effect::ThisExiledCardAttacks => {
                // CR 508.4. Use the ordinary attacking entry path
                // without asking to tap or prescribing a defender.
                let mut mv = move_with_cause(
                    self.source,
                    CardDest::Battlefield { tapped: false },
                    MoveCause::EnterAttacking { defender: None },
                );
                if let Proposed::Move { controller, .. } = &mut mv {
                    *controller = Some(self.controller);
                }
                vec![mv]
            }
            Effect::ReselectAttack => {
                if let Some(attacker) = self.obj(st, k, ObjRef::Target(0)) {
                    self.work.push(Work::ReselectAttack(attacker));
                }
                Vec::new()
            }
            Effect::CreateGoadedTokens { token, goad } => {
                self.work.push(Work::GoadCreated {
                    tokens_from: st.next_card_instance,
                    goad,
                });
                self.create_tokens(
                    st,
                    k,
                    token,
                    Amount::Fixed(1),
                    card_model::PlayerRef::Each,
                    (true, false),
                )
            }
            Effect::OpponentsCreateCopies { goad } => {
                let Some(values) = self.source_copy(st) else {
                    return Vec::new();
                };
                self.work.push(Work::GoadCreated {
                    tokens_from: st.next_card_instance,
                    goad,
                });
                self.work.push(Work::CopiesForOthers {
                    except: self.controller,
                    values: Box::new(values),
                });
                Vec::new()
            }
            Effect::ExileThenCopies => {
                let Some(id) = self.obj(st, k, ObjRef::Target(0)) else {
                    return Vec::new();
                };
                // CR 707.2, 707.8. Snapshot all copiable faces before
                // the original object ceases to exist.
                self.work.push(Work::CopiesForOthers {
                    except: crate::layers::controller_of(st, id),
                    values: Box::new(crate::copy::token_values(st, id)),
                });
                vec![Proposed::moving(id, Zone::Exile, MoveCause::Rule)]
            }
            Effect::MayExileCombatPartner => {
                self.work.push(Work::MayExileCombatPartner);
                Vec::new()
            }
            Effect::ExileForOwnerToken => {
                // CR 113.7a, 607.2a. Even if the source has already
                // left, the entering ability exiles its legal target.
                let cause = MoveCause::LinkedExile {
                    source: self.source,
                    ability: self.ability.expect("validated entry trigger"),
                };
                self.objs(st, k, ObjRef::Target(0))
                    .into_iter()
                    .map(|o| Proposed::moving(o, Zone::Exile, cause))
                    .collect()
            }
            Effect::PlotNoted => {
                // CR 400.7j, 702.170c, 704.5e. This is not the
                // special action. A spell copy is not a card.
                for object in self.findable_noted(st) {
                    let card = st.object(object);
                    if card.zone == Zone::Exile && !card.spell_copy && !card.is_token {
                        execute(st, GameAction::MarkPlotted { object });
                    }
                }
                Vec::new()
            }
            e @ (Effect::PutLinkedCreature | Effect::PutLinkedCreatureWithCounters { .. }) => {
                let counters = match e {
                    Effect::PutLinkedCreatureWithCounters { kind, number } => Some((kind, number)),
                    _ => None,
                };
                self.work.push(Work::ChooseEntry {
                    cards: self.linked_entry_choices(st),
                    tapped: false,
                    entering: Vec::new(),
                    up_to: None,
                    counters,
                });
                Vec::new()
            }
            // CR 607.2a, 110.2a. Sample the remaining group now.
            // The end-step trigger's controller puts the card into play.
            Effect::RandomLinkedEntry => {
                let linked = self.linked_cards(st);
                crate::actions::pick_at_random(st, linked, 1)
                    .into_iter()
                    .map(|id| {
                        let mut mv = move_to(id, CardDest::Battlefield { tapped: true });
                        if let Proposed::Move { controller, .. } = &mut mv {
                            *controller = Some(self.controller);
                        }
                        mv
                    })
                    .collect()
            }
            // CR 607.3. Check this old source's links at resolution.
            // A permanent need not still have the type it had in play.
            Effect::LinkedToBattlefield { tapped } => self
                .linked_cards(st)
                .into_iter()
                .map(|id| move_to(id, CardDest::Battlefield { tapped }))
                .collect(),
            // CR 400.7, 607.2a. Returning the source is independent
            // of finding any of the linked exile objects.
            Effect::ReturnWithLinkedCards => self
                .obj(st, k, ObjRef::This)
                .into_iter()
                .chain(self.linked_group(st, true))
                .map(|id| Proposed::moving(id, Zone::Hand, MoveCause::Rule))
                .collect(),
            Effect::LinkedGroupToHands => self
                .linked_group(st, true)
                .into_iter()
                .map(|id| Proposed::moving(id, Zone::Hand, MoveCause::Rule))
                .collect(),
            Effect::LinkedToHands => {
                if self
                    .ability
                    .is_none_or(|a| a.granted || a.gained_from.is_some())
                {
                    return Vec::new();
                }
                st.linked_exile(self.source, self.card)
                    .map(|id| Proposed::moving(id, Zone::Hand, MoveCause::Rule))
                    .collect()
            }
            Effect::LinkedOthersToGraveyards => {
                let new = self.findable_noted(st);
                self.linked_cards(st)
                    .into_iter()
                    .filter(|id| !new.contains(id))
                    .map(|id| Proposed::moving(id, Zone::Graveyard, MoveCause::Rule))
                    .collect()
            }
            Effect::LinkedToGraveyards => st
                .linked_exile(self.source, self.card)
                .map(|id| Proposed::moving(id, Zone::Graveyard, MoveCause::Rule))
                .collect(),
            Effect::ExileForPowerTokens { token } => self.eval_exile_for_power_tokens(st, k, token),
            Effect::LinkedOwnersManifestDread => self.eval_linked_owners_manifest(st),
            Effect::LinkedOwnerTokens { token } => self.eval_linked_owner_tokens(st, token),
            Effect::Airbend { what } => self
                .objs(st, k, what)
                .into_iter()
                .map(|o| Proposed::moving(o, Zone::Exile, MoveCause::Airbend))
                .collect(),
            Effect::ExileByReveal(comparison) => self.eval_exile_by_reveal(st, k, comparison),
            Effect::ExileThenProtect(affected) => self.eval_exile_then_protect(st, k, affected),
            Effect::Exile { what } => self.eval_exile(st, k, what),
            // D-1705. Both targets must still be legal. After the
            // effect starts only the second object's identity matters.
            Effect::ExileUntilTargetLeaves => {
                let (Some(card), Some(until)) = (
                    self.obj(st, k, ObjRef::Target(0)),
                    self.obj(st, k, ObjRef::Target(1)),
                ) else {
                    return Vec::new();
                };
                vec![Proposed::moving(
                    card,
                    Zone::Exile,
                    MoveCause::ExileUntilSourceLeaves(until),
                )]
            }
            Effect::ExileUntilOpponentMonarch => {
                // CR 610.3b. Changes after triggering count even when
                // this player has since become monarch again.
                if self.facts.opponent_became_monarch(self.controller) {
                    return Vec::new();
                }
                self.objs(st, k, ObjRef::Target(0))
                    .into_iter()
                    .filter(|&o| st.object(o).zone == Zone::Battlefield)
                    .map(|o| {
                        Proposed::moving(
                            o,
                            Zone::Exile,
                            MoveCause::ExileUntilOpponentMonarch(self.controller),
                        )
                    })
                    .collect()
            }
            // CR 610.3a–b, 702.26d. If the original permanent left, this
            // instruction does nothing. Phasing never caused that event.
            Effect::ExileUntilSourceLeaves { what } => {
                if !st
                    .objects
                    .get(&self.source)
                    .is_some_and(|o| matches!(o.zone, Zone::Battlefield | Zone::PhasedOut))
                {
                    return Vec::new();
                }
                self.objs(st, k, what)
                    .into_iter()
                    .filter(|&o| st.object(o).zone == Zone::Battlefield)
                    .map(|o| {
                        Proposed::moving(
                            o,
                            Zone::Exile,
                            MoveCause::ExileUntilSourceLeaves(self.source),
                        )
                    })
                    .collect()
            }
            Effect::ExileTopForTargetDamage => {
                // CR 608.2b,f. Snapshot only legal targets and group by
                // current controller. LIFO puts the active player first.
                let targets: Vec<_> = (0..self.targets[k].len())
                    .filter_map(|i| self.target_at(st, k, i))
                    .map(|target| {
                        let player = match target {
                            Target::Player(p) => p,
                            Target::Object(id) => chars(st, id).controller,
                        };
                        (player, target)
                    })
                    .collect();
                for p in st.apnap_order().into_iter().rev() {
                    let group: Vec<_> = targets
                        .iter()
                        .filter_map(|&(owner, t)| (p == owner).then_some(t))
                        .collect();
                    if !group.is_empty() {
                        self.work.push(Work::ExileTopForTargets(group));
                    }
                }
                Vec::new()
            }
            Effect::ExileTopAndRandom => {
                let Some(p) = self.player(st, k, PlayerRef::Target(0)) else {
                    return Vec::new();
                };
                // CR 608.2f. One event even with an empty zone.
                let mut cards = top_cards(st, p, 1);
                for from in [Zone::Graveyard, Zone::Hand] {
                    let pool = st.zones.list(from, p).clone();
                    cards.extend(crate::actions::pick_at_random(st, pool, 1));
                }
                cards
                    .into_iter()
                    .map(|id| Proposed::moving(id, Zone::Exile, MoveCause::Rule))
                    .collect()
            }
            Effect::ExileCreatureAndGraveyard { who } => {
                self.begin_player_choices(
                    PlayerChoice::ExileCreatureAndGraveyard,
                    1,
                    self.players_apnap(st, k, who),
                );
                Vec::new()
            }
            Effect::ExileGraveyard { who } => self
                .players(st, k, who)
                .into_iter()
                .flat_map(|p| st.zones.list(Zone::Graveyard, p).clone())
                .map(|o| Proposed::moving(o, Zone::Exile, MoveCause::Rule))
                .collect(),
            // D-741. One common move followed in APNAP order by
            // the graveyard owners' decisions about actual arrivals.
            Effect::MillEach(count) => st
                .apnap_order()
                .into_iter()
                .map(|player| Proposed::Mill {
                    player,
                    count,
                    order: true,
                })
                .collect(),
            Effect::Mill { who, amount } => self.mill_events(st, k, who, &amount, false),
            Effect::CastDefeated => {
                // CR 310.12b, 712.8. Inspect the actual card in exile,
                // never the Siege's copied characteristics on the field.
                if let [card] = self.findable_noted(st).as_slice()
                    && crate::frames::cast::can_cast_defeated(st, self.controller, *card)
                {
                    self.work.push(Work::CastDefeated(*card));
                }
                Vec::new()
            }
            Effect::ReturnFromExileAndDraw(kind) => {
                self.eval_return_from_exile_and_draw(st, k, kind)
            }
            Effect::Suspend { last: false } => vec![Proposed::RemoveCounters {
                object: self.source,
                kind: card_model::CounterKind::TIME,
                n: 1,
            }],
            // CR 702.62a,d. A second triggered ability, separate
            // from removing a counter, offers the free cast.
            Effect::Suspend { last: true } => {
                self.work.push(Work::PlayNow {
                    caster: None,
                    any_type: false,
                    private_hand: false,
                    shared_limit: None,
                    cards: vec![self.source],
                    faces: true,
                    cast_only: false,
                    spells: Vec::new(),
                    free: true,
                    optional: true,
                    left: Some(1),
                });
                Vec::new()
            }
            Effect::ExileForCast(rule) => self.eval_exile_for_cast(st, k, rule),
            Effect::Cascade
            | Effect::Discover(_)
            | Effect::DiscoverForTokens { .. }
            | Effect::TargetOwnerDiscovers => self.eval_cascade(st, k, effect),
            // CR 120.9, 800.4a. Membership is fixed by the damage
            // event. The top cards and surviving players are current.
            Effect::ExileDamagedTop => self
                .players_apnap(st, k, PlayerRef::Each)
                .into_iter()
                .filter(|&p| self.facts.was_dealt_damage(p))
                .flat_map(|p| top_cards(st, p, 1))
                .map(|o| Proposed::moving(o, Zone::Exile, MoveCause::Rule))
                .collect(),
            // CR 406.3. Exile the top N face up without milling them.
            // D-1830. The library stores its top card last. Supply
            // one simultaneous move per nonempty library. Only cards
            // actually exiled face down get the private permission.
            Effect::SearchExileRest { count } => self.eval_search_exile_rest(st, k, count),
            Effect::ExileCorruptedTops => {
                // D-1538. Check every opponent now, before moving any cards.
                self.note_private_play(
                    st,
                    card_model::ExilePlay {
                        spend: card_model::ExileSpend::AnyColor,
                        ..Default::default()
                    },
                );
                self.players_apnap(st, k, PlayerRef::EachOpponent)
                    .into_iter()
                    .filter(|&p| st.player(p).counters_of(card_model::CounterKind::POISON) >= 3)
                    .filter_map(|p| crate::players::library_top(st, p))
                    .map(|id| Proposed::moving(id, Zone::Exile, MoveCause::ExileFaceDown))
                    .collect()
            }
            Effect::ExileBottom { who, permission } => {
                let cause = if let Some(permission) = permission {
                    self.note_private_play(st, permission);
                    MoveCause::ExileFaceDown
                } else {
                    MoveCause::Rule
                };
                self.players(st, k, who)
                    .into_iter()
                    .filter_map(|p| {
                        let id = crate::players::library_cards(st, p).next_back()?;
                        Some(Proposed::moving(id, Zone::Exile, cause))
                    })
                    .collect()
            }
            Effect::ExileTop { who, count } => self.exile_top(st, k, who, &count),
            // CR 101.4, 406.3. Every library is measured at the same
            // time. One simultaneous move without any look permission.
            Effect::ExileLibrariesFaceDown {
                opponents_only,
                keep,
            } => {
                let who = if opponents_only {
                    PlayerRef::EachOpponent
                } else {
                    PlayerRef::Each
                };
                self.players(st, k, who)
                    .into_iter()
                    .flat_map(|p| {
                        let n = crate::players::library_size(st, p) as u32;
                        top_cards(st, p, n.saturating_sub(keep))
                    })
                    .map(|id| Proposed::moving(id, Zone::Exile, MoveCause::ExileFaceDown))
                    .collect()
            }
            Effect::PutOneExiledLand => {
                self.work.push(Work::PutOneExiledLand);
                Vec::new()
            }
            Effect::RevealHandOrTop => {
                self.work.push(Work::RevealHandOrTop);
                Vec::new()
            }
            Effect::ChooseExiledForPlay => {
                self.work.push(Work::ChooseExiledForPlay);
                Vec::new()
            }
            Effect::PutExiledPermanents(kind) => {
                // CR 400.7, 406.3. Only actual arrivals still in exile
                // from this instruction qualify. Process all together.
                let moves = self
                    .findable_noted(st)
                    .into_iter()
                    .filter(|&id| {
                        let o = st.object(id);
                        o.zone == Zone::Exile && o.face_down.is_none() && chars(st, id).is(kind)
                    })
                    .map(|id| move_to(id, CardDest::Battlefield { tapped: false }))
                    .collect::<Vec<_>>();
                if !moves.is_empty() {
                    self.queue_moves(moves);
                }
                Vec::new()
            }
            Effect::PutExiledLands { owner } => {
                if let Some(owner) = self.player(st, k, owner) {
                    self.work.push(Work::PutExiledLands { owner });
                }
                Vec::new()
            }
            Effect::TokenWithDepartedCounters { token } => {
                self.work
                    .push(Work::CopyDepartedCountersToTokens(st.next_card_instance));
                self.create_tokens(
                    st,
                    k,
                    token,
                    Amount::Fixed(1),
                    PlayerRef::You,
                    (false, false),
                )
            }
            Effect::TokenThenMill {
                token,
                count,
                color,
                kind,
            } => self.eval_token_then_mill(st, k, token, count, color, kind),
            Effect::BeholdUntapFound(kind) => {
                self.work.push(Work::BeholdUntapFound { k, kind });
                Vec::new()
            }
            Effect::BeholdForToken { kind, token } => {
                self.work.push(Work::BeholdForToken { k, kind, token });
                Vec::new()
            }
            Effect::TokenForExileCost { token, departure } => {
                // The exiled payment was noted by this activation.
                self.token_then_departure(k, token, departure);
                Vec::new()
            }
            Effect::ExileTopForToken { token, departure } => {
                self.token_then_departure(k, token, departure);
                self.work.push(Work::LookInExile);
                self.queue_effect(k, Effect::Note(Box::new(Effect::ExileTopFaceDown)));
                Vec::new()
            }
            Effect::LookThenSacrifice { count } => {
                let player = self.controller;
                let looking = top_cards(st, player, count);
                if !looking.is_empty() {
                    st.emit(Event::LookedAtLibrary {
                        player,
                        count: looking.len() as u32,
                    });
                    st.emit(Event::LookedAt {
                        player,
                        cards: looking.clone(),
                    });
                }
                self.work.push(Work::AfterLookSacrifice {
                    looking,
                    noted_from: self.noted.len(),
                });
                self.offer_sacrifices(k, PlayerRef::You, vec![CardType::Creature]);
                Vec::new()
            }
            Effect::Parley(reward) => self.eval_parley(st, k, reward),
            Effect::RevealByType { count } => self.eval_reveal_by_type(st, count),
            Effect::RevealPair => self.eval_reveal_pair(st, k),
            Effect::LibraryCast(kind) => self.eval_library_cast(st, k, kind),
            Effect::RevealForMana { symbols, count } => {
                self.work.push(Work::PeekDestination {
                    n: 1,
                    reveal_if: None,
                    mana: Some((symbols, count)),
                    looking: Vec::new(),
                });
                Vec::new()
            }
            Effect::PeekLandOrHand { count } => {
                self.work.push(Work::PeekDestination {
                    n: count,
                    reveal_if: None,
                    mana: None,
                    looking: Vec::new(),
                });
                Vec::new()
            }
            Effect::PeekTakeOrLeave { cards } => {
                self.work.push(Work::PeekDestination {
                    n: 1,
                    reveal_if: Some(cards),
                    mana: None,
                    looking: Vec::new(),
                });
                Vec::new()
            }
            Effect::ExchangeHandTop => {
                self.work.push(Work::ExchangeHand);
                Vec::new()
            }
            Effect::ExileHandsFaceDown => self
                .players_apnap(st, k, PlayerRef::Each)
                .into_iter()
                .flat_map(|p| st.zones.list(Zone::Hand, p).iter().copied())
                .map(|id| Proposed::moving(id, Zone::Exile, MoveCause::ExileFaceDown))
                .collect(),
            Effect::ExileTopFaceDown => top_cards(st, self.controller, 1)
                .into_iter()
                .map(|id| Proposed::moving(id, Zone::Exile, MoveCause::ExileFaceDown))
                .collect(),
            Effect::ShareKeywords {
                from_graveyard,
                self_only,
                listed,
            } => self.eval_share_keywords(st, k, from_graveyard, self_only, listed),
            Effect::ApplyControlled {
                target,
                affected,
                effects,
                until_end_of_turn,
            } => {
                // CR 608.2b,h, 611.2c. Only the player is a
                // target. Freeze their set of permanents now.
                if let Some(Target::Player(p)) = self.target(st, k, TargetRef::Target(target)) {
                    let mut objects = self.matching(st, &affected);
                    objects.retain(|&id| crate::layers::controller_of(st, id) == p);
                    self.note_permanents(&objects);
                    self.add_continuous(st, k, objects, effects, until_end_of_turn, None);
                }
                Vec::new()
            }
            Effect::ApplyWithinTargetPower(effects) => {
                self.eval_apply_within_target_power(st, k, effects)
            }
            Effect::ApplyWithSharedType(effects) => {
                self.eval_apply_with_shared_type(st, k, effects)
            }
            Effect::ApplyAll {
                mut affected,
                effects,
                until_end_of_turn,
            } => {
                // CR 611.2c: the affected set is locked in now.
                if affected.mana_value_at_most.is_some() {
                    self.fix_mana_value(st, k, &mut affected);
                }
                let affected = self.matching(st, &affected);
                self.note_permanents(&affected);
                self.add_continuous(st, k, affected, effects, until_end_of_turn, None);
                Vec::new()
            }
            Effect::CounterAndSuppress
            | Effect::CounterAndPreventActivations { .. }
            | Effect::CounterAndDestroySource { .. } => self.eval_counter_ability(st, k, effect),
            Effect::ExileSpellForLinkedCast => self.eval_exile_spell_for_linked_cast(st),
            Effect::ExileSpellForSharedType => self.eval_exile_spell_for_shared_type(st),
            Effect::CounterUnlessEachPaid(price) => self.eval_counter_unless_each_paid(st, price),
            // D-1824. CR 405.3, 608.2c,h, 701.6. Snapshot this
            // instruction's objects before removing any ability.
            // Submit all spell moves together to replacements.
            Effect::CounterStack { group, count } => self.eval_counter_stack(st, group, count),
            Effect::ExileOtherSpells => st
                .stack
                .iter()
                .filter(|item| item.kind == StackKind::Spell && Some(item.id) != self.object)
                .map(|item| move_to(item.id, CardDest::Exile))
                .collect(),
            Effect::CounterWithCommanderBonus { scry, draw } => {
                self.eval_counter_with_commander_bonus(st, k, scry, draw)
            }
            Effect::CounterDifferent => {
                let Some(Target::Object(id)) = self.target_at(st, k, 0) else {
                    return Vec::new();
                };
                let Some(spell) = st.stack_object(id) else {
                    return Vec::new();
                };
                self.noted.clear();
                self.noting = None;
                self.work.push(Work::MillForSpell {
                    player: spell.controller,
                    name: chars(st, id).name,
                });
                counter_on_stack(st, id, CardDest::Graveyard, self.controller, self.object)
            }
            Effect::CounterToBattlefieldIf(types) => {
                let Some(Target::Object(id)) = self.target(st, k, TargetRef::Target(0)) else {
                    return Vec::new();
                };
                // CR 108.2, 608.3f. A spell copy has no physical
                // card to move and never resolves into a token.
                let spell = chars(st, id);
                let to = if !st.object(id).spell_copy && types.iter().any(|&kind| spell.is(kind)) {
                    CardDest::Battlefield { tapped: false }
                } else {
                    CardDest::Graveyard
                };
                counter_on_stack(st, id, to, self.controller, self.object)
            }
            Effect::Counter { what } | Effect::CounterTo { what, .. } => {
                if let Some(Target::Object(id)) = self.target(st, k, what) {
                    let to = match effect {
                        Effect::CounterTo { to, .. } => to,
                        _ => CardDest::Graveyard,
                    };
                    counter_on_stack(st, id, to, self.controller, self.object)
                } else {
                    Vec::new()
                }
            }
            // D-296. An untargeted cast trigger follows the spell
            // itself, only while that same object is still on the stack.
            Effect::ReturnToHand {
                what: ObjRef::Triggering,
            } if let Some(id) = self.subject
                && st
                    .stack_object(id)
                    .is_some_and(|s| s.kind == StackKind::Spell) =>
            {
                vec![Proposed::moving(id, Zone::Hand, MoveCause::Rule)]
            }
            // CR 603.7c, 400.7. Ignore a card that left and came
            // back, regardless of its current commander designation.
            Effect::ReturnToCommand { what } => self
                .objs(st, k, what)
                .into_iter()
                .filter(|&o| st.object(o).zone == Zone::Battlefield && st.is_commander(o))
                .map(|o| Proposed::moving(o, Zone::Command, MoveCause::Rule))
                .collect(),
            Effect::ReturnToHand { what } => self
                .objs(st, k, what)
                .into_iter()
                .map(|o| Proposed::moving(o, Zone::Hand, MoveCause::Rule))
                .collect(),
            // CR 701.8a
            Effect::Destroy { what } => self
                .objs(st, k, what)
                .into_iter()
                .map(|o| Proposed::moving(o, Zone::Graveyard, MoveCause::Destroy))
                .collect(),
            // CR 104.3e. Resolution can remove its own controller
            // (and thus its own stack object) before it finishes.
            Effect::OpponentsLoseWithout(cards) => self
                .players_apnap(st, k, PlayerRef::EachOpponent)
                .into_iter()
                .filter(|&p| {
                    !st.zones.battlefield.iter().any(|&id| {
                        crate::layers::controller_of(st, id) == p && self.fits(st, id, &cards)
                    })
                })
                .map(|player| Proposed::LoseGame {
                    player,
                    reason: crate::events::LossReason::Effect,
                })
                .collect(),
            Effect::LoseGame { who, at_life } => self
                .players_apnap(st, k, who)
                .into_iter()
                .filter(|&p| at_life.is_none_or(|n| st.player(p).life == n))
                .map(|player| Proposed::LoseGame {
                    player,
                    reason: crate::events::LossReason::Effect,
                })
                .collect(),
            // CR 104.2b. Unlimited range of influence. A direct win
            // does not also produce loss events for other players.
            Effect::WinGame { who } => {
                if let [player] = self.players(st, k, who).as_slice() {
                    execute(st, GameAction::WinGame { player: *player });
                }
                Vec::new()
            }
            Effect::RestartWithLinkedPermanents => {
                self.work.push(Work::RestartGame);
                Vec::new()
            }
            Effect::EndCombatPhase => {
                self.work.push(Work::EndCombatPhase);
                Vec::new()
            }
            Effect::EndTurn { active_may } => {
                if active_may {
                    self.work.push(Work::PlayerMay {
                        k,
                        player: st.turn.active,
                        effect: Box::new(Effect::EndTurn { active_may: false }),
                    });
                } else {
                    self.work.push(Work::EndTurn);
                }
                Vec::new()
            }
            Effect::RedirectCombat => self.eval_redirect_combat(st),
            Effect::ExtraPhases {
                phase,
                after,
                count,
                followed_by_main,
                untap_trigger,
            } => self.eval_extra_phases(
                st,
                k,
                turns::ExtraPhasesPlan {
                    phase,
                    after,
                    count,
                    followed_by_main,
                    untap_trigger,
                },
            ),
            Effect::ControlNextCombat { who } => {
                for player in self.players_apnap(st, k, who) {
                    execute(
                        st,
                        GameAction::ScheduleCombatControl {
                            player,
                            controller: self.controller,
                        },
                    );
                }
                Vec::new()
            }
            Effect::ControlNextTurn { who, extra } => {
                for player in self.players_apnap(st, k, who) {
                    execute(
                        st,
                        GameAction::ScheduleControl {
                            player,
                            controller: self.controller,
                            extra,
                        },
                    );
                }
                Vec::new()
            }
            Effect::ExtraTurns {
                who,
                count,
                special,
            } => self.eval_extra_turns(st, k, who, count, special),
            // CR 609.3, 706.7. There is no planar die in either
            // supported format. Finish the activation normally with
            // no roll and no change to the game's random stream.
            Effect::RollPlanarDie => match st.config.format {
                crate::Format::Constructed | crate::Format::Commander => Vec::new(),
            },
            Effect::RollDice(roll) => self.eval_roll_dice(st, k, roll),
            Effect::PutBelowByRoll(what) => {
                let below = self.amount(st, k, &Amount::Outcome(card_model::Outcome::Roll));
                self.eval_put_into(
                    st,
                    k,
                    changes::PutIntoPlan {
                        what,
                        to: CardDest::LibraryTop,
                        shuffle: false,
                        controller: None,
                        counters: Vec::new(),
                        transformed: false,
                        below,
                        entering: Vec::new(),
                    },
                )
            }
            Effect::ChooseCoinCount {
                min,
                max,
                won,
                lost,
            } => {
                self.work.push(Work::ChooseCoinCount {
                    k,
                    min,
                    max,
                    won,
                    lost,
                });
                Vec::new()
            }
            Effect::FlipForLife => vec![Proposed::StakedFlip {
                k,
                player: self.controller,
                stake: 1,
                doublers: 0,
            }],
            Effect::FlipUntilStop(rewards) => vec![Proposed::FlipUntilStop {
                k,
                player: self.controller,
                rewards,
                doublers: 0,
            }],
            Effect::FlipCoin {
                who,
                count,
                no_call,
                won_or_heads,
                lost_or_tails,
            } => {
                let Some(player) = self.player(st, k, who) else {
                    return Vec::new();
                };
                vec![Proposed::FlipCoins {
                    k,
                    player,
                    count,
                    no_call,
                    won_or_heads,
                    lost_or_tails,
                    doublers: 0,
                }]
            }
            // CR 701.53a, 122.6a. Creation replacements run first,
            // then the entry replacements of each resulting token.
            Effect::Incubate {
                token,
                count,
                who,
                times,
            } => self.eval_incubate(st, k, token, count, who, times),
            Effect::Investigate { token, count, who } => {
                let remaining = self.amount(st, k, &count);
                let players = self.players_apnap(st, k, who);
                if remaining != 0 && !players.is_empty() {
                    self.work.push(Work::Investigate {
                        token: st.catalog.find(&token).expect("validated by card-db"),
                        players,
                        remaining,
                    });
                }
                Vec::new()
            }
            Effect::Endure { what, count } => {
                let count = self.amount(st, k, &count);
                // CR 701.63b. Endure 0 is no action at all.
                if count > 0
                    && let Some(actor) = self.acting_permanent(st, k, what)
                    && st.in_game(actor.last.controller)
                {
                    self.work.push(Work::Endure {
                        object: actor.object,
                        player: actor.last.controller,
                        count,
                    });
                }
                Vec::new()
            }
            Effect::Connive { what, count } => {
                let Some(actor) = self.acting_permanent(st, k, what) else {
                    return Vec::new();
                };
                let count = self.amount(st, k, &count);
                self.connive(st, actor, count)
            }
            Effect::Recruit => {
                let player = self.controller;
                if !st.in_game(player) {
                    return Vec::new();
                }
                self.begin_player_choices(PlayerChoice::Recruit(k), 1, vec![player]);
                vec![Proposed::Draw { player }]
            }
            Effect::ExileExceptConvokerTypes { also } => {
                self.eval_exile_except_convoker_types(st, also)
            }
            Effect::ConniveThenPhase => {
                let remaining = self
                    .targeted_permanents(st, k)
                    .into_iter()
                    .map(|id| ActingPermanent::live(st, id))
                    .collect();
                self.work.push(Work::PhaseTargets { k });
                self.work.push(Work::ConniveOrder { remaining });
                Vec::new()
            }
            Effect::ConniveConvokers => {
                let remaining = self.convokers(st);
                self.work.push(Work::ConniveOrder { remaining });
                Vec::new()
            }
            Effect::Explore { what, count } => {
                let explorer = self.acting_permanent(st, k, what);
                let times = self.amount(st, k, &count);
                if let Some(explorer) = explorer
                    && times > 0
                {
                    self.work.push(Work::Explore {
                        remaining: vec![explorer],
                        times,
                        replaced: false,
                    });
                }
                Vec::new()
            }
            Effect::ExploreAll(filter) => {
                let remaining = self
                    .matching(st, &filter)
                    .into_iter()
                    .map(|id| ActingPermanent::live(st, id))
                    .collect();
                self.work.push(Work::Explore {
                    remaining,
                    times: 1,
                    replaced: false,
                });
                Vec::new()
            }
            Effect::EmpowerJace { token, count } => self.eval_empower_jace(st, k, token, count),
            Effect::Amass {
                token,
                subtype,
                count,
            } => self.eval_amass(st, k, token, subtype, count),
            Effect::GrantCreatedTokens {
                create,
                keywords,
                until_end_of_turn,
            } => {
                self.work.push(Work::GrantCreatedTokens {
                    k,
                    tokens_from: st.next_card_instance,
                    keywords,
                    until_end_of_turn,
                });
                self.work.push(Work::Eval { k, effect: create });
                Vec::new()
            }
            Effect::PayToCopyHost { mana, token } => self.eval_pay_to_copy_host(st, k, mana, token),
            Effect::CreateAuraToken { token, host } => {
                let token = st.catalog.find(&token).expect("validated by card-db");
                let Some(host) = self.obj(st, k, host) else {
                    return Vec::new();
                };
                if !crate::replacement::can_create_attached(st, token, self.controller, host, None)
                {
                    return Vec::new();
                }
                let mut event = Self::tokens(token, self.controller, 1, false, false);
                if let Proposed::CreateTokens { attach_to, .. } = &mut event {
                    *attach_to = Some(Target::Object(host));
                }
                vec![event]
            }
            Effect::CreateSizedToken {
                token,
                count,
                stats,
                who,
                tapped,
                attacking,
            } => {
                // CR 111.3. Fix the values before replacements change
                // the number or kind of tokens being created.
                let stat = |a| self.amount(st, k, a).min(i32::MAX as u32) as i32;
                let pt = (stat(&stats.0), stat(&stats.1));
                let mut events = self.create_tokens(st, k, token, count, who, (tapped, attacking));
                for e in &mut events {
                    if let Proposed::CreateTokens { token_pt, .. } = e {
                        *token_pt = Some(pt);
                    }
                }
                events
            }
            Effect::SearchForExiledCreatures => {
                let mut spec = Self::land_search_spec();
                spec.cards[0].supertypes.push(card_model::Supertype::Basic);
                spec.to = CardDest::Battlefield { tapped: true };
                spec.shuffle = true;
                spec.counts = st
                    .apnap_order()
                    .into_iter()
                    .filter_map(|p| {
                        let count = self.moved_count(st, p, Zone::Exile);
                        (count != 0).then_some((p, count))
                    })
                    .collect();
                if !spec.counts.is_empty() {
                    self.begin_card_choices(spec.counts.iter().map(|&(p, _)| p).collect(), spec);
                }
                Vec::new()
            }
            Effect::CloakForExiled => {
                // CR 608.2e, 731.3. At most one permanent per player,
                // even if multiple component cards are now in exile.
                let mut moves = Vec::new();
                for player in st.apnap_order() {
                    if self.moved_count(st, player, Zone::Exile) != 0
                        && let Some(card) = crate::players::library_top(st, player)
                    {
                        moves.push(self.face_down_entry(
                            st,
                            player,
                            card,
                            card_model::FaceDown::Cloak,
                        ));
                    }
                }
                moves
            }
            Effect::RevealCreaturePerExile => {
                // D-2819. Fix the original controllers and counts now.
                for p in st.apnap_order().into_iter().rev() {
                    for _ in 0..self.moved_count(st, p, Zone::Exile) {
                        self.work.push(Work::RevealCreatureFor(p));
                    }
                }
                Vec::new()
            }
            Effect::TokensForMoved { token, exiled } => {
                // CR 608.2h–i, 614.6. Only count a move to its
                // actual destination. Keep last controllers even for
                // borrowed permanents and tokens awaiting the next SBA.
                let dest = if exiled { Zone::Exile } else { Zone::Graveyard };
                let token = st.catalog.find(&token).expect("validated token");
                st.apnap_order()
                    .into_iter()
                    .filter_map(|player| {
                        let count = self.moved_count(st, player, dest);
                        (count != 0).then(|| Self::tokens(token, player, count, false, false))
                    })
                    .collect()
            }
            Effect::CreateToken { token, count, who } => {
                self.create_tokens(st, k, token, count, who, (false, false))
            }
            Effect::DistributeBenefits { token } => {
                self.work.push(Work::DistributeBenefits {
                    chosen: Vec::new(),
                    token: st.catalog.find(&token).expect("validated token"),
                });
                Vec::new()
            }
            Effect::CreateBlockingToken { token } => {
                let token = st.catalog.find(&token).expect("validated token");
                let mut event = Self::tokens(token, self.controller, 1, false, false);
                if let Proposed::CreateTokens { blocking, .. } = &mut event {
                    *blocking = self.subject;
                }
                vec![event]
            }
            // CR 508.4: tokens put onto the battlefield attacking.
            Effect::CreateAttackingToken {
                token,
                count,
                who,
                tapped,
            } => self.create_tokens(st, k, token, count, who, (tapped, true)),
            // CR 110.5b: "create a tapped token" — it enters tapped.
            Effect::CreateTappedToken { token, count, who } => {
                self.create_tokens(st, k, token, count, who, (true, false))
            }
            Effect::MoveCounters { route, kind, count } => {
                let plan = self.counter_moves(st, k, &route, kind, count);
                if plan.choices.is_empty() {
                    plan.events(self.controller)
                } else {
                    self.work.push(Work::MoveCounters(plan));
                    Vec::new()
                }
            }
            Effect::RemoveAmongForResult { what, kind, then } => {
                self.eval_remove_among(st, k, &what, kind, then)
            }
            Effect::RemoveChosenForResult {
                what,
                exile_owner,
                kind,
                then,
            } => self.eval_remove_chosen_for_result(st, k, what, exile_owner, kind, then),
            Effect::RemoveCountersForPower => {
                if self.x > 0
                    && let Some(object) = self.obj(st, k, ObjRef::Target(0))
                {
                    let before = removable(st, Target::Object(object), None);
                    if !before.is_empty() {
                        self.work.push(Work::PowerFromRemoved { k, object, before });
                        self.queue_effect(
                            k,
                            Effect::RemoveCounters {
                                from: card_model::CounterSubject::Target(0),
                                kind: None,
                                count: Some(Amount::X),
                                up_to: true,
                            },
                        );
                    }
                }
                Vec::new()
            }
            Effect::RemoveForResult {
                from,
                kind,
                count,
                then,
            } => self.eval_remove_for_result(st, k, from, kind, |_| count, then),
            Effect::RemoveAllButForResult { kind, keep, then } => self.eval_remove_for_result(
                st,
                k,
                ObjRef::This,
                kind,
                |n| Some(n.saturating_sub(keep)),
                then,
            ),
            Effect::RemoveCounters {
                from,
                kind,
                count,
                up_to,
            } => self.eval_remove_counters(st, k, from, kind, count, up_to),
            Effect::MarkCounterRecipients { kind, each } => {
                let objects = match each {
                    Some(filter) => self.matching(st, &filter),
                    None => self.objs(st, k, ObjRef::Target(0)),
                };
                let before = objects
                    .iter()
                    .map(|&id| (id, st.object(id).counters_of(kind)))
                    .collect();
                self.work.push(Work::CounterRecipients { kind, before });
                objects
                    .into_iter()
                    .map(|object| Proposed::PutCounters {
                        from_effect: true,
                        by: Some(self.controller),
                        object,
                        kind,
                        count: 1,
                    })
                    .collect()
            }
            Effect::PutCountersPerCreature { what, by } => {
                self.eval_put_counters_per_creature(st, what, by)
            }
            Effect::PutCountersAll {
                what,
                controller,
                by_target,
                kind,
                count,
            } => self.eval_put_counters_all(
                st,
                k,
                counter_effects::PutCountersAllPlan {
                    what,
                    controller,
                    by_target,
                    kind,
                    count,
                },
            ),
            // CR 122.1: counters given to players (CR 614.1a: replaceable).
            Effect::PlayerCounters { who, kind, count } => {
                let players = self.players(st, k, who);
                self.amounts_for(st, k, &count, players)
                    .into_iter()
                    .filter(|(_, count)| *count > 0)
                    .map(|(player, count)| Proposed::PlayerCounters {
                        by: Some(self.controller),
                        player,
                        kind,
                        count,
                    })
                    .collect()
            }
            // CR 701.10e: as many more of each kind as it has now; every kind put at once.
            Effect::DoubleCounters { what, kind } => {
                let objects = self.objs(st, k, what);
                double_counters(st, self.controller, objects, kind)
            }
            Effect::DoubleCountersAll { what, kind } => {
                let objects = self.matching(st, &what);
                double_counters(st, self.controller, objects, kind)
            }
            Effect::DoublePlayerCounters { who, kind } => self
                .players(st, k, who)
                .into_iter()
                .flat_map(|player| {
                    st.player(player)
                        .counters
                        .iter()
                        .filter(|(c, _)| kind.is_none_or(|kind| kind == **c))
                        .map(|(c, n)| Proposed::PlayerCounters {
                            by: Some(self.controller),
                            player,
                            kind: *c,
                            count: *n,
                        })
                        .collect::<Vec<_>>()
                })
                .collect(),
            Effect::ReturnWithTypeCounters => {
                // CR 400.7, 603.7c. Return the remaining cards
                // together, through the normal Aura choices.
                let cause = MoveCause::CreatureAndLoyaltyCounters {
                    source: self.source,
                };
                let moves = self
                    .objs(st, k, ObjRef::Noted)
                    .into_iter()
                    .filter(|&id| {
                        st.object(id).zone == Zone::Exile
                            && crate::copy::is_card(st.object(id))
                            && chars(st, id).is_permanent_type()
                    })
                    .map(|id| Proposed::moving(id, Zone::Battlefield, cause))
                    .collect();
                self.queue_moves(moves);
                Vec::new()
            }
            Effect::ReturnAurasOnCreatures => {
                // CR 303.4f–g. Resolve every attachment choice against
                // the old battlefield before committing any of the moves.
                let moves = st.zones.graveyards[self.controller.index()]
                    .iter()
                    .copied()
                    .filter(|&id| {
                        crate::copy::is_card(st.object(id)) && chars(st, id).has_subtype("Aura")
                    })
                    .map(|id| Proposed::moving(id, Zone::Battlefield, MoveCause::EnchantCreature))
                    .collect();
                self.queue_moves(moves);
                Vec::new()
            }
            Effect::ReturnAnimated {
                at_x,
                power,
                toughness,
            } => self.eval_return_animated(st, k, at_x, power, toughness),
            Effect::ReturnWithCounterIf { as_type, kind }
            | Effect::ReturnTargetWithCounterIf { as_type, kind } => {
                // CR 603.7c, 303.4f. Only this object's return
                // carries the replacement, including any Aura choice.
                let (what, from) = if matches!(effect, Effect::ReturnWithCounterIf { .. }) {
                    (ObjRef::Noted, Zone::Exile)
                } else {
                    (ObjRef::Target(0), Zone::Graveyard)
                };
                if let Some(id) = self.obj(st, k, what)
                    && st.object(id).zone == from
                {
                    let cause = MoveCause::CounterOnEntryIf {
                        as_type,
                        kind,
                        source: self.source,
                    };
                    self.queue_moves(vec![Proposed::moving(id, Zone::Battlefield, cause)]);
                }
                Vec::new()
            }
            Effect::ReturnWithFewerCounters(kind) => {
                // CR 122.6. Use the same entry event for the
                // controller, the counters and the zone change.
                let n = self.facts.amount;
                self.queue_effect(
                    k,
                    Effect::PutInto {
                        what: ObjRef::Noted,
                        to: CardDest::Battlefield { tapped: false },
                        controller: Some(PlayerRef::You),
                        counters: if n > 0 { vec![(kind, n)] } else { Vec::new() },
                        shuffle: false,
                        transformed: false,
                        below: 0,
                        entering: Vec::new(),
                    },
                );
                Vec::new()
            }
            Effect::PutDepartedCounters { what } | Effect::PutSourceCounters { what } => {
                self.eval_deferred_counters(st, k, what, effect)
            }
            Effect::NoteActivationMana => {
                if let (Some(mana), Some(ability), Some(source)) = (
                    self.facts.activation_mana,
                    self.ability,
                    self.obj(st, k, ObjRef::This),
                ) {
                    execute(
                        st,
                        GameAction::RememberManaType {
                            source,
                            ability,
                            mana,
                        },
                    );
                }
                Vec::new()
            }
            Effect::Backup { count, grants } => self.eval_backup(st, k, count, grants),
            Effect::EvolveCounter => {
                let Some(object) = self.obj(st, k, ObjRef::This) else {
                    return Vec::new();
                };
                let kind = card_model::CounterKind::PlusOne;
                self.work.push(Work::AfterEvolve {
                    object,
                    before: st.object(object).counters_of(kind),
                });
                vec![Proposed::PutCounters {
                    from_effect: true,
                    by: Some(self.controller),
                    object,
                    kind,
                    count: 1,
                }]
            }
            Effect::PutCounters { what, kind, count } => {
                let count = self.amount(st, k, &count);
                self.objs(st, k, what)
                    .into_iter()
                    .map(|object| Proposed::PutCounters {
                        from_effect: true,
                        by: Some(self.controller),
                        object,
                        kind,
                        count,
                    })
                    .collect()
            }
            // CR 114.2, 800.4a. Each opponent owns their emblem.
            Effect::EachOpponentEmblem { abilities } => {
                for owner in st.apnap_order() {
                    if owner != self.controller {
                        execute(
                            st,
                            GameAction::CreateEmblem {
                                card: self.card,
                                abilities: abilities.clone(),
                                owner,
                            },
                        );
                    }
                }
                Vec::new()
            }
            // CR 114.2, 608.2b. The recipient controls the emblem.
            Effect::TargetOpponentEmblem { abilities } => {
                if let Some(Target::Player(owner)) = self.target_at(st, k, 0) {
                    execute(
                        st,
                        GameAction::CreateEmblem {
                            card: self.card,
                            abilities,
                            owner,
                        },
                    );
                }
                Vec::new()
            }
            Effect::Emblem { abilities } => {
                execute(
                    st,
                    GameAction::CreateEmblem {
                        card: self.card,
                        abilities,
                        owner: self.controller,
                    },
                );
                Vec::new()
            }
            Effect::ApplyUntil {
                what,
                effects,
                until,
            } => {
                let affected = self.objs(st, k, what);
                self.add_continuous(st, k, affected, effects, false, Some(until));
                Vec::new()
            }
            Effect::ApplyAllUntil {
                affected,
                effects,
                until,
            } => {
                let affected = self.matching(st, &affected);
                self.add_continuous(st, k, affected, effects, false, Some(until));
                Vec::new()
            }
            Effect::CombatLasting { abilities, about }
            | Effect::SourceControlLasting { abilities, about } => {
                self.eval_combat_lasting(st, k, abilities, about, while_controlled)
            }
            Effect::OwnerCastNoted { rule } => self.eval_owner_cast_noted(st, rule),
            Effect::RestrictReturnedName { rule } => self.eval_restrict_returned_name(st, k, rule),
            Effect::ReplaceNextDraw { rule } => self.eval(
                st,
                k,
                Effect::PlayerLasting {
                    abilities: vec![rule],
                    who: PlayerRef::TriggeringPlayer,
                },
            ),
            Effect::PlayerLasting { abilities, who } => {
                self.eval_player_lasting(st, k, abilities, who)
            }
            Effect::ScaleDamageToRecipient { rule }
            | Effect::RestrictDamagedPlayer { rule }
            | Effect::ForbidDamagedLifeGain { rule } => {
                self.eval_damaged_restriction(st, k, rule, effect)
            }
            Effect::Lasting {
                abilities,
                about,
                until_end_of_turn,
                while_source,
                until_your_next_turn,
                until_your_turn_begins,
                until_your_next_end_step,
            } => self.eval_lasting(
                st,
                k,
                lasting::LastingPlan {
                    abilities,
                    about,
                    until_end_of_turn,
                    while_source,
                    until_your_next_turn,
                    until_your_turn_begins,
                    until_your_next_end_step,
                },
            ),
            Effect::Apply {
                what,
                effects,
                until_end_of_turn,
            } => self.eval_apply(st, k, what, effects, until_end_of_turn),
            Effect::PreventNextCounted { to, amount } => {
                self.prevent_next(st, k, to, self.amount(st, k, &amount));
                Vec::new()
            }
            Effect::BargainSearch { max_mana_value } => {
                self.search_face_down(st, self.controller, Work::BargainCast { max_mana_value });
                Vec::new()
            }
            Effect::SearchExilePlay { library } => {
                if let Some(owner) = self.player(st, k, library) {
                    self.search_face_down(
                        st,
                        owner,
                        Work::GrantPrivatePlay {
                            player: self.controller,
                            permission: Default::default(),
                        },
                    );
                }
                Vec::new()
            }
            Effect::NextFlash { spell_type } => self.eval_next_flash(st, spell_type),
            Effect::NextCascade { trigger } | Effect::NextCascadeAndMayPlaneswalk { trigger } => {
                // CR 701.31a. The attack trigger also allows a
                // planeswalk now. No supported format is Planechase.
                let recipient = if matches!(effect, Effect::NextCascadeAndMayPlaneswalk { .. }) {
                    PlayerRef::You
                } else {
                    PlayerRef::Target(0)
                };
                if let Some(player) = self.player(st, k, recipient) {
                    execute(
                        st,
                        GameAction::NextCascade {
                            player,
                            source: self.source,
                            card: self.card,
                            trigger,
                        },
                    );
                }
                Vec::new()
            }
            Effect::NextTapPayment { convoke } => {
                let keyword = if convoke {
                    card_model::Keyword::Convoke
                } else {
                    card_model::Keyword::Improvise
                };
                execute(
                    st,
                    GameAction::NextTapPayment {
                        player: self.controller,
                        grant: crate::state::NextTapPayment {
                            source: self.source,
                            card: self.card,
                            keyword,
                        },
                    },
                );
                Vec::new()
            }
            Effect::ProtectSpell { what } => {
                if let Some(Target::Object(object)) = self.target(st, k, what) {
                    execute(st, GameAction::SetUncounterable { object });
                }
                Vec::new()
            }
            Effect::ProtectNextSpell { types } => {
                execute(
                    st,
                    GameAction::ProtectNextSpell {
                        player: self.controller,
                        types,
                    },
                );
                Vec::new()
            }
            Effect::ReflectNext => {
                self.work.push(Work::ChooseDamageSource(damage_sources(st)));
                Vec::new()
            }
            Effect::PreventNext { to, amount } => {
                self.prevent_next(st, k, to, amount);
                Vec::new()
            }
            Effect::TriggeringPlayerPutsCounters { kind, count } => {
                self.eval_triggering_player_puts_counters(st, k, kind, count)
            }
            Effect::UnattachAndGrant(keyword) => {
                self.work.push(Work::Unattach {
                    host: None,
                    keyword,
                });
                Vec::new()
            }
            Effect::LendEquippedCreature => {
                if let Some(player) = self.player(st, k, PlayerRef::TriggeringPlayer)
                    && let Some(id) = self.obj(st, k, ObjRef::Host)
                    && st.still_there(id)
                    && chars(st, id).is(CardType::Creature)
                {
                    execute(
                        st,
                        GameAction::AddContinuous {
                            source: self.source,
                            controller: player,
                            affected: vec![id],
                            effects: vec![ContinuousEffect::GainControl],
                            until_end_of_turn: true,
                            card: self.card,
                        },
                    );
                    Self::untap_set(st, vec![id]);
                }
                Vec::new()
            }
            Effect::GainGoadedOrSuspected => {
                let affected = crate::frames::combat::goaded_or_suspected(st);
                self.note_permanents(&affected);
                self.add_continuous(
                    st,
                    k,
                    affected,
                    vec![ContinuousEffect::GainControl],
                    true,
                    None,
                );
                Vec::new()
            }
            Effect::GainTargetPlayersCreatures(target) => {
                self.eval_gain_target_players_creatures(st, k, target, None)
            }
            Effect::BorrowOpponentCreatures { attack, sacrifice } => {
                self.eval_gain_target_players_creatures(st, k, 0, Some((attack, sacrifice)))
            }
            Effect::DragonCountersByColor => {
                self.work.push(Work::DragonForColor {
                    index: 0,
                    chosen: Vec::new(),
                });
                Vec::new()
            }
            Effect::TakeFromNeighbor => {
                self.work.push(Work::TakeFromNeighbor);
                Vec::new()
            }
            Effect::GiveControlToNeighbor { right } => {
                // CR 101.4. Turn order walks the seats to the left.
                // Extra turns do not change the seating arrangement.
                let mut others = st
                    .turn_order_from(self.controller)
                    .into_iter()
                    .filter(|p| *p != self.controller);
                let next = if right {
                    others.next_back()
                } else {
                    others.next()
                };
                if let Some(p) = next {
                    self.give_control(st, k, ObjRef::This, p, false);
                }
                Vec::new()
            }
            Effect::GiveTargetPermanent => {
                if let Some(player) = self.player(st, k, PlayerRef::Target(0)) {
                    self.give_control(st, k, ObjRef::Target(1), player, false);
                }
                Vec::new()
            }
            Effect::GiveControlToTarget(target) => {
                if let Some(p) = self.player(st, k, PlayerRef::Target(target)) {
                    self.give_control(st, k, ObjRef::This, p, false);
                }
                Vec::new()
            }
            Effect::GiveControlToTriggeringPlayer | Effect::LendToTriggeringPlayer => {
                if let Some(p) = self.player(st, k, PlayerRef::TriggeringPlayer) {
                    self.give_control(
                        st,
                        k,
                        ObjRef::This,
                        p,
                        matches!(effect, Effect::LendToTriggeringPlayer),
                    );
                }
                Vec::new()
            }
            Effect::RestrictHighestLifeBlocks { rule } => {
                self.work.push(Work::ChooseHighestLife { k, rule });
                Vec::new()
            }
            Effect::ExtraLoyaltyUses(count) => self.eval_extra_loyalty_uses(st, count),
            Effect::DamageChosenCreatureOrPlayer(kind) => {
                self.work.push(Work::ChooseDamageRecipient {
                    opponent: None,
                    amount: self.amount(st, k, &Amount::CountersOnThis(kind)),
                });
                Vec::new()
            }
            Effect::AttackRandomNewOpponent => {
                // CR 608.2i, 508.1d. Test the original object in this
                // controller's last combat. Legality is checked later.
                let mut opponents = st.opponents(self.controller);
                if let Some(attacks) = st.turn.last_combat.get(&self.controller) {
                    opponents.retain(|&p| !attacks.contains(&(self.source, p)));
                }
                if opponents.is_empty() {
                    self.queue_effect(k, Effect::Tap { what: ObjRef::This });
                } else {
                    let crate::actions::ActionResult::Random(i) = execute(
                        st,
                        GameAction::Random {
                            below: opponents.len() as u32,
                        },
                    ) else {
                        unreachable!("random opponent")
                    };
                    execute(
                        st,
                        GameAction::RequireCombatAttack {
                            object: self.source,
                            player: opponents[i as usize],
                        },
                    );
                }
                Vec::new()
            }
            Effect::DamageRandomOpponentOrWalker(value) => {
                // D-1783. More planeswalkers do not increase a player's
                // chance of being picked. Roll only on resolution.
                let opponents = st.opponents(self.controller);
                if !opponents.is_empty() {
                    let crate::actions::ActionResult::Random(i) = execute(
                        st,
                        GameAction::Random {
                            below: opponents.len() as u32,
                        },
                    ) else {
                        unreachable!("random opponent")
                    };
                    self.work.push(Work::ChooseDamageRecipient {
                        opponent: Some(opponents[i as usize]),
                        amount: self.amount(st, k, &value),
                    });
                }
                Vec::new()
            }
            Effect::Clash {
                with,
                won,
                otherwise,
            } => {
                if let Some(with) = with {
                    if let Some(opponent) = self.player(st, k, with) {
                        self.begin_clash(st, k, opponent, won, otherwise);
                    }
                } else {
                    self.work.push(Work::ChooseClasher { k, won, otherwise });
                }
                Vec::new()
            }
            Effect::ChooseOpponent(action) => {
                // CR 701.24c–d. A miss still shuffles the library.
                if action == card_model::OpponentAction::ShuffleNotedExile
                    && self.findable_noted(st).is_empty()
                {
                    self.work.push(Work::Shuffle {
                        players: vec![self.controller],
                    });
                } else {
                    self.work.push(Work::ChooseOpponent { k, action });
                }
                Vec::new()
            }
            Effect::EachPlayer(EachPlayerAction::Draw(n)) => st
                .apnap_order()
                .into_iter()
                .filter_map(|player| Proposed::draws(player, n))
                .collect(),
            Effect::EachPlayer(action) => {
                let (choice, n) = match action {
                    EachPlayerAction::Discard(n) => (PlayerChoice::Discard, n),
                    EachPlayerAction::SacrificeCreature(n) => (
                        PlayerChoice::Sacrifice(Box::new(card_model::Selector {
                            types: vec![CardType::Creature],
                            ..Default::default()
                        })),
                        n,
                    ),
                    EachPlayerAction::Draw(_) => unreachable!("handled above"),
                };
                self.begin_player_choices(choice, n, st.apnap_order());
                Vec::new()
            }
            Effect::ChooseCountersFromExile {
                what,
                kind,
                measure,
                optional,
            } => {
                let count = self.amount(st, k, &Amount::NotedTotal(measure));
                if count > 0 {
                    let pool = self.matching(st, &what);
                    self.work.push(Work::CounterRecipient {
                        by: None,
                        pool,
                        kind,
                        count,
                        optional,
                    });
                }
                Vec::new()
            }
            Effect::ChooseForCombat { what, rule } => {
                let pool = self.matching(st, &what);
                if !pool.is_empty() && st.in_game(self.controller) {
                    self.work.push(Work::ChooseForCombat { pool, rule });
                }
                Vec::new()
            }
            Effect::ChooseDamageRedirect { what, rule } => {
                let pool = self.matching(st, &what);
                if !pool.is_empty() && st.in_game(self.controller) {
                    self.work.push(Work::ChooseDamageRedirect { pool, rule });
                }
                Vec::new()
            }
            Effect::ChooseWeakerAttackerForKeywords(keywords) => {
                self.eval_choose_weaker_attacker(st, k, keywords)
            }
            Effect::ChooseForKeywords { what, keywords } => {
                let pool = self.matching(st, &what);
                if !pool.is_empty() && st.in_game(self.controller) {
                    self.work
                        .push(Work::ChooseForKeywords { k, pool, keywords });
                }
                Vec::new()
            }
            Effect::Bolster(n) => self.eval_bolster(st, k, n),
            Effect::ChooseCounterRecipients {
                what,
                kind,
                count,
                limit,
            } => {
                let pool = self.matching(st, &what);
                self.work.push(Work::ChooseCounterRecipients {
                    pool,
                    kind,
                    count,
                    limit,
                });
                Vec::new()
            }
            Effect::ChooseCounterRecipient {
                what,
                kind,
                count,
                optional,
            } => {
                let pool = self.matching(st, &what);
                self.work.push(Work::CounterRecipient {
                    by: None,
                    pool,
                    kind,
                    count,
                    optional,
                });
                Vec::new()
            }
            Effect::ChooseTurnUp { what, optional } => {
                self.work.push(Work::ChooseTurnUp {
                    what: Box::new(what),
                    optional,
                });
                Vec::new()
            }
            Effect::TurnFaceDown { what, how } => {
                if let Some(object) = self.obj(st, k, what)
                    && st.object(object).zone == Zone::Battlefield
                    && st.object(object).face_down.is_none()
                {
                    execute(st, GameAction::FaceDown { object, how });
                }
                Vec::new()
            }
            Effect::FaceDownLibraryEntry { count, how } => {
                self.eval_face_down_library_entry(st, count, how)
            }
            Effect::TurnFaceUp {
                what,
                reveal_creature,
            } => self.eval_turn_face_up(st, k, what, reveal_creature),
            // CR 701.27a,d,g. Fix the matching set before transforming
            // any of them, without giving priority between the changes.
            Effect::TransformMatching { what, choose_one } => {
                let options = self.transform_options(st, &what);
                if choose_one && options.len() > 1 {
                    self.work.push(Work::TransformChoice { options });
                } else if !options.is_empty() {
                    execute(st, GameAction::TransformTogether(options));
                }
                Vec::new()
            }
            Effect::TransformAny(what) => {
                let options = self.transform_options(st, &what);
                if !options.is_empty() {
                    self.work.push(Work::TransformAny { options });
                }
                Vec::new()
            }
            // CR 608.2h. The subject is the specific Equipment
            // unattached during payment. Use its last known
            // characteristics for damage and only return a live object.
            Effect::UnattachedDamageAndReturn(n) => {
                self.queue_effect(
                    k,
                    Effect::ReturnToHand {
                        what: ObjRef::Triggering,
                    },
                );
                self.queue_effect(
                    k,
                    Effect::DealDamage {
                        to: TargetRef::Target(0),
                        amount: Amount::Fixed(n),
                        by: DamageBy::Triggering,
                    },
                );
                Vec::new()
            }
            Effect::ChangeTypeWord { to } => {
                if let Some(object) = self.obj(st, k, ObjRef::Target(0))
                    && st.in_game(self.controller)
                {
                    self.work.push(Work::TypeWord { object, to });
                }
                Vec::new()
            }
            Effect::Unattach { what } => {
                if let Some(object) = self.obj(st, k, what)
                    && st.object(object).attached_to.is_some()
                {
                    execute(st, GameAction::Unattach { object });
                }
                Vec::new()
            }
            Effect::Transform { what } => {
                if let Some(object) = self.obj(st, k, what)
                    && can_transform(st, object)
                    && !self.transformed_since(st, object)
                {
                    execute(st, GameAction::Transform { object });
                }
                Vec::new()
            }
            // CR 608.2d, 701.26a–b. No action is legal in both directions.
            // Check now, since a response can have changed the target.
            Effect::TapOrUntap { what } => {
                if let Some(object) = self.obj(st, k, what) {
                    let cause = crate::events::TapCause::Effect;
                    let action = if st.object(object).tapped {
                        GameAction::Untap { object, cause }
                    } else {
                        GameAction::TapByEffect {
                            player: self.controller,
                            objects: vec![object],
                        }
                    };
                    execute(st, action);
                }
                Vec::new()
            }
            Effect::TapTargetsByControl { untap_yours } => {
                self.eval_tap_targets_by_control(st, k, untap_yours)
            }
            Effect::Tap { what } => {
                let objects = self.objs(st, k, what);
                Self::tap_together(st, objects, Some(self.controller));
                Vec::new()
            }
            Effect::Untap { what } => {
                let objects = self.objs(st, k, what);
                Self::untap_set(st, objects);
                Vec::new()
            }
            Effect::OwnersChooseLibraryEnds(sel) => self.eval_owners_choose_library_ends(st, sel),
            Effect::TradeControlForTurn {
                player,
                what,
                haste,
            } => self.eval_trade_control_for_turn(st, k, player, what, haste),
            Effect::TapControlled {
                player,
                what,
                action,
            } => {
                if let Some(who) = self.player(st, k, PlayerRef::Target(player)) {
                    let mut objects = self.matching(st, &what);
                    objects.retain(|&id| {
                        let p = crate::layers::controller_of(st, id);
                        p == who
                            || action == card_model::TapAction::UntapBoth && p == self.controller
                    });
                    match action {
                        card_model::TapAction::Tap => self.tap_set(st, objects),
                        card_model::TapAction::Untap
                        | card_model::TapAction::ControllerUntaps
                        | card_model::TapAction::UntapBoth => Self::untap_set(st, objects),
                    }
                }
                Vec::new()
            }
            Effect::TapTriggeringPlayersGroup(sel) => {
                if let Some(player) = self.player(st, k, PlayerRef::TriggeringPlayer) {
                    let mut objects = self.matching(st, &sel);
                    objects.retain(|&id| crate::layers::controller_of(st, id) == player);
                    self.tap_set(st, objects);
                }
                Vec::new()
            }
            Effect::TapAll(sel) => {
                let objects = self.matching(st, &sel);
                self.tap_set(st, objects);
                Vec::new()
            }
            Effect::UntapAll(sel) => {
                let objects = self.matching(st, &sel);
                Self::untap_set(st, objects);
                Vec::new()
            }
            Effect::UntapDeclared(sel) => {
                let mut objects = self.matching(st, &sel);
                objects.retain(|id| {
                    st.players
                        .iter()
                        .any(|p| p.attackers_declared_this_turn.contains(id))
                });
                Self::untap_set(st, objects);
                Vec::new()
            }
            Effect::UntapIncludingSource(sel) => {
                let mut objects = self.matching(st, &sel);
                if st.zones.battlefield.contains(&self.source) && !objects.contains(&self.source) {
                    objects.push(self.source);
                }
                Self::untap_set(st, objects);
                Vec::new()
            }
            // CR 701.9a. Use the hidden hand choice so zero,
            // intermediate and full selections all resolve as
            // one group of actual discards.
            Effect::DiscardUpTo { limit } => self.eval_discard_up_to(st, k, limit),
            // A plain discard: each player chooses among their whole hand.
            Effect::Discard {
                who,
                amount,
                cards,
                by: card_model::Picker::Owner,
                shown: card_model::HandShown::No,
                unless,
            } if cards.is_empty() => self.eval_owner_discard(st, k, who, amount, unless),
            // D-117: only some cards may be discarded, another player picks them from the
            // hand revealed or looked at, or they are picked at random: the hidden-zone
            // choice of `Work::ChooseCards`, whose chosen cards are discarded.
            Effect::Discard {
                who,
                amount,
                cards,
                by,
                shown,
                // (Validated: only on a plain discard.)
                unless: _,
            } => self.eval_discard(
                st,
                k,
                discard::DiscardPlan {
                    who,
                    amount,
                    cards,
                    by,
                    shown,
                },
            ),
            Effect::DiscardHand { who, cards, reveal } => {
                self.eval_discard_hand(st, k, who, cards, reveal)
            }
            Effect::GoadWhileCounter { kind, rules } => {
                if let [id] = self.findable_noted(st)[..]
                    && st.object(id).zone == Zone::Battlefield
                    && st.object(id).counters_of(kind) > 0
                {
                    self.rules_on_permanent(st, id, &rules, false, Some(kind));
                }
                Vec::new()
            }
            effect @ (Effect::KeepByType(_) | Effect::KeepCreatureWithVow { .. }) => {
                self.eval_keep_by_type(st, effect)
            }
            // CR 701.21a, 101.4 (2026-11-06). One pass over the
            // battlefield, one simultaneous batch without choices.
            Effect::Blight { who, count } => {
                // CR 101.4. The active player can be one of the
                // opponents of the ability's controller.
                let affected = self.players(st, k, who);
                let order = st
                    .apnap_order()
                    .into_iter()
                    .filter(|p| affected.contains(p))
                    .collect();
                self.begin_player_choices(PlayerChoice::Blight(count), 1, order);
                Vec::new()
            }
            Effect::EachMayChoose(rule) => {
                let order = match &rule {
                    PermanentChoice::MustDestroyOthers(_) => {
                        st.turn_order_from(st.next_in_turn_order(self.controller))
                    }
                    PermanentChoice::DestroyOthers(_) | PermanentChoice::ExileOpposing { .. } => {
                        st.turn_order_from(self.controller)
                    }
                    PermanentChoice::PutCounters { .. }
                    | PermanentChoice::CountersWithProtection { .. }
                    | PermanentChoice::CountersWithAttackRestriction { .. } => st.apnap_order(),
                };
                self.begin_player_choices(PlayerChoice::MayChoose(rule), 1, order);
                Vec::new()
            }
            Effect::PayXLifeToKeep(kind) => {
                self.begin_player_choices(
                    PlayerChoice::PayLifeToKeep { kind, life: self.x },
                    0,
                    st.apnap_order(),
                );
                Vec::new()
            }
            Effect::KeepSome(spec) => {
                let order = if spec.rest == card_model::RemainingAction::EventPlayerSacrifice {
                    self.players(st, k, PlayerRef::TriggeringPlayer)
                } else if spec.each {
                    st.apnap_order()
                } else {
                    vec![self.controller]
                };
                self.begin_player_choices(
                    PlayerChoice::KeepSome(spec),
                    u32::from(spec.count),
                    order,
                );
                Vec::new()
            }
            Effect::SacrificeAll(cards) => st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| self.fits(st, id, &cards))
                .map(|id| Proposed::moving(id, Zone::Graveyard, MoveCause::Sacrifice))
                .collect(),
            Effect::RecoverRandomGraveyard => {
                // CR 608.2h. Pick once before testing the type. A
                // prohibited entry cannot switch to the hand branch.
                let pool = st.zones.graveyards[self.controller.index()].clone();
                if let Some(&id) = crate::actions::pick_at_random(st, pool, 1).first() {
                    if chars(st, id).is(CardType::Creature) {
                        self.return_targets(vec![id], Some(self.controller), &[], None, false);
                    } else {
                        return vec![Proposed::moving(id, Zone::Hand, MoveCause::Rule)];
                    }
                }
                Vec::new()
            }
            Effect::RandomHandCard { who, private } => {
                self.eval_random_hand_card(st, k, who, private)
            }
            Effect::LookAt { who, top } => self.eval_look_at(st, k, who, top),
            Effect::Soulbond => {
                self.work.push(Work::Soulbond);
                Vec::new()
            }
            Effect::Fabricate(count) => {
                self.work.push(Work::Fabricate { k, count });
                Vec::new()
            }
            Effect::Exploit => {
                self.begin_player_choices(PlayerChoice::Exploit, 1, vec![self.controller]);
                Vec::new()
            }
            Effect::MatchingSacrifices {
                types,
                life_loss,
                draw,
            } => {
                self.work.push(Work::OfferMatchingSacrifices {
                    k,
                    start: self.noted.len(),
                    life_loss,
                    draw,
                });
                self.offer_sacrifices(k, PlayerRef::You, types);
                Vec::new()
            }
            Effect::DamageByExiledPower => {
                // CR 608.2h. One exiled permanent per opponent. The
                // controller and power come from before anyone moved,
                // even if several component cards reached exile.
                self.players_apnap(st, k, PlayerRef::EachOpponent)
                    .into_iter()
                    .filter_map(|player| {
                        let power = self
                            .noted
                            .iter()
                            .filter_map(|n| n.before.as_ref())
                            .find(|c| c.controller == player)?
                            .power?;
                        (power > 0)
                            .then(|| self.damage(st, DamageTarget::Player(player), power as u32))
                    })
                    .collect()
            }
            Effect::ReturnOpponentsGreatestManaCreatures
            | Effect::OpponentsExileStrongest
            | Effect::OpponentsSacrificeStrongest
            | Effect::OpponentsWhoLostLifeSacrificeStrongest
            | Effect::DefendingPlayerSacrificesWeakest
            | Effect::TargetedSacrificeStrongest => self.eval_creature_extreme(st, k, effect),
            Effect::SacrificeChoice {
                who,
                cards,
                amount,
                up_to,
                greatest_mana_value,
            } => self.eval_sacrifice_choice(
                st,
                k,
                sacrifice::SacrificeChoicePlan {
                    who,
                    cards,
                    amount,
                    up_to,
                    greatest_mana_value,
                },
            ),
            Effect::DoubleSpellX => {
                if let Some(object) = self.subject {
                    execute(st, GameAction::DoubleSpellX { object });
                }
                Vec::new()
            }
            Effect::Vote(rule) => {
                if let Some(voting) = vote::Voting::new(st, k, self.controller, rule) {
                    self.work.push(Work::Voting(Box::new(voting)));
                }
                Vec::new()
            }
            Effect::DiscardOrSacrificeWithDefender => {
                let defender = self.current_or_last_defender(st);
                let order = st
                    .apnap_order()
                    .into_iter()
                    .filter(|p| *p == self.controller || Some(*p) == defender)
                    .collect();
                self.begin_player_choices(PlayerChoice::DiscardOrSacrifice, 1, order);
                Vec::new()
            }
            Effect::OpponentsExileHandOrPermanent => {
                self.begin_player_choices(
                    PlayerChoice::ExileHandOrPermanent,
                    1,
                    self.players_apnap(st, k, PlayerRef::EachOpponent),
                );
                Vec::new()
            }
            Effect::SacrificeToTap { what, gain, draw } => {
                self.eval_sacrifice_to_tap(st, k, what, gain, draw)
            }
            Effect::OpponentsSacrificeOrDiscard(cards) => {
                self.eval_opponents_sacrifice_or_discard(st, k, cards)
            }
            Effect::TokenUnlessSacrifice { token } => {
                let token = st.catalog.find(&token).expect("validated by card-db");
                self.begin_player_choices(
                    PlayerChoice::SacrificeForToken(token),
                    1,
                    self.players_apnap(st, k, PlayerRef::EachOpponent),
                );
                Vec::new()
            }
            Effect::OpponentsSacrificeOrLose { what, amount } => {
                self.begin_player_choices(
                    PlayerChoice::SacrificeOrLose {
                        k,
                        what: Box::new(what),
                        life: Box::new(amount),
                    },
                    1,
                    self.players_apnap(st, k, PlayerRef::EachOpponent),
                );
                Vec::new()
            }
            Effect::OpponentsDiscardOrLose { cards, life } => {
                self.begin_player_choices(
                    PlayerChoice::DiscardOrLose { life },
                    cards,
                    self.players_apnap(st, k, PlayerRef::EachOpponent),
                );
                Vec::new()
            }
            Effect::DiscardOrSacrificeToDraw { what, count } => {
                self.work
                    .push(Work::DiscardOrSacrificeToDraw { k, what, count });
                Vec::new()
            }
            Effect::DrawUnlessPayment { who, life } => {
                if let Some(player) = self.player(st, k, who) {
                    self.work.push(Work::DrawUnlessPayment { k, player, life });
                }
                Vec::new()
            }
            Effect::RepeatedPayments { life }
            | Effect::PaymentsPerCounter { life, .. }
            | Effect::LossUnlessPayment { life, .. } => {
                self.eval_repeated_payments(st, k, life, effect)
            }
            Effect::Sacrifice { who, what, amount } => {
                let order = self.players_apnap(st, k, who);
                let what = Box::new(what);
                let (choice, n) = if amount.per_player() {
                    let counts = order
                        .iter()
                        .map(|&p| self.amount_for(st, k, &amount, p))
                        .collect();
                    (PlayerChoice::SacrificeByPlayer { what, counts }, 0)
                } else {
                    (PlayerChoice::Sacrifice(what), self.amount(st, k, &amount))
                };
                self.begin_player_choices(choice, n, order);
                Vec::new()
            }
            // CR 702.151a. The unattach activation has no target
            // and only checks the source's identity on resolution.
            Effect::Reconfigure { target } => {
                if let Some(i) = target {
                    let what = self.obj(st, k, ObjRef::This).into_iter().collect();
                    self.push_attach(st, k, what, ObjRef::Target(i));
                } else if st.objects.get(&self.source).is_some_and(|o| {
                    o.zone == Zone::Battlefield
                        && (o.attached_to.is_some() || o.attached_player.is_some())
                }) {
                    execute(
                        st,
                        GameAction::Unattach {
                            object: self.source,
                        },
                    );
                }
                Vec::new()
            }
            // CR 701.3 / 702.6a: attach this permanent (an Equipment, an Aura) to the object
            // (D-114: `Work::Attach`).
            Effect::AttachAny {
                target,
                auras,
                equipment,
            } => {
                match self.target(st, k, TargetRef::Target(target)) {
                    Some(Target::Object(host)) => self.work.push(Work::AttachAny {
                        host,
                        auras,
                        equipment,
                    }),
                    Some(Target::Player(player)) if auras => {
                        self.work.push(Work::AttachPlayerAuras { player });
                    }
                    _ => {}
                }
                Vec::new()
            }
            Effect::AttachEquipmentToChosen(filter) => {
                let hosts = self.matching(st, &filter);
                self.work.push(Work::ChooseEquipmentBearer(hosts));
                Vec::new()
            }
            Effect::AttachAllControlledEquipment => {
                if let Some(host) = self.obj(st, k, ObjRef::This) {
                    self.work.push(Work::AttachAllControlledEquipment { host });
                }
                Vec::new()
            }
            Effect::ReassignAttachments => {
                let remaining = st
                    .zones
                    .battlefield
                    .iter()
                    .rev()
                    .copied()
                    .filter(|&id| {
                        let c = chars(st, id);
                        c.controller == self.controller
                            && (c.has_subtype("Aura") || c.has_subtype("Equipment"))
                    })
                    .collect();
                self.work.push(Work::AssignAttachments {
                    remaining,
                    chosen: Vec::new(),
                });
                Vec::new()
            }
            // CR 608.2d, 701.3 (2026-11-06). Re-evaluate the hosts
            // after prior instructions, including their replacement effects.
            Effect::AttachToControlledCreature => {
                if let Some(id) = self.obj(st, k, ObjRef::This) {
                    let hosts = st
                        .zones
                        .battlefield
                        .iter()
                        .copied()
                        .filter(|&host| {
                            let c = chars(st, host);
                            c.controller == self.controller && c.is(CardType::Creature)
                        })
                        .collect();
                    self.work.push(Work::Attach {
                        what: vec![id],
                        hosts,
                        chooser: Some(self.controller),
                    });
                }
                Vec::new()
            }
            Effect::AttachToAnotherOpponent => self.eval_attach_to_another_opponent(st, k),
            Effect::AttachNotedEquipment(kind) => {
                let hosts = st
                    .zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|&id| {
                        let c = chars(st, id);
                        c.controller == self.controller
                            && c.is(CardType::Creature)
                            && c.has_subtype(&kind)
                    })
                    .collect();
                self.work.push(Work::AttachNotedEquipment {
                    hosts,
                    equipment: None,
                });
                Vec::new()
            }
            Effect::AttachOneEquipment {
                to,
                from_source,
                optional,
            } => self.eval_attach_one_equipment(st, k, to, from_source, optional),
            Effect::ReturnOneDealer(paid) => {
                self.work.push(Work::ReturnOneDealer { k, paid });
                Vec::new()
            }
            Effect::SacrificeDealerForKin => {
                self.work.push(Work::SacrificeDealerForKin(None));
                Vec::new()
            }
            Effect::EquipPlaneswalker => {
                if let (Some(id), Some(host)) = (
                    self.obj(st, k, ObjRef::This),
                    self.obj(st, k, ObjRef::Target(0)),
                ) {
                    self.work.push(Work::EquipPlaneswalker {
                        equipment: id,
                        host,
                    });
                }
                Vec::new()
            }
            Effect::AttachThis { to } => {
                let what = self.obj(st, k, ObjRef::This).into_iter().collect();
                self.push_attach(st, k, what, to);
                Vec::new()
            }
            // CR 701.3: attach each of these to the object (D-114).
            Effect::Attach { what, to } => {
                let what = self
                    .objs(st, k, what)
                    .into_iter()
                    .filter(|id| {
                        st.objects
                            .get(id)
                            .is_some_and(|o| o.zone == Zone::Battlefield)
                    })
                    .collect();
                self.push_attach(st, k, what, to);
                Vec::new()
            }
            Effect::Ninjutsu => self.eval_ninjutsu(st),
            // CR 702.128–129. The original card left the graveyard
            // to pay for this activation. Only printed single-face
            // graveyard abilities are compiled.
            Effect::Embalm | Effect::EmbalmAtManaCost | Effect::Eternalize => {
                let eternalize = matches!(effect, Effect::Eternalize);
                let model = self.graveyard_copy(st);
                let card = model.card;
                let values = model.with(card, &crate::copy::zombie_exceptions(eternalize));
                let mut event =
                    self.copies(values, 1, Vec::new(), (false, false), self.controller, None);
                if let Proposed::CreateTokens { copy: Some(c), .. } = &mut event {
                    c.embalmed = !eternalize;
                }
                vec![event]
            }
            Effect::Encore => self.eval_encore(st),
            Effect::CreateAttackersPerOpponent {
                token,
                count,
                tapped,
                assignment,
            } => self.eval_create_attackers_per_opponent(st, k, token, count, tapped, assignment),
            Effect::Myriad => {
                self.work.push(Work::Myriad);
                Vec::new()
            }
            // CR 111.12, 608.2h. A specific source or triggering
            // permanent can still be copied using its last known
            // values. Never fall back for an illegal target.
            Effect::CopyPermanent {
                what,
                count,
                except,
                gains,
                tapped,
                attacking,
            } => self.eval_copy_permanent(
                st,
                k,
                token_effects::CopyPermanentPlan {
                    what,
                    count,
                    except,
                    gains,
                    tapped,
                    attacking,
                },
            ),
            Effect::CopyMatching {
                affected,
                target,
                optional,
                exclude_target,
                except,
                until_end_of_turn,
            } => self.eval_copy_matching(
                st,
                k,
                token_effects::CopyMatchingPlan {
                    affected,
                    target,
                    optional,
                    exclude_target,
                    except,
                    until_end_of_turn,
                },
            ),
            // CR 608.2b, 608.2h, 707.2. A departed spell is still
            // the model. The targeted recipient must remain legal.
            Effect::BecomeCastSpell => {
                if let Some(object) = self.obj(st, k, ObjRef::Target(0))
                    && let Some((_, Some(spell))) =
                        self.subject.and_then(|id| st.stack_with_lki(id))
                {
                    let mut values = crate::copy::of_object(&st.catalog, spell);
                    values.faces = false;
                    execute(
                        st,
                        GameAction::BecomeCopy {
                            object,
                            origin: self.object,
                            values,
                            until_end_of_turn: true,
                        },
                    );
                }
                Vec::new()
            }
            // CR 707.4. The same permanent changes its copiable values.
            Effect::BecomeCopy {
                recipient,
                what,
                except,
                keep_ability,
                until_end_of_turn,
            } => self.eval_become_copy(
                st,
                k,
                token_effects::BecomeCopyPlan {
                    recipient,
                    what,
                    except,
                    keep_ability,
                    end: crate::copy::CopyEnd::Ordinary { until_end_of_turn },
                },
            ),
            Effect::BecomeCopyUntilYourTurn { except } => self.eval_become_copy(
                st,
                k,
                token_effects::BecomeCopyPlan {
                    recipient: None,
                    what: ObjRef::Target(0),
                    except,
                    keep_ability: false,
                    end: crate::copy::CopyEnd::NextTurn(self.controller),
                },
            ),
            // CR 701.21a: a player can sacrifice only a permanent they control. "Its
            // controller sacrifices it" (CR 702.74a): whoever that is now.
            // CR 701.21a: only what its controller controls.
            // CR 701.20: each player reveals cards from the top of their library until they
            // reveal `count` matching cards (or run out); the found cards are put where they
            // go first, then the rest (Forge's DigUntilEffect).
            Effect::DigUntil {
                who,
                until,
                share_target_type,
                share_dying_creature_type,
                gain_control,
                count,
                on_decline,
                found_to,
                rest_to,
                rest_random,
                shuffle,
            } => self.eval_dig_until(
                st,
                k,
                dig::DigUntilPlan {
                    who,
                    until,
                    share_target_type,
                    share_dying_creature_type,
                    gain_control,
                    count,
                    on_decline,
                    found_to,
                    rest_to,
                    rest_random,
                    shuffle,
                },
            ),
            Effect::RevealAndCounterMatch
            | Effect::RevealTopForDraw(_)
            | Effect::RevealCreatureForLife => self.eval_reveal_spell(st, effect),
            // CR 701.6a: counter the spell or ability that made this trigger (ward), if it is
            // still on the stack: a spell goes to its owner's graveyard, an ability is
            // removed from the stack.
            Effect::CounterIt { what } => {
                let it = match what {
                    ObjRef::Triggering => self.subject,
                    _ => None,
                };
                it.map_or_else(Vec::new, |id| {
                    counter_on_stack(st, id, CardDest::Graveyard, self.controller, self.object)
                })
            }
            Effect::OfferSpellCopies => {
                if let Some(original) = self.copy_original(st, k, ObjRef::Target(0)) {
                    let pending = st
                        .apnap_order()
                        .into_iter()
                        .rev()
                        .filter(|p| *p != self.controller)
                        .collect();
                    self.work.push(Work::OfferSpellCopies {
                        original,
                        pending,
                        accepted: 0,
                    });
                }
                Vec::new()
            }
            Effect::CopyControlledStack { abilities } => {
                // CR 608.2c,h. Do not include copies of this instruction
                // in its own snapshot. Other instances of the trigger
                // and earlier copies on the stack are eligible.
                let originals = st
                    .stack
                    .iter()
                    .filter(|so| {
                        so.controller == self.controller
                            && so.is_ability() == abilities
                            && Some(so.id) != self.object
                    })
                    .map(|so| so.id)
                    .collect();
                self.order_stack_copies(st, originals, 1);
                Vec::new()
            }
            Effect::CopyTargetedSpells => {
                // D-1522. Only targets still legal as resolution began.
                let originals = (0..self.targets[k].len())
                    .filter_map(|i| match self.target_at(st, k, i)? {
                        Target::Object(id) => Some(id),
                        _ => None,
                    })
                    .collect();
                self.order_stack_copies(st, originals, 1);
                Vec::new()
            }
            Effect::CopySpellTargetingSource => {
                if let Some(original) = self.spell_copy_targeting_source(st) {
                    self.work.push(Work::OrderCopies {
                        original,
                        controller: self.controller,
                        targets: vec![self.source],
                    });
                }
                Vec::new()
            }
            Effect::CopySpellForEach {
                affected,
                by_caster,
            } => self.eval_copy_spell_for_each(st, affected, by_caster),
            copy @ (Effect::CopySpell { .. } | Effect::CopySpellWithHaste) => {
                self.queue_copy(st, k, copy, None);
                Vec::new()
            }
            // CR 701.21a. A different player gaining control in
            // response cannot be forced to sacrifice it instead.
            Effect::TriggeringPlayerSacrifices => self
                .obj(st, k, ObjRef::Triggering)
                .filter(|&id| self.facts.player == Some(crate::layers::controller_of(st, id)))
                .map(|id| Proposed::moving(id, Zone::Graveyard, MoveCause::Sacrifice))
                .into_iter()
                .collect(),
            e @ (Effect::SacrificeIt { what } | Effect::ControllerSacrifices { what }) => self
                .objs(st, k, what)
                .into_iter()
                .filter(|&o| {
                    st.objects
                        .get(&o)
                        .is_some_and(|x| x.zone == Zone::Battlefield)
                        && (matches!(e, Effect::ControllerSacrifices { .. })
                            || crate::layers::controller_of(st, o) == self.controller)
                })
                .map(|o| Proposed::moving(o, Zone::Graveyard, MoveCause::Sacrifice))
                .collect(),
            e @ (Effect::SacrificeThis | Effect::ControllerSacrificesThis) => {
                let mine = st
                    .objects
                    .get(&self.source)
                    .is_some_and(|o| o.zone == Zone::Battlefield)
                    && (matches!(e, Effect::ControllerSacrificesThis)
                        || crate::layers::controller_of(st, self.source) == self.controller);
                if mine {
                    vec![Proposed::moving(
                        self.source,
                        Zone::Graveyard,
                        MoveCause::Sacrifice,
                    )]
                } else {
                    Vec::new()
                }
            }
            Effect::ChooseCards {
                who,
                from,
                cards,
                count,
                must,
                to,
                reveal,
                shuffle,
                optional,
                share_land_type,
                selection,
                by,
                shown,
                from_all,
                gain_control,
                search_also,
            } => self.eval_choose_cards(
                st,
                k,
                search::ChooseCardsPlan {
                    who,
                    from,
                    cards,
                    count,
                    must,
                    to,
                    reveal,
                    shuffle,
                    optional,
                    share_land_type,
                    selection,
                    by,
                    shown,
                    from_all,
                    gain_control,
                    search_also,
                },
            ),
            // CR 118.12, 608.2b. Neither illegal target can
            // participate in the required transfer.
            Effect::IfDone { first, then } if matches!(*first, Effect::GiveTargetPermanent) => {
                if let Some(p) = self.player(st, k, PlayerRef::Target(0))
                    && self.obj(st, k, ObjRef::Target(1)).is_some()
                {
                    self.give_control(st, k, ObjRef::Target(1), p, false);
                    self.work.push(Work::Eval { k, effect: then });
                }
                Vec::new()
            }
            // CR 603.12. Installing a control effect need not
            // change the controller. Test the actual change.
            Effect::IfDone { first, then } if let Effect::GiveControlToTarget(i) = *first => {
                if let Some(p) = self.player(st, k, PlayerRef::Target(i))
                    && let Some(id) = self.obj(st, k, ObjRef::This)
                {
                    let before = crate::layers::controller_of(st, id);
                    self.give_control(st, k, ObjRef::This, p, false);
                    if before != p && crate::layers::controller_of(st, id) == p {
                        self.work.push(Work::Eval { k, effect: then });
                    }
                }
                Vec::new()
            }
            // CR 608.2c: "If you do" — whether the first instruction happened.
            Effect::IfDone { first, then } => {
                self.work.push(Work::IfDone {
                    k,
                    then,
                    since: st.event_count,
                });
                self.work.push(Work::Eval { k, effect: first });
                Vec::new()
            }
            Effect::ProliferateTimes(times) => {
                let count = self.amount(st, k, &times);
                self.work.push(Work::RemainingProliferations(count));
                Vec::new()
            }
            Effect::Proliferate | Effect::ProliferateThenPhase => {
                if matches!(effect, Effect::ProliferateThenPhase) {
                    self.work
                        .push(Work::PhaseProliferated { before: Vec::new() });
                }
                self.work.push(Work::Proliferate);
                Vec::new()
            }
            // CR 701.15a: the controller goads it, if it is still on the battlefield.
            Effect::RequireBlock {
                blocker,
                attacker,
                this_combat,
            } => {
                if let (Some(blocker), Some(attacker)) =
                    (self.obj(st, k, blocker), self.obj(st, k, attacker))
                {
                    execute(
                        st,
                        GameAction::RequireBlock(crate::state::BlockRequirement {
                            source: self.source,
                            blocker,
                            attacker,
                            this_combat,
                        }),
                    );
                }
                Vec::new()
            }
            Effect::Suspect { what, cant_block } => {
                for object in self.objs(st, k, what) {
                    execute(
                        st,
                        GameAction::Suspect {
                            object,
                            source: self.source,
                            controller: self.controller,
                            card: self.card,
                            cant_block,
                        },
                    );
                }
                Vec::new()
            }
            Effect::GoadSuspected => {
                let by = self.controller;
                let objects: Vec<_> = st
                    .zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|&id| st.object(id).suspected && chars(st, id).is(CardType::Creature))
                    .collect();
                for object in objects {
                    execute(st, GameAction::Goad { object, by });
                }
                Vec::new()
            }
            Effect::GoadForPower => self.goad_for_power(st, k),
            Effect::Goad { what } => {
                for object in self.objs(st, k, what) {
                    let by = self.controller;
                    execute(st, GameAction::Goad { object, by });
                }
                Vec::new()
            }
            // CR 701.15a: each permanent that matches now.
            Effect::GoadCreatures(who) => {
                if let Some(player) = self.player(st, k, who) {
                    let sel = Selector {
                        types: vec![CardType::Creature],
                        controller: card_model::Who::You,
                        ..Selector::default()
                    };
                    for object in crate::layers::matching(st, &sel, self.source, player) {
                        execute(
                            st,
                            GameAction::Goad {
                                object,
                                by: self.controller,
                            },
                        );
                    }
                }
                Vec::new()
            }
            Effect::GoadAll(sel) => {
                let by = self.controller;
                let objects = self.matching(st, &sel);
                self.note_permanents(&objects);
                for object in objects {
                    execute(st, GameAction::Goad { object, by });
                }
                Vec::new()
            }
            // CR 702.26b: it phases out, if it is still on the battlefield (D-108).
            Effect::ChangeDoor { room, allow_lock } => {
                if let Some(r) = room {
                    if let Some(object) = self.obj(st, k, r) {
                        self.work.push(Work::ChooseDoor { object, allow_lock });
                    }
                } else {
                    self.work.push(Work::ChooseRoom);
                }
                Vec::new()
            }
            Effect::PhaseUntilSourceLeaves {
                what,
                tap_on_return,
            } => {
                if let Some(id) = self.obj(st, k, what)
                    && st.object(id).zone == Zone::Battlefield
                {
                    self.phase_until(st, vec![id], tap_on_return);
                }
                Vec::new()
            }
            Effect::UntapAndPhaseUntilSourceLeaves { affected, counter } => {
                // CR 608.2c. "Them" is the set before untapping,
                // even if a stun counter prevented an untap.
                let objects = self.matching(st, &affected);
                Self::untap_set(st, objects.clone());
                let count = self.phase_until(st, objects, false);
                if count > 0
                    && let Some(object) = self.obj(st, k, ObjRef::This)
                {
                    vec![Proposed::PutCounters {
                        object,
                        kind: counter,
                        count,
                        by: Some(self.controller),
                        from_effect: true,
                    }]
                } else {
                    Vec::new()
                }
            }
            Effect::PhaseOut { what } => {
                let mut objects = self.objs(st, k, what);
                objects.retain(|&id| st.object(id).zone == Zone::Battlefield);
                if !objects.is_empty() {
                    execute(st, GameAction::PhaseOut { objects });
                }
                Vec::new()
            }
            Effect::PhaseOutCreatures(who) => {
                if let Some(player) = self.player(st, k, who) {
                    let objects = st
                        .zones
                        .battlefield
                        .iter()
                        .copied()
                        .filter(|&id| {
                            let c = chars(st, id);
                            c.controller == player && c.is(CardType::Creature)
                        })
                        .collect();
                    execute(st, GameAction::PhaseOut { objects });
                }
                Vec::new()
            }
            // CR 702.26b: every permanent that matches now, at once.
            Effect::PhaseOutAll(sel) => {
                let objects = self.matching(st, &sel);
                if !objects.is_empty() {
                    execute(st, GameAction::PhaseOut { objects });
                }
                Vec::new()
            }
            // CR 506.4. Neither changing status nor untapping
            // invalidates this resolution's previously checked targets.
            Effect::RemoveFromCombat { what } => {
                if let Some(object) = self.obj(st, k, what)
                    && crate::layers::combat_role(st, object) != (false, false)
                {
                    execute(st, GameAction::RemoveFromCombat { object });
                }
                Vec::new()
            }
            // CR 701.19a: a regeneration shield on the permanent, if it is still there.
            Effect::RegenerateAll(sel) => {
                for object in self.matching(st, &sel) {
                    execute(st, GameAction::AddRegenerationShield { object });
                }
                Vec::new()
            }
            Effect::Regenerate { what } => {
                if let Some(object) = self.obj(st, k, what) {
                    execute(st, GameAction::AddRegenerationShield { object });
                }
                Vec::new()
            }
            // CR 701.19c: this destruction can't be replaced by regeneration.
            Effect::CantBeRegenerated(inner) => self
                .eval(st, k, *inner)
                .into_iter()
                .map(|mut e| {
                    if let Proposed::Move { cause, .. } = &mut e
                        && *cause == MoveCause::Destroy
                    {
                        *cause = MoveCause::DestroyNoRegen;
                    }
                    e
                })
                .collect(),
            // D-794. The source and the graveyard need not
            // have the same owner. Use the original permanent
            // only while it remains on the battlefield.
            Effect::ShuffleSourceAndGraveyard => {
                let mut players = self.players_apnap(st, k, PlayerRef::Each);
                players.retain(|&p| p == self.controller || self.facts.player == Some(p));
                let moves = self
                    .obj(st, k, ObjRef::This)
                    .into_iter()
                    .chain(zone_cards(st, CardZone::Graveyard, self.controller))
                    .map(|id| move_to(id, CardDest::LibraryTop))
                    .collect();
                self.work.push(Work::Shuffle { players });
                self.queue_moves(moves);
                Vec::new()
            }
            // CR 400.3, 701.24c-d. The same move batch covers both
            // zones and all players. Each library still gets shuffled
            // once if the zones are empty or every move is replaced.
            Effect::ShuffleHandAndGraveyard { who } => {
                let players = self.players_apnap(st, k, who);
                let mut moves = Vec::new();
                for &p in &players {
                    for zone in [CardZone::Hand, CardZone::Graveyard] {
                        moves.extend(
                            zone_cards(st, zone, p)
                                .into_iter()
                                .map(|object| move_to(object, CardDest::LibraryTop)),
                        );
                    }
                }
                self.work.push(Work::Shuffle { players });
                self.queue_moves(moves);
                Vec::new()
            }
            // CR 701.24a.
            Effect::Shuffle { who } => {
                let players = self.players_apnap(st, k, who);
                self.work.push(Work::Shuffle { players });
                Vec::new()
            }
            // CR 115.7: the spell or ability in that target slot, if still legal.
            Effect::RedirectToSource { what, all } => {
                if let Some(Target::Object(object)) = self.target(st, k, what) {
                    self.work.push(Work::Redirect { object, all });
                }
                Vec::new()
            }
            Effect::CopyOtherSpellTarget => {
                self.work.push(Work::CopyOtherSpellTarget);
                Vec::new()
            }
            Effect::ExchangeSpellAndCreature => self.eval_targeted_spell_exchange(st, k),
            Effect::ExchangeAndRetargetSpell => {
                if let Some(grants) = self.spell_exchange(st) {
                    self.apply_exchange(st, grants);
                    self.work.push(Work::ChangeTargets {
                        object: grants[1].0,
                        single: false,
                        chosen: Vec::new(),
                        fresh: false,
                        random_others: false,
                    });
                }
                Vec::new()
            }
            Effect::GainAndRetargetSpell { .. } | Effect::GainCopyAndReselectSpell => {
                self.eval_gain_and_retarget_spell(st, k, effect)
            }
            Effect::ChangeTargets { what, single } => {
                if let Some(Target::Object(object)) = self.target(st, k, what)
                    && st.stack_object(object).is_some()
                {
                    self.work.push(Work::ChangeTargets {
                        object,
                        single,
                        chosen: Vec::new(),
                        fresh: false,
                        random_others: false,
                    });
                }
                Vec::new()
            }
            Effect::DrawUpTo { who, amount } => {
                let max = self.amount(st, k, &amount);
                if let Some(player) = self.player(st, k, who) {
                    let max = max.min(crate::players::draw_allowance(st, player));
                    self.work.push(Work::DrawUpTo { player, max });
                }
                Vec::new()
            }
            // If a search happened it converted this to Reflexive above.
            Effect::DelayedTrigger {
                window: card_model::DelayWindow::ReflexiveSearch,
                ..
            } => Vec::new(),
            Effect::DelayedTrigger {
                ability,
                window: card_model::DelayWindow::ReflexiveTokens { token, count },
                ..
            } => {
                let token = st.catalog.find(&token).expect("validated by card-db");
                self.work.push(Work::TokenTriggers {
                    k,
                    ability,
                    tokens_from: st.next_card_instance,
                    token,
                    count,
                });
                vec![Self::tokens(token, self.controller, count, false, false)]
            }
            Effect::DelayedTrigger {
                ability,
                window: card_model::DelayWindow::ReflexiveCounter(kind),
                ..
            } => self.eval_reflexive_counter(st, k, ability, kind),
            Effect::DelayedTrigger {
                ability,
                window: card_model::DelayWindow::PaidModes { color, .. },
                ..
            } => {
                self.work.push(Work::ReflexiveX {
                    k,
                    ability,
                    color: Some(color),
                });
                Vec::new()
            }
            Effect::DelayedTrigger {
                ability,
                window: card_model::DelayWindow::CollectEvidenceX,
                ..
            } => {
                self.work.push(Work::CollectEvidence {
                    k,
                    ability,
                    x: None,
                    selected: Vec::new(),
                });
                Vec::new()
            }
            Effect::DelayedTrigger {
                ability,
                window: card_model::DelayWindow::PaidX(color),
                ..
            } => {
                self.work.push(Work::ReflexiveX { k, ability, color });
                Vec::new()
            }
            // CR 603.7: what it remembers is fixed now (603.7c).
            Effect::DelayedTrigger {
                ability,
                window,
                player,
                amount,
                objects,
                one,
                every_time,
            } => self.eval_delayed_trigger(
                st,
                k,
                delayed::DelayedTriggerPlan {
                    ability,
                    window,
                    player,
                    amount,
                    objects,
                    one,
                    every_time,
                },
            ),
            Effect::PlayNow {
                from,
                cast_only,
                spells,
                free,
                optional,
                count,
            } => self.eval_play_now(
                st,
                k,
                cast::PlayNowPlan {
                    from,
                    cast_only,
                    spells,
                    free,
                    optional,
                    count,
                },
            ),
            Effect::UntapChosen { what, count, must } => {
                let n = self.amount(st, k, &count);
                self.work.push(Work::UntapChosen {
                    what: Box::new(what),
                    must,
                    n,
                });
                Vec::new()
            }
            Effect::PlayerMay { who, effect } => {
                if let Some(player) = self.player(st, k, who) {
                    self.work.push(Work::PlayerMay { k, player, effect });
                }
                Vec::new()
            }
            Effect::Scry { who, amount } => {
                self.scry(st, k, who, &amount, false);
                Vec::new()
            }
            Effect::Manifest {
                who: PlayerRef::TargetedPlayers,
                how: ManifestMode::Hand { cloak: false },
                amount,
            } => {
                self.begin_player_choices(
                    PlayerChoice::ManifestHand,
                    self.amount(st, k, &amount),
                    self.players_apnap(st, k, PlayerRef::TargetedPlayers),
                );
                Vec::new()
            }
            Effect::Manifest { who, how, amount } => {
                let remaining = self.amount(st, k, &amount);
                for player in self.players_apnap(st, k, who).into_iter().rev() {
                    self.work.push(Work::Manifest {
                        player,
                        how,
                        remaining,
                        looking: Vec::new(),
                    });
                }
                Vec::new()
            }
            Effect::SurveilForResult { count, then } => {
                self.work.push(Work::SurveilKept { k, kept: 0, then });
                self.scry(st, k, PlayerRef::You, &Amount::Fixed(count), true);
                Vec::new()
            }
            Effect::Surveil { who, amount } => {
                self.scry(st, k, who, &amount, true);
                Vec::new()
            }
            Effect::UntilCastLandMana { grant, permission } => {
                self.eval_until_cast_land_mana(st, k, grant, permission)
            }
            Effect::GrantCreatureGraveyardCasts(ability) => {
                self.eval_graveyard_grant(st, k, ability, None, |st, id| {
                    chars(st, id).is(CardType::Creature)
                })
            }
            Effect::GrantGraveyardPlays { ability, kind } => {
                self.eval_graveyard_grant(st, k, ability, None, |st, id| {
                    crate::copy::is_card(st.object(id)) && chars(st, id).supertypes.contains(&kind)
                })
            }
            Effect::GrantFlashback { ability, target } => {
                self.eval_graveyard_grant(st, k, ability, target, |st, id| {
                    let c = chars(st, id);
                    c.is(CardType::Instant) || c.is(CardType::Sorcery)
                })
            }
            Effect::ExileOpponentsTopPrivately => self.exile_opponents_top_privately(st, k),
            Effect::ExileLinkedPrivateTop => {
                let (Some(owner), Some(ability)) = (
                    self.player(st, k, PlayerRef::TriggeringPlayer),
                    self.ability,
                ) else {
                    return Vec::new();
                };
                if !st.in_game(owner) {
                    return Vec::new();
                }
                let cause = MoveCause::ExileLinkedPrivate {
                    source: self.source,
                    ability,
                    viewer: self.controller,
                };
                top_cards(st, owner, 1)
                    .into_iter()
                    .map(|id| Proposed::moving(id, Zone::Exile, cause))
                    .collect()
            }
            Effect::PrivateDig {
                library,
                source_controller,
                count,
                choose_one,
                choose_multiple,
                rest_to_graveyard,
                ordered_bottom,
                permission,
            } => self.eval_private_dig(
                st,
                k,
                dig::PrivateDigPlan {
                    library,
                    source_controller,
                    count,
                    choose_one,
                    choose_multiple,
                    rest_to_graveyard,
                    ordered_bottom,
                    permission,
                },
            ),
            Effect::Hideaway(n) => self.eval_hideaway(n),
            Effect::DivideThree(places) => {
                self.work.push(Work::DivideThree {
                    places,
                    looking: Vec::new(),
                });
                Vec::new()
            }
            Effect::Dig {
                note_revealed: _,
                attach_equipment,
                entry_counters,
                who,
                count,
                reveal,
                take,
                cards,
                to,
                reveal_taken,
                rest,
                rest_random,
            } => self.eval_dig(
                st,
                k,
                dig::DigPlan {
                    attach_equipment,
                    entry_counters,
                    who,
                    count,
                    reveal,
                    take,
                    cards,
                    to,
                    reveal_taken,
                    rest,
                    rest_random,
                },
            ),
            Effect::ExileWithSuspend {
                what,
                time,
                counter,
            } => self.eval_exile_with_suspend(st, k, what, time, counter),
            Effect::ThisSpellToTransformed { counter } => {
                self.eval_this_spell_to_transformed(st, k, counter)
            }
            Effect::ThisSpellToExileWithTime(n) => {
                // CR 608.2c,n. The spell itself moves here.
                // The exile object alone receives the counters.
                let spell = self.object.expect("resolving spell");
                if st.stack_object(spell).is_none() {
                    return Vec::new();
                }
                st.emit(Event::Resolved { spell });
                vec![Proposed::moving(
                    spell,
                    Zone::Exile,
                    MoveCause::Suspend { n },
                )]
            }
            Effect::ExileResolvingSpell => {
                // CR 608.2m. Remaining work runs even though the
                // spell has moved. finish() won't move it again.
                let spell = self.object.expect("resolving spell");
                if st.stack_object(spell).is_none() {
                    return Vec::new();
                }
                st.emit(Event::Resolved { spell });
                vec![Proposed::moving(spell, Zone::Exile, MoveCause::Resolve)]
            }
            Effect::ThisSpellToLibrary { below } => {
                // D-586. The instructed move is part of resolution,
                // before any further instruction. finish() sees the
                // spell has already left and won't move it again.
                let spell = self.object.expect("resolving spell");
                if st.stack_object(spell).is_none() {
                    return Vec::new();
                }
                st.emit(Event::Resolved { spell });
                let mut mv = Proposed::moving(spell, Zone::Library, MoveCause::Resolve);
                if let Proposed::Move { position, .. } = &mut mv {
                    *position = crate::zones::LibraryPosition::Beneath(below);
                }
                vec![mv]
            }
            Effect::ThisSpellTo { to, shuffle } => {
                self.spell_to = Some((to, shuffle));
                Vec::new()
            }
            Effect::PayOrLose(mana) => self.eval_pay_or_lose(st, k, mana),
            Effect::Pay {
                who: PlayerRef::Each,
                cost,
                ..
            } => {
                // D-2037. Each offer survives the preceding payments,
                // even if the spell has already been countered.
                for player in st.apnap_order().into_iter().rev() {
                    self.work.push(Work::OfferToCounter {
                        k,
                        player,
                        cost: Box::new(cost.clone()),
                    });
                }
                Vec::new()
            }
            Effect::Pay {
                who,
                cost,
                paid,
                unpaid,
            } => self.eval_pay(st, k, who, cost, paid, unpaid),
            Effect::PutInto {
                what,
                to,
                shuffle,
                controller,
                counters,
                transformed,
                below,
                entering,
            } => self.eval_put_into(
                st,
                k,
                changes::PutIntoPlan {
                    what,
                    to,
                    shuffle,
                    controller,
                    counters,
                    transformed,
                    below,
                    entering,
                },
            ),
            Effect::UnlessTapEntrant(unpaid) => {
                self.work.push(Work::TapEntrant {
                    k,
                    player: self.facts.player.expect("controller at entry"),
                    entrant: self.subject.expect("single entrant"),
                    unpaid,
                });
                Vec::new()
            }
            Effect::Imprint(inner) => {
                self.work.push(Work::LinkExile);
                self.queue_effect(k, Effect::Note(inner));
                Vec::new()
            }
            Effect::Note(inner) => self.eval_note(st, k, inner),
            // CR 702.24a (D-113): "if this permanent is on the battlefield, … you may pay
            // [cost] for each age counter on it. If you don't, sacrifice it" — counted now.
            Effect::PayForEachCounter { kind, cost, unpaid } => {
                let source = self.source;
                let here = st.still_there(source) && st.object(source).zone == Zone::Battlefield;
                if here {
                    let n = st.object(source).counters_of(kind);
                    self.work.push(Work::Pay {
                        k,
                        player: self.controller,
                        cost: Box::new(cost_times(&cost, n)),
                        paid: Box::new(Effect::Seq(Vec::new())),
                        unpaid,
                    });
                }
                Vec::new()
            }
            // CR 608.2d (D-113): one player chooses now; with none in the game, nothing.
            Effect::ChooseOne { who, options } => {
                // CR 608.2b,d. A separate legal target can keep a
                // spell resolving, and a self-grant can outlive its
                // source. Skip the choice if no grant has a recipient.
                let no_recipient = options.iter().all(|option| {
                    matches!(option, Effect::Apply { what: what @ (ObjRef::Target(_) | ObjRef::This), .. }
                        if self.obj(st, k, *what).is_none())
                });
                if !no_recipient && let Some(chooser) = self.player(st, k, who) {
                    self.work.push(Work::ChooseOne {
                        k,
                        chooser,
                        options,
                    });
                }
                Vec::new()
            }
            Effect::If { test, then } => {
                if self.decides(st, k, &test) == Some(true) {
                    // D-291. Return this damage directly so Together
                    // receives a batch before any of it is applied.
                    if matches!(then.as_ref(), Effect::DamageEach { .. }) {
                        return self.eval(st, k, *then);
                    }
                    self.work.push(Work::Eval { k, effect: then });
                }
                Vec::new()
            }
            // The condition is counted once, now; one branch happens (none, if it is about
            // an object nothing is known of, CR 608.2b).
            Effect::IfElse {
                test,
                then,
                otherwise,
            } => {
                match self.decides(st, k, &test) {
                    Some(true) => self.work.push(Work::Eval { k, effect: then }),
                    Some(false) => self.work.push(Work::Eval {
                        k,
                        effect: otherwise,
                    }),
                    None => {}
                }
                Vec::new()
            }
            Effect::MoveAll {
                from,
                whose,
                cards,
                to,
                shuffle,
                random_bottom,
                controller,
                stat,
            } => self.eval_move_all(
                st,
                k,
                changes::MoveAllPlan {
                    from,
                    whose,
                    cards,
                    to,
                    shuffle,
                    random_bottom,
                    controller,
                    stat,
                },
            ),
        }
    }
}

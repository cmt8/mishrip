//! CR 701.38. Public votes and simultaneous reveals during resolution.
use super::*;
use crate::decision::{Ballot, VoteWord};
use card_model::VoteRule;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voting {
    k: usize,
    rule: VoteRule,
    /// A single list shared by all voters. Permanent eligibility is
    /// relative to the controller of the resolving spell.
    options: Vec<Ballot>,
    /// Next voter last, retaining separate mandatory and optional counts.
    voters: Vec<(PlayerId, u32, u32)>,
    cast: Vec<(PlayerId, Ballot)>,
}

impl Voting {
    pub(super) fn new(
        st: &GameState,
        k: usize,
        controller: PlayerId,
        rule: VoteRule,
    ) -> Option<Self> {
        use VoteWord::*;
        let words = |a, b| vec![Ballot::Word(a), Ballot::Word(b)];
        let options = match rule {
            VoteRule::Counted(rule) => {
                let (a, b) = counted_words(rule);
                words(a, b)
            }
            VoteRule::SecretDamageAndDraw { .. } => {
                st.apnap_order().into_iter().map(Ballot::Player).collect()
            }
            VoteRule::TimeOrMoney => words(Time, Money),
            VoteRule::DenyOrDuplicate => words(Denial, Duplication),
            VoteRule::PlaneswalkOrChaos => words(Planeswalk, Chaos),
            VoteRule::TimeOrKnowledge(_) => words(Time, Knowledge),
            VoteRule::ExileNonland => {
                let view = crate::layers::view(st);
                st.zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|id| {
                        view.get(id)
                            .is_some_and(|c| c.controller != controller && !c.is(CardType::Land))
                    })
                    .map(Ballot::Permanent)
                    .collect()
            }
        };
        if options.is_empty() {
            return None;
        }
        let order = if rule.is_secret() {
            st.apnap_order()
        } else {
            st.turn_order_from(controller)
        };
        let voters = order
            .into_iter()
            .rev()
            .map(|player| {
                let (required, extra) = crate::players::votes(st, player);
                (player, required, extra)
            })
            .collect();
        Some(Self {
            k,
            rule,
            options,
            voters,
            cast: Vec::new(),
        })
    }

    pub(super) fn next(
        &mut self,
        st: &mut GameState,
        input: Option<Input>,
    ) -> Option<(PlayerId, ChoiceKind, Vec<OptionDesc>)> {
        let secret = self.rule.is_secret();
        if let Some(answer) = input {
            let (voter, required, extra) = self.voters.last_mut().expect("a vote was offered");
            let ballot = match answer.picked_one() {
                Some(OptionDesc::Card { card }) => Some(Ballot::Permanent(*card)),
                Some(OptionDesc::Vote { word }) => Some(Ballot::Word(*word)),
                Some(OptionDesc::Player { player }) => Some(Ballot::Player(*player)),
                Some(OptionDesc::Decline) if *required == 0 => None,
                _ => unreachable!("validated vote"),
            };
            if let Some(ballot) = ballot {
                self.cast.push((*voter, ballot));
                if *required != 0 {
                    *required -= 1;
                } else {
                    *extra -= 1;
                }
            } else {
                // Further optional votes offer precisely the same choices.
                *extra = 0;
            }
            if *required == 0 && *extra == 0 {
                self.voters.pop();
                let mut groups = self.cast.chunk_by(|a, b| a.0 == b.0);
                if !secret {
                    if let Some(group) = groups.next_back() {
                        Self::publish(st, group);
                    }
                } else if self.voters.is_empty() {
                    // Reveal all completed groups in collection order.
                    for group in groups {
                        Self::publish(st, group);
                    }
                }
            }
        }
        let &(p, required, _) = self.voters.last()?;
        let optional = required == 0;
        let mut choices: Vec<_> = self
            .options
            .iter()
            .filter(|&&choice| {
                !matches!(self.rule, VoteRule::SecretDamageAndDraw { .. })
                    || choice != Ballot::Player(p)
            })
            .map(|&choice| match choice {
                Ballot::Word(word) => OptionDesc::Vote { word },
                Ballot::Permanent(card) => OptionDesc::Card { card },
                Ballot::Player(player) => OptionDesc::Player { player },
            })
            .collect();
        if optional {
            choices.push(OptionDesc::Decline);
        }
        if choices.is_empty() {
            return None;
        }
        let kind = if secret {
            ChoiceKind::SecretVote { optional }
        } else {
            ChoiceKind::Vote { optional }
        };
        Some((p, kind, choices))
    }

    fn publish(st: &mut GameState, group: &[(PlayerId, Ballot)]) {
        st.emit(Event::Voted {
            player: group[0].0,
            votes: group.iter().map(|&(_, vote)| vote).collect(),
        });
    }
}

impl ResolveFrame {
    pub fn public_votes(&self) -> Vec<(PlayerId, Ballot)> {
        match self.work.last() {
            Some(Work::Voting(vote)) if !vote.rule.is_secret() => vote.cast.clone(),
            _ => Vec::new(),
        }
    }

    pub(super) fn finish_voting(&mut self, st: &mut GameState, vote: Voting) -> Vec<Proposed> {
        let Voting {
            k,
            rule,
            options,
            cast,
            ..
        } = vote;
        let count = |choice| cast.iter().filter(|(_, c)| *c == choice).count() as u32;
        let turns = |n| Effect::ExtraTurns {
            who: PlayerRef::You,
            count: Amount::Fixed(n),
            special: None,
        };
        let result = match rule {
            VoteRule::Counted(rule) => {
                let (a, b) = counted_words(rule);
                counted_effects(rule, count(Ballot::Word(a)), count(Ballot::Word(b)))
            }
            // CR 701.31a, 311.7. All votes are cast. Outside Planechase
            // there is no legal planeswalk and no chaos ability to trigger.
            VoteRule::PlaneswalkOrChaos => return Vec::new(),
            VoteRule::DenyOrDuplicate => {
                if count(Ballot::Word(VoteWord::Denial))
                    > count(Ballot::Word(VoteWord::Duplication))
                {
                    Effect::Counter {
                        what: TargetRef::Target(0),
                    }
                } else {
                    Effect::copy_with_new_targets(ObjRef::Target(0))
                }
            }
            VoteRule::SecretDamageAndDraw { per_vote } => {
                let mut damage = Vec::new();
                for player in st.apnap_order() {
                    let n = count(Ballot::Player(player));
                    if n == 0 {
                        continue;
                    }
                    if player == self.controller {
                        self.queue_effect(
                            k,
                            Effect::Draw {
                                who: PlayerRef::You,
                                amount: Amount::Fixed(n),
                            },
                        );
                    } else {
                        damage.extend(self.damage_player_group(
                            st,
                            player,
                            n.saturating_mul(per_vote),
                            false,
                            false,
                        ));
                    }
                }
                return damage;
            }
            VoteRule::TimeOrMoney => {
                // Work is a stack. Apply the turns first, followed by choices
                // in voting order, one for every money vote, including repeats.
                for &(voter, choice) in cast.iter().rev() {
                    if choice == Ballot::Word(VoteWord::Money) {
                        self.work.push(Work::ChooseVotedOwner { k, voter });
                    }
                }
                let n = count(Ballot::Word(VoteWord::Time));
                if n == 0 {
                    return Vec::new();
                }
                turns(n)
            }
            VoteRule::TimeOrKnowledge(n) => {
                if count(Ballot::Word(VoteWord::Time)) > count(Ballot::Word(VoteWord::Knowledge)) {
                    turns(1)
                } else {
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(n),
                    }
                }
            }
            VoteRule::ExileNonland => {
                let max = options.iter().copied().map(count).max().unwrap_or(0);
                return options
                    .into_iter()
                    .filter_map(|choice| match choice {
                        Ballot::Permanent(id) if max > 0 && count(choice) == max => {
                            Some(Proposed::moving(id, Zone::Exile, MoveCause::Rule))
                        }
                        _ => None,
                    })
                    .collect();
            }
        };
        self.queue_effect(k, result);
        Vec::new()
    }
}

fn counted_words(rule: card_model::CountedVote) -> (VoteWord, VoteWord) {
    use VoteWord::*;
    use card_model::CountedVote::*;
    match rule {
        EvidenceOrBribery => (Evidence, Bribery),
        StrengthOrNumbers => (Strength, Numbers),
        ProfitOrSecurity => (Profit, Security),
        SproutOrHarvest => (Sprout, Harvest),
        DeathOrTaxes => (Death, Taxes),
        WildOrFree => (Wild, Free),
    }
}

/// Use the same frames, replacements and simultaneous choices as
/// instructions outside a ballot. A zero total skips that instruction.
fn counted_effects(rule: card_model::CountedVote, a: u32, b: u32) -> Effect {
    use card_model::{CountedVote::*, CounterKind, Who};
    let mut effects = Vec::new();
    let tokens = |key: &str, n| Effect::CreateToken {
        who: PlayerRef::You,
        token: key.into(),
        count: Amount::Fixed(n),
    };
    let counters = |n| Effect::PutCounters {
        what: ObjRef::This,
        kind: CounterKind::PlusOne,
        count: Amount::Fixed(n),
    };
    let creatures = |controller| Selector {
        controller,
        types: vec![CardType::Creature],
        ..Default::default()
    };
    if a != 0 {
        effects.push(match rule {
            EvidenceOrBribery => Effect::Investigate {
                token: "c_a_clue_draw".into(),
                count: Amount::Fixed(a),
                who: PlayerRef::You,
            },
            StrengthOrNumbers => counters(a),
            ProfitOrSecurity => tokens("c_a_treasure_sac", a.saturating_mul(2)),
            SproutOrHarvest => counters(a.saturating_mul(2)),
            WildOrFree => Effect::DigUntil {
                who: PlayerRef::You,
                until: vec![creatures(Who::Any)],
                count: Amount::Fixed(a),
                share_target_type: false,
                share_dying_creature_type: false,
                gain_control: false,
                on_decline: None,
                found_to: CardDest::Battlefield { tapped: false },
                rest_to: CardDest::Stay,
                rest_random: false,
                shuffle: false,
            },
            DeathOrTaxes => Effect::SacrificeChoice {
                who: PlayerRef::EachOpponent,
                cards: vec![creatures(Who::Any)],
                amount: Some(Amount::Fixed(a)),
                up_to: false,
                greatest_mana_value: false,
            },
        });
    }
    // CR 701.24d–e. This shuffle is unconditional, even with no
    // wild votes or no cards left. The hand choice comes afterwards.
    if rule == WildOrFree {
        effects.push(Effect::Shuffle {
            who: PlayerRef::You,
        });
    }
    if b != 0 {
        effects.push(match rule {
            EvidenceOrBribery => tokens("c_a_treasure_sac", b),
            StrengthOrNumbers => tokens("w_1_1_soldier", b),
            ProfitOrSecurity => Effect::PutCountersAll {
                controller: None,
                by_target: false,
                what: creatures(Who::You),
                kind: CounterKind::PlusOne,
                count: Amount::Fixed(b),
            },
            SproutOrHarvest => Effect::GainLife {
                who: PlayerRef::You,
                amount: Amount::Fixed(b.saturating_mul(3)),
            },
            WildOrFree => Effect::ChooseCards {
                from: CardZone::Hand,
                who: PlayerRef::You,
                cards: card_model::KeepByType::PERMANENT_TYPES
                    .into_iter()
                    .map(|ty| Selector {
                        types: vec![ty],
                        ..Default::default()
                    })
                    .collect(),
                count: Amount::Fixed(b),
                must: false,
                optional: false,
                reveal: false,
                shuffle: false,
                by: Default::default(),
                shown: Default::default(),
                selection: None,
                share_land_type: false,
                search_also: Vec::new(),
                from_all: false,
                gain_control: false,
                to: CardDest::Battlefield { tapped: false },
            },
            DeathOrTaxes => Effect::Discard {
                who: PlayerRef::EachOpponent,
                amount: Amount::Fixed(b),
                cards: Vec::new(),
                by: Default::default(),
                shown: Default::default(),
                unless: Vec::new(),
            },
        });
    }
    Effect::Seq(effects)
}

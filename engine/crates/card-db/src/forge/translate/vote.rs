//! D-697. Recognize the complete ballot and its resolution without
//! deriving any rules from the names of the individual SVars.
use super::{CardDest, Effect, Mode, Rd, Record, Tx, require_fields};
use card_model::VoteRule;

impl<'a> Tx<'a> {
    /// D-2354. Only the complete two-option ballot may follow
    /// this separator. In particular, a tie must lead to chaos.
    pub(super) fn planeswalk_vote(&mut self, separator: &'a Record) -> Option<Effect> {
        let key = separator.get("SubAbility")?;
        require_fields(separator, &[("DB", "BlankLine"), ("SubAbility", key)])?;
        let ballot = self.sub(key)?;
        let choices = ballot.get("Choices")?;
        let (walk, chaos) = choices.split_once(',')?;
        require_fields(
            ballot,
            &[
                ("DB", "Vote"),
                ("Defined", "Player"),
                ("Choices", choices),
                ("VoteTiedAbility", chaos),
            ],
        )?;
        require_fields(self.sub(walk)?, &[("DB", "Planeswalk")])?;
        require_fields(self.sub(chaos)?, &[("DB", "ChaosEnsues")])?;
        Some(Effect::Vote(VoteRule::PlaneswalkOrChaos))
    }

    /// CR 701.38b. No vote total is disclosed until the last
    /// ballot. The two follow-ups use different recipients.
    fn secret_verdict(&mut self, first: &'a Record) -> Option<Mode> {
        let others = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Vote"),
                ("Defined", "Player"),
                ("Secretly", "True"),
                ("VotePlayer", "Other"),
                ("StoreVoteNum", "True"),
                ("SubAbility", others),
            ],
        )?;
        let others = self.sub(others)?;
        let harm = others.get("RepeatSubAbility")?;
        let own = others.get("SubAbility")?;
        require_fields(
            others,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Opponent"),
                ("RepeatSubAbility", harm),
                ("AmountFromVotes", "True"),
                ("SubAbility", own),
            ],
        )?;
        let harm = self.sub(harm)?;
        let amount = harm.get("NumDmg")?;
        let per_vote = super::positive_keyword_number(amount.strip_prefix("SVar$Votes/Times.")?)?;
        require_fields(
            harm,
            &[
                ("DB", "DamageAll"),
                ("NumDmg", amount),
                ("ValidCards", "Creature.RememberedPlayerCtrl"),
                ("ValidPlayers", "Remembered"),
            ],
        )?;
        let own = self.sub(own)?;
        let draw = own.get("RepeatSubAbility")?;
        require_fields(
            own,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "You"),
                ("RepeatSubAbility", draw),
                ("AmountFromVotes", "True"),
            ],
        )?;
        require_fields(
            self.sub(draw)?,
            &[
                ("DB", "Draw"),
                ("Defined", "Remembered"),
                ("NumCards", "Votes"),
            ],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Vote(VoteRule::SecretDamageAndDraw { per_vote }),
        })
    }

    /// CR 608.2b, 701.38. Keep one announced stack target for
    /// both outcomes. A tie must select the duplication branch.
    fn spell_vote(&mut self, first: &'a Record) -> Option<Mode> {
        let choices = first.get("Choices")?;
        let (denial, duplication) = choices.split_once(',')?;
        require_fields(
            first,
            &[
                ("SP", "Vote"),
                ("ValidTgts", "Instant,Sorcery"),
                ("TgtZone", "Stack"),
                ("TargetType", "Spell"),
                ("Defined", "Player"),
                ("Choices", choices),
                ("VoteTiedAbility", duplication),
            ],
        )?;
        let counter = self.sub(denial)?;
        let copy = self.sub(duplication)?;
        require_fields(counter, &[("DB", "Counter"), ("Defined", "Targeted")])?;
        require_fields(
            copy,
            &[
                ("DB", "CopySpellAbility"),
                ("Defined", "Targeted"),
                ("MayChooseTarget", "True"),
            ],
        )?;
        (counter.get("SpellDescription") == Some("Denial")
            && copy.get("SpellDescription") == Some("Duplication"))
        .then(|| Mode::target_instant_or_sorcery(Effect::Vote(VoteRule::DenyOrDuplicate)))
    }

    pub(super) fn vote(&mut self, first: &'a Record) -> Option<Mode> {
        if first.get("ValidTgts").is_some() {
            return self.spell_vote(first);
        }
        if first.get("Secretly").is_some() {
            return self.secret_verdict(first);
        }
        let rd = Rd::new(first, "Vote");
        if rd.get("Defined") != Some("Player") {
            return None;
        }
        let effect = if rd.get("StoreVoteNum") == Some("True") {
            let (a, b) = rd.get("Choices")?.split_once(',')?;
            let rule = counted(self.sub(a)?, self.sub(b)?)?;
            for token in rule.tokens() {
                self.ordinary_token(token);
            }
            Effect::Vote(VoteRule::Counted(rule))
        } else if first.get("StoreVoteNum").is_some() {
            return None;
        } else if rd.get("VoteCard") == Some("Permanent.nonLand+YouDontCtrl") {
            rd.get("VoteMessage");
            let exile = self.sub(rd.get("VoteSubAbility")?)?;
            require_fields(
                exile,
                &[
                    ("DB", "ChangeZone"),
                    ("Defined", "Remembered"),
                    ("Origin", "Battlefield"),
                    ("Destination", "Exile"),
                ],
            )?;
            Effect::Vote(VoteRule::ExileNonland)
        } else {
            if first.get("VoteCard").is_some() {
                return None;
            }
            let (a, b) = rd.get("Choices")?.split_once(',')?;
            let (first_choice, second_choice) = (self.sub(a)?, self.sub(b)?);
            require_fields(
                first_choice,
                &[("DB", "AddTurn"), ("Defined", "You"), ("NumTurns", "1")],
            )?;
            match second_choice.head()? {
                ("DB", "ChooseCard") => {
                    if rd.get("EachVote") != Some("True") {
                        return None;
                    }
                    let gain = second_choice.get("SubAbility")?;
                    require_fields(
                        second_choice,
                        &[
                            ("DB", "ChooseCard"),
                            ("Defined", "You"),
                            ("Choices", "Permanent.RememberedPlayerOwn"),
                            ("Mandatory", "True"),
                            ("SubAbility", gain),
                        ],
                    )?;
                    require_fields(
                        self.sub(gain)?,
                        &[
                            ("DB", "GainControl"),
                            ("Defined", "ChosenCard"),
                            ("NewController", "You"),
                        ],
                    )?;
                    require_fields(
                        self.sub(rd.get("SubAbility")?)?,
                        &[
                            ("DB", "ChangeZone"),
                            ("Origin", "Stack"),
                            ("Destination", "Exile"),
                        ],
                    )?;
                    Effect::Seq(vec![
                        Effect::Vote(VoteRule::TimeOrMoney),
                        Effect::ThisSpellTo {
                            to: CardDest::Exile,
                            shuffle: false,
                        },
                    ])
                }
                ("DB", "Draw") => {
                    if rd.get("VoteTiedAbility") != Some(b) {
                        return None;
                    }
                    let n = second_choice.get("NumCards")?;
                    require_fields(
                        second_choice,
                        &[("DB", "Draw"), ("Defined", "You"), ("NumCards", n)],
                    )?;
                    Effect::Vote(VoteRule::TimeOrKnowledge(
                        n.parse::<u32>().ok().filter(|n| *n > 0)?,
                    ))
                }
                _ => return None,
            }
        };
        rd.finish(&mut self.blockers);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        })
    }
}

fn counted(a: &Record, b: &Record) -> Option<card_model::CountedVote> {
    use card_model::CountedVote::*;
    let tokens = |r: &Record, name: &str, n: &str| {
        require_fields(
            r,
            &[
                ("DB", "Token"),
                ("TokenAmount", n),
                ("TokenScript", name),
                ("TokenOwner", "You"),
            ],
        )
    };
    let counters = |n: &str| {
        require_fields(
            a,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Self"),
                ("CounterType", "P1P1"),
                ("CounterNum", n),
            ],
        )
    };
    Some(match (a.head()?, b.head()?) {
        (("DB", "DigUntil"), ("DB", "ChangeZone")) => {
            require_fields(
                a,
                &[
                    ("DB", "DigUntil"),
                    ("Amount", "VoteNum"),
                    ("Valid", "Creature.YouOwn"),
                    ("RevealedDestination", "Library"),
                    ("RevealedLibraryPosition", "0"),
                    ("FoundDestination", "Battlefield"),
                    ("Shuffle", "True"),
                ],
            )?;
            require_fields(
                b,
                &[
                    ("DB", "ChangeZone"),
                    ("Origin", "Hand"),
                    ("Destination", "Battlefield"),
                    ("ChangeType", "Permanent"),
                    ("ChangeNum", "VoteNum"),
                ],
            )?;
            WildOrFree
        }
        (("DB", "Investigate"), ("DB", "Token")) => {
            require_fields(
                a,
                &[
                    ("DB", "Investigate"),
                    ("Defined", "You"),
                    ("Num", "VoteNum"),
                ],
            )?;
            tokens(b, "c_a_treasure_sac", "VoteNum")?;
            EvidenceOrBribery
        }
        (("DB", "PutCounter"), ("DB", "Token")) => {
            counters("VoteNum")?;
            tokens(b, "w_1_1_soldier", "VoteNum")?;
            StrengthOrNumbers
        }
        (("DB", "Token"), ("DB", "PutCounterAll")) => {
            tokens(a, "c_a_treasure_sac", "SVar$VoteNum/Times.2")?;
            require_fields(
                b,
                &[
                    ("DB", "PutCounterAll"),
                    ("ValidCards", "Creature.YouCtrl"),
                    ("CounterType", "P1P1"),
                    ("CounterNum", "VoteNum"),
                ],
            )?;
            ProfitOrSecurity
        }
        (("DB", "PutCounter"), ("DB", "GainLife")) => {
            counters("SVar$VoteNum/Times.2")?;
            require_fields(
                b,
                &[
                    ("DB", "GainLife"),
                    ("Defined", "You"),
                    ("LifeAmount", "SVar$VoteNum/Times.3"),
                ],
            )?;
            SproutOrHarvest
        }
        (("DB", "Sacrifice"), ("DB", "Discard")) => {
            require_fields(
                a,
                &[
                    ("DB", "Sacrifice"),
                    ("Defined", "Opponent"),
                    ("SacValid", "Creature"),
                    ("Amount", "VoteNum"),
                ],
            )?;
            require_fields(
                b,
                &[
                    ("DB", "Discard"),
                    ("Defined", "Opponent"),
                    ("NumCards", "VoteNum"),
                    ("Mode", "TgtChoose"),
                ],
            )?;
            DeathOrTaxes
        }
        _ => return None,
    })
}

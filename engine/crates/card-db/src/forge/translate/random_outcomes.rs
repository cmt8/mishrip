//! Translate dice and coin outcomes, including the abilities that
//! apply to a single result.

use super::{Chain, Rd, Record, Tx, positive_keyword_number, require_fields};
use card_model::{
    Amount, Calc, CardDest, CardZone, Condition, CopyWhat, CounterKind, Effect, Measure, Mode,
    ObjRef, Picker, PlayerRef, TargetFilter, TargetRef, TriggerStep, Who,
};

impl<'a> Tx<'a> {
    /// CR 608.2d, 707.12. One player chooses from their own
    /// graveyard. Copy only the card just moved, even when this
    /// source has resolved earlier triggers.
    pub(super) fn random_graveyard_copy(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChoosePlayer"),
                ("Defined", "You"),
                ("Choices", "Player"),
                ("Random", "True"),
                ("SubAbility", next),
            ],
        )?;
        let exile = self.sub(next)?;
        let play = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Exile"),
                ("DefinedPlayer", "ChosenPlayer"),
                ("Mandatory", "True"),
                ("ChangeType", "Instant,Sorcery"),
                ("ChangeNum", "1"),
                ("Hidden", "True"),
                ("Chooser", "ChosenPlayer"),
                ("RememberChanged", "True"),
                ("SubAbility", play),
            ],
        )?;
        let copy = self.sub(play)?;
        let end = copy.get("SubAbility")?;
        require_fields(
            copy,
            &[
                ("DB", "Play"),
                ("Valid", "Card.IsRemembered+ExiledWithSource"),
                ("ValidSA", "Spell"),
                ("ValidZone", "Exile"),
                ("Amount", "All"),
                ("WithoutManaCost", "True"),
                ("Optional", "True"),
                ("CopyCard", "True"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearChosenPlayer", "True"),
            ],
        )?;
        Some(Mode::random_graveyard_copy())
    }

    /// CR 706.3. Only the selected row supplies the cards. Its
    /// permission outlives both the row and the attacking permanent.
    fn roll_exile_turn(&mut self, name: &str) -> Option<Box<Effect>> {
        let row = self.sub(name)?;
        let n = row.get("DigNum")?;
        let grant = row.get("SubAbility")?;
        require_fields(
            row,
            &[
                ("DB", "Dig"),
                ("Defined", "You"),
                ("DigNum", n),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", grant),
            ],
        )?;
        let count = n.parse::<u32>().ok().filter(|n| *n > 0)?;
        Some(Box::new(Effect::Seq(vec![
            Effect::Note(Box::new(Effect::ExileTop {
                who: PlayerRef::You,
                count: Amount::Fixed(count),
            })),
            self.play_exiled_this_turn(grant, false)?,
        ])))
    }

    /// CR 608.2d. The controller nominates one permanent per
    /// opponent before indestructibility limits the random selection.
    pub(super) fn random_opposing_permanent(&mut self, first: &'a Record) -> Option<Mode> {
        let choose = first.get("RepeatSubAbility")?;
        let random = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Opponent"),
                ("RepeatSubAbility", choose),
                ("SubAbility", random),
            ],
        )?;
        let choose = self.sub(choose)?;
        let cards = choose.get("Choices")?;
        require_fields(
            choose,
            &[
                ("DB", "ChooseCard"),
                ("Choices", cards),
                ("Mandatory", "True"),
                ("RememberChosen", "True"),
            ],
        )?;
        let filter = self.permanent_selector(cards.strip_suffix("+ControlledBy Remembered")?)?;
        if filter.controller != Who::Any {
            return None;
        }
        let random = self.sub(random)?;
        let destroy = random.get("SubAbility")?;
        require_fields(
            random,
            &[
                ("DB", "ChooseCard"),
                ("AtRandom", "True"),
                ("Choices", "Card.IsRemembered+withoutIndestructible"),
                ("Reveal", "True"),
                ("SubAbility", destroy),
            ],
        )?;
        let destroy = self.sub(destroy)?;
        let cleanup = destroy.get("SubAbility")?;
        require_fields(
            destroy,
            &[
                ("DB", "Destroy"),
                ("Defined", "ChosenCard"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearChosenCard", "True"),
            ],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::DestroyRandomFromOpponents(filter),
        })
    }

    /// CR 705.2, 608.2h. Bind a chosen count to one batch, then
    /// evaluate each group's instructions with its own tally.
    pub(super) fn chosen_coin_batch(&mut self, first: &'a Record) -> Option<Mode> {
        let min = first.get("Min")?;
        let max = first.get("Max")?;
        let flip = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChooseNumber"),
                ("Defined", "You"),
                ("Min", min),
                ("Max", max),
                ("SubAbility", flip),
            ],
        )?;
        let min = u8::try_from(positive_keyword_number(min)?).ok()?;
        let max = u8::try_from(positive_keyword_number(max)?).ok()?;
        let flip = self.sub(flip)?;
        let count = flip.get("Amount")?;
        let win = flip.get("WinSubAbility")?;
        let lose = flip.get("LoseSubAbility")?;
        let grant = flip.get("SubAbility")?;
        require_fields(
            flip,
            &[
                ("DB", "FlipCoin"),
                ("Amount", count),
                ("WinSubAbility", win),
                ("LoseSubAbility", lose),
                ("RememberNumber", "Wins"),
                ("SubAbility", grant),
            ],
        )?;
        if min > max || self.svar(count)? != "Count$ChosenNumber" {
            return None;
        }
        require_fields(
            self.sub(win)?,
            &[("DB", "Draw"), ("Defined", "You"), ("NumCards", "Wins")],
        )?;
        let lose = self.sub(lose)?;
        let damage = lose.get("NumDmg")?;
        require_fields(
            lose,
            &[("DB", "DealDamage"), ("Defined", "You"), ("NumDmg", damage)],
        )?;
        let scale =
            positive_keyword_number(self.svar(damage)?.strip_prefix("SVar$Losses/Times.")?)?;

        // Requiring the maximum number of wins means this permission
        // and the loss branch cannot apply to the same batch.
        let price = self.coin_hand_price(grant, max)?;
        let wins = Amount::Outcome(card_model::Outcome::Wins);
        let losses = Amount::Outcome(card_model::Outcome::Losses);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ChooseCoinCount {
                min,
                max,
                won: Box::new(Effect::Seq(vec![
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: wins.clone(),
                    },
                    Effect::If {
                        test: Condition::Compare {
                            amount: wins,
                            cmp: card_model::Cmp::Exactly,
                            n: u32::from(max),
                        },
                        then: Box::new(price),
                    },
                ])),
                lost: Box::new(Effect::DealDamage {
                    to: TargetRef::Players(PlayerRef::You),
                    amount: Amount::Calc(Box::new(losses), Calc::Times(scale)),
                    by: card_model::DamageBy::This,
                }),
            },
        })
    }

    /// CR 118.9. Reuse the hand alternative while limiting this
    /// instance to the controller of the resolving ability and this turn.
    fn coin_hand_price(&mut self, grant: &str, max: u8) -> Option<Effect> {
        let effect = self.sub(grant)?;
        let rule = effect.get("StaticAbilities")?;
        let result = effect.get("ConditionCheckSVar")?;
        let cleanup = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", rule),
                ("Stackable", "False"),
                ("ConditionCheckSVar", result),
                ("ConditionSVarCompare", &format!("EQ{max}")),
                ("SubAbility", cleanup),
            ],
        )?;
        if self.svar(result)? != "Count$RememberedNumber" {
            return None;
        }
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.nonLand+YouOwn"),
                ("MayPlay", "True"),
                ("MayPlayWithoutManaCost", "True"),
                ("AffectedZone", "Hand"),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(card_model::AbilityDef::AlternativeCost(
            card_model::AltCost {
                kind: card_model::AltKind::WithoutManaCost(card_model::FreeCast::Hand),
                cost: card_model::Cost::default(),
                own_mana: false,
                only_if: None,
            },
        ));
        Some(Effect::Lasting {
            abilities: vec![index],
            about: None,
            until_end_of_turn: true,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        })
    }

    /// CR 608.2c, 705.2. Require a shared life stake and a
    /// decision by the winner of each called flip.
    pub(super) fn staked_flips(&mut self, first: &'a Record) -> Option<Mode> {
        let clear = first.get("RepeatSubAbility")?;
        let restore = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Repeat"),
                ("ValidTgts", "Opponent"),
                ("RepeatOptional", "True"),
                ("RepeatSubAbility", clear),
                ("RepeatOptionalDecider", "Remembered"),
                ("SubAbility", restore),
            ],
        )?;
        let reset = self.sub(restore)?;
        let stake = reset.get("SVar")?;
        require_fields(
            reset,
            &[
                ("DB", "StoreSVar"),
                ("SVar", stake),
                ("Type", "Number"),
                ("Expression", "1"),
            ],
        )?;
        if self.svar(stake)? != "Number$1" {
            return None;
        }
        let cleanup = self.sub(clear)?;
        let flip = cleanup.get("SubAbility")?;
        require_fields(
            cleanup,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("SubAbility", flip),
            ],
        )?;
        let flip = self.sub(flip)?;
        let win = flip.get("WinSubAbility")?;
        let loss = flip.get("LoseSubAbility")?;
        let double = flip.get("SubAbility")?;
        require_fields(
            flip,
            &[
                ("DB", "FlipCoin"),
                ("WinSubAbility", win),
                ("LoseSubAbility", loss),
                ("SubAbility", double),
            ],
        )?;
        // The graph lists each winner's gain before the loser's
        // loss. Resolution uses Oracle order (controller first).
        for (branch, winner, loser) in [(win, "You", "Targeted"), (loss, "Targeted", "You")] {
            let gain = self.sub(branch)?;
            let lose = gain.get("SubAbility")?;
            require_fields(
                gain,
                &[
                    ("DB", "GainLife"),
                    ("Defined", winner),
                    ("LifeAmount", stake),
                    ("SubAbility", lose),
                ],
            )?;
            let lose = self.sub(lose)?;
            let remember = lose.get("SubAbility")?;
            require_fields(
                lose,
                &[
                    ("DB", "LoseLife"),
                    ("Defined", loser),
                    ("LifeAmount", stake),
                    ("SubAbility", remember),
                ],
            )?;
            require_fields(
                self.sub(remember)?,
                &[("DB", "Pump"), ("RememberObjects", winner)],
            )?;
        }
        require_fields(
            self.sub(double)?,
            &[
                ("DB", "StoreSVar"),
                ("SVar", stake),
                ("Type", "CountSVar"),
                ("Expression", &format!("{stake}/Times.2")),
            ],
        )?;
        Some(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: Vec::new(),
            effect: Effect::FlipForLife,
        })
    }

    /// CR 705.2. A mandatory first flip. Every subsequent one
    /// requires both an unbroken winning streak and an affirmative choice.
    pub(super) fn coin_streak(&mut self, first: &'a Record) -> Option<Mode> {
        let repeat = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Pump"),
                ("ValidTgts", "Creature"),
                ("SubAbility", repeat),
            ],
        )?;
        let repeat = self.sub(repeat)?;
        let flip = repeat.get("RepeatSubAbility")?;
        let losses = repeat.get("RepeatCheckSVar")?;
        let reward = repeat.get("SubAbility")?;
        require_fields(
            repeat,
            &[
                ("DB", "Repeat"),
                ("RepeatSubAbility", flip),
                ("RepeatCheckSVar", losses),
                ("RepeatSVarCompare", "EQ0"),
                ("RepeatOptional", "True"),
                ("SubAbility", reward),
            ],
        )?;

        // Both counters start at zero. A loss increments one and
        // clears the other before any reward condition is checked.
        let flip = self.sub(flip)?;
        let win = flip.get("WinSubAbility")?;
        let loss = flip.get("LoseSubAbility")?;
        require_fields(
            flip,
            &[
                ("DB", "FlipCoin"),
                ("WinSubAbility", win),
                ("LoseSubAbility", loss),
            ],
        )?;
        let win = self.sub(win)?;
        let wins = win.get("SVar")?;
        if wins == losses || self.svar(wins)? != "Number$0" || self.svar(losses)? != "Number$0" {
            return None;
        }
        require_fields(
            win,
            &[
                ("DB", "StoreSVar"),
                ("SVar", wins),
                ("Type", "CountSVar"),
                ("Expression", &format!("{wins}/Plus.1")),
            ],
        )?;
        let loss = self.sub(loss)?;
        let reset = loss.get("SubAbility")?;
        require_fields(
            loss,
            &[
                ("DB", "StoreSVar"),
                ("SVar", losses),
                ("Type", "CountSVar"),
                ("Expression", &format!("{losses}/Plus.1")),
                ("SubAbility", reset),
            ],
        )?;
        require_fields(
            self.sub(reset)?,
            &[
                ("DB", "StoreSVar"),
                ("SVar", wins),
                ("Type", "Number"),
                ("Expression", "0"),
            ],
        )?;
        Some(Mode {
            targets: vec![TargetFilter::Permanent(vec![
                self.permanent_selector("Creature")?,
            ])],
            groups: Vec::new(),
            effect: Effect::FlipUntilStop(self.streak_rewards(wins, reward)?),
        })
    }

    /// All rewards are cumulative. Preserve the two separate damage
    /// instructions and the draw-before-untap order at the final threshold.
    fn streak_rewards(&mut self, wins: &str, reward: &str) -> Option<Vec<Effect>> {
        let first = self.sub(reward)?;
        let to_creature = first.get("NumDmg")?;
        let second = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "DealDamage"),
                ("Defined", "Targeted"),
                ("NumDmg", to_creature),
                ("ConditionCheckSVar", wins),
                ("SubAbility", second),
            ],
        )?;
        let second = self.sub(second)?;
        let to_opponents = second.get("NumDmg")?;
        let third = second.get("SubAbility")?;
        require_fields(
            second,
            &[
                ("DB", "DealDamage"),
                ("Defined", "Player.Opponent"),
                ("NumDmg", to_opponents),
                ("ConditionCheckSVar", wins),
                ("ConditionSVarCompare", "GE2"),
                ("SubAbility", third),
            ],
        )?;
        let third = self.sub(third)?;
        let draw = third.get("NumCards")?;
        let untap = third.get("SubAbility")?;
        require_fields(
            third,
            &[
                ("DB", "Draw"),
                ("Defined", "You"),
                ("NumCards", draw),
                ("ConditionCheckSVar", wins),
                ("ConditionSVarCompare", "GE3"),
                ("SubAbility", untap),
            ],
        )?;
        require_fields(
            self.sub(untap)?,
            &[
                ("DB", "UntapAll"),
                ("ValidCards", "Land.YouCtrl"),
                ("ConditionCheckSVar", wins),
                ("ConditionSVarCompare", "GE3"),
            ],
        )?;
        Some(vec![
            Effect::DealDamage {
                to: TargetRef::Target(0),
                amount: Amount::Fixed(positive_keyword_number(to_creature)?),
                by: card_model::DamageBy::This,
            },
            Effect::DealDamage {
                to: TargetRef::Players(PlayerRef::EachOpponent),
                amount: Amount::Fixed(positive_keyword_number(to_opponents)?),
                by: card_model::DamageBy::This,
            },
            Effect::Seq(vec![
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(positive_keyword_number(draw)?),
                },
                Effect::UntapAll(self.permanent_selector("Land.YouCtrl")?),
            ]),
        ])
    }

    /// CR 705.2. A single selector supplies one uncalled coin per
    /// creature. The script collects tails before any destruction.
    pub(super) fn destroy_on_tails(&mut self, first: &'a Record) -> Option<Mode> {
        let cards = first.get("RepeatCards")?;
        let flip = first.get("RepeatSubAbility")?;
        let destroy = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "RepeatEach"),
                ("RepeatCards", cards),
                ("Zone", "Battlefield"),
                ("UseImprinted", "True"),
                ("RepeatSubAbility", flip),
                ("SubAbility", destroy),
            ],
        )?;
        let flip = self.sub(flip)?;
        let remember = flip.get("TailsSubAbility")?;
        require_fields(
            flip,
            &[
                ("DB", "FlipCoin"),
                ("NoCall", "True"),
                ("TailsSubAbility", remember),
            ],
        )?;
        require_fields(
            self.sub(remember)?,
            &[
                ("DB", "Pump"),
                ("Defined", "Imprinted"),
                ("RememberObjects", "Imprinted"),
            ],
        )?;
        let destroy = self.sub(destroy)?;
        let clear = destroy.get("SubAbility")?;
        require_fields(
            destroy,
            &[
                ("DB", "DestroyAll"),
                ("ValidCards", "Creature.IsRemembered"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let what = self.permanent_selector(cards)?;
        if what.types != [card_model::CardType::Creature] {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::DestroyOnTails(what),
        })
    }

    /// CR 508.5–6. The players supplying dice and this creature's
    /// defending player are two distinct quantities. The script's broad
    /// defending-player predicates need the corresponding printed wording.
    pub(super) fn highest_attack_roll(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::{AttackCount, DamageBy, DiceRoll, DieRow};
        let count = first.get("Amount")?;
        let sides = first.get("Sides")?;
        let table = first.get("ResultSubAbilities")?;
        require_fields(
            first,
            &[
                ("DB", "RollDice"),
                ("Sides", sides),
                ("Amount", count),
                ("UseHighestRoll", "True"),
                ("ResultSubAbilities", table),
            ],
        )?;
        if self.svar(count)? != "PlayerCountOpponents$HasPropertyDefending"
            || !self.oracle_says("each player being attacked")
            || !self.oracle_says("ignore all but the highest roll")
        {
            return None;
        }
        let sides = sides.parse::<u16>().ok().filter(|n| *n > 0)?;
        let mut rows = Vec::new();
        for row in table.split(',') {
            let (range, name) = row.split_once(':')?;
            let (low, high) = range.split_once('-').unwrap_or((range, range));
            let damage = self.sub(name)?;
            let to = damage.get("Defined")?;
            let n = damage.get("NumDmg")?;
            require_fields(
                damage,
                &[("DB", "DealDamage"), ("Defined", to), ("NumDmg", n)],
            )?;
            if self.svar(n)? != "Count$CardPower" {
                return None;
            }
            let who = match to {
                "You" => PlayerRef::You,
                "Player.attackedBySourceThisCombat" if self.oracle_says("to defending player") => {
                    PlayerRef::DefendingPlayer
                }
                "Player.Opponent" => PlayerRef::EachOpponent,
                _ => return None,
            };
            rows.push(DieRow {
                low: low.parse().ok()?,
                high: high.parse().ok()?,
                effect: Effect::DealDamage {
                    by: DamageBy::This,
                    amount: Amount::SourcePower,
                    to: TargetRef::Players(who),
                },
                may_roll_again: false,
            });
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::RollDice(Box::new(DiceRoll {
                count: 0,
                tally: Some(Box::new(Amount::PlayersBeingAttacked(AttackCount::Players))),
                sides,
                modifier: Amount::Fixed(0),
                subtract: false,
                difference: false,
                choose: false,
                rows,
                otherwise: None,
                then: None,
                highest_only: true,
                each_with_doubles: false,
            })),
        })
    }

    /// D-1330. Compare every player's roll, including the controller's,
    /// then restrict only this source against opponents among the winners.
    pub(super) fn attack_rolls(&mut self, first: &'a Record) -> Option<Mode> {
        let sides = first.get("Sides")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "RollDice"),
                ("Defined", "Player"),
                ("Sides", sides),
                ("RememberHighestPlayer", "True"),
                ("SubAbility", next),
            ],
        )?;
        let sides = sides.parse::<u16>().ok().filter(|n| *n > 0)?;
        let effect = self.sub(next)?;
        let name = effect.get("StaticAbilities")?;
        let clear = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", name),
                ("RememberObjects", "Player.Opponent+IsRemembered"),
                ("Duration", "UntilEndOfCombat"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(name)?,
            &[
                ("Mode", "CantAttack"),
                ("ValidCard", "Card.EffectSource"),
                (
                    "Target",
                    "Player.IsRemembered,Planeswalker.RememberedPlayerCtrl",
                ),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let rule = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(card_model::highest_roll_restriction());
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::AttackRolls { rule, sides },
        })
    }

    /// D-1454. This chain partitions a single find between the two
    /// destinations. It never actually returns a card to the library.
    fn roll_artifact_search(&mut self, name: &str) -> Option<Box<Effect>> {
        let find = self.sub(name)?;
        let enter = find.get("SubAbility")?;
        require_fields(
            find,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Library"),
                ("ChangeType", "Card"),
                ("ChangeNum", "1"),
                ("Shuffle", "False"),
                ("RememberChanged", "True"),
                ("SubAbility", enter),
            ],
        )?;
        let optional = self.sub(enter)?;
        let rest = optional.get("SubAbility")?;
        require_fields(
            optional,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Library"),
                ("Destination", "Battlefield"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Artifact"),
                ("Optional", "True"),
                ("ForgetChanged", "True"),
                ("SubAbility", rest),
            ],
        )?;
        let hand = self.sub(rest)?;
        let shuffle = hand.get("SubAbility")?;
        require_fields(
            hand,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Library"),
                ("Destination", "Hand"),
                ("SubAbility", shuffle),
            ],
        )?;
        let mix = self.sub(shuffle)?;
        let end = mix.get("SubAbility")?;
        require_fields(
            mix,
            &[("DB", "Shuffle"), ("Defined", "You"), ("SubAbility", end)],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Box::new(Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Library,
            cards: Vec::new(),
            count: Amount::Fixed(1),
            must: true,
            to: CardDest::Hand,
            reveal: false,
            shuffle: true,
            optional: false,
            share_land_type: false,
            selection: Some(card_model::CardSelectionRule::HandOrArtifact),
            by: Picker::Owner,
            shown: card_model::HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        }))
    }

    /// A result row sets a local positive cast limit immediately
    /// consumed by the following permission. No other reads or
    /// writes of the variable may enter that resolution.
    fn roll_exile_limit(&mut self, name: &str) -> Option<Box<Effect>> {
        let set = self.sub(name)?;
        let value = set.get("Expression")?;
        let limit = value.parse::<u32>().ok().filter(|n| *n > 0)?;
        let key = set.get("SVar")?;
        let next = set.get("SubAbility")?;
        if self.svar(key)? != "Number$0" {
            return None;
        }
        require_fields(
            set,
            &[
                ("DB", "StoreSVar"),
                ("SVar", key),
                ("Type", "Number"),
                ("Expression", value),
                ("SubAbility", next),
            ],
        )?;
        let dig = self.sub(next)?;
        let next = dig.get("SubAbility")?;
        require_fields(
            dig,
            &[
                ("DB", "DigUntil"),
                ("Defined", "Player.Opponent"),
                ("Valid", "Instant,Sorcery"),
                ("FoundDestination", "Exile"),
                ("RevealedDestination", "Exile"),
                ("ImprintFound", "True"),
                ("RememberRevealed", "True"),
                ("SubAbility", next),
            ],
        )?;
        let shuffle = self.sub(next)?;
        let next = shuffle.get("SubAbility")?;
        require_fields(
            shuffle,
            &[
                ("DB", "ChangeZoneAll"),
                ("ChangeType", "Card.IsRemembered+!IsImprinted"),
                ("Origin", "Exile"),
                ("Destination", "Library"),
                ("Shuffle", "True"),
                ("ForgetChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let play = self.sub(next)?;
        let clear = play.get("SubAbility")?;
        require_fields(
            play,
            &[
                ("DB", "Play"),
                ("Defined", "Imprinted"),
                ("WithoutManaCost", "True"),
                ("ValidSA", "Instant,Sorcery"),
                ("Optional", "True"),
                ("Amount", key),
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
        Some(Box::new(Effect::ExileForCast(
            card_model::ExileForCast::EachOpponent(limit),
        )))
    }

    // CR 115.7d, 706.3, 707.10. The same target is used
    // throughout. The second change is for the copy, not a
    // second target announced while casting the original.
    pub(super) fn retarget_roll(&mut self, first: &'a Record) -> Option<Mode> {
        let roll = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Pump"),
                ("TargetType", "SpellAbility.numTargets GE1"),
                ("TgtZone", "Stack"),
                ("ValidTgts", "Card,Emblem"),
                ("SubAbility", roll),
            ],
        )?;
        let table = self.sub(roll)?;
        let power = table.get("Modifier")?;
        let rows = table.get("ResultSubAbilities")?;
        require_fields(
            table,
            &[
                ("DB", "RollDice"),
                ("Sides", "20"),
                ("Modifier", power),
                ("ResultSubAbilities", rows),
            ],
        )?;
        if self.svar(power) != Some("Count$Valid Creature.YouCtrl$GreatestCardPower") {
            return None;
        }
        let (low, high) = rows.strip_prefix("1-14:")?.split_once(",Else:")?;
        require_fields(
            self.sub(low)?,
            &[
                ("DB", "ChangeTargets"),
                ("Defined", "Targeted"),
                ("Optional", "True"),
            ],
        )?;
        let high = self.sub(high)?;
        let copy = high.get("SubAbility")?;
        require_fields(
            high,
            &[
                ("DB", "ChangeTargets"),
                ("Defined", "Targeted"),
                ("Optional", "True"),
                ("SubAbility", copy),
            ],
        )?;
        require_fields(
            self.sub(copy)?,
            &[
                ("DB", "CopySpellAbility"),
                ("Defined", "Targeted"),
                ("Controller", "You"),
                ("MayChooseTarget", "True"),
            ],
        )?;
        let change = Effect::ChangeTargets {
            what: TargetRef::Target(0),
            single: false,
        };
        let copy = Effect::CopySpell {
            what: ObjRef::Target(0),
            count: Amount::Fixed(1),
            copier: None,
            uncopyable: false,
            haste_and_sacrifice: None,
            new_targets: true,
            except: Vec::new(),
        };
        Some(Mode {
            targets: vec![TargetFilter::WithTargets],
            groups: Vec::new(),
            effect: Effect::RollDice(Box::new(card_model::DiceRoll {
                highest_only: false,
                each_with_doubles: false,
                subtract: false,
                tally: None,
                count: 1,
                sides: 20,
                difference: false,
                choose: false,
                modifier: Amount::Greatest {
                    of: self.selector("Creature.YouCtrl")?,
                    what: Measure::Power,
                },
                rows: vec![
                    card_model::DieRow {
                        low: 1,
                        high: 14,
                        effect: change.clone(),
                        may_roll_again: false,
                    },
                    card_model::DieRow {
                        low: 15,
                        high: u32::MAX,
                        effect: Effect::Seq(vec![change, copy]),
                        may_roll_again: false,
                    },
                ],
                otherwise: None,
                then: None,
            })),
        })
    }

    /// CR 101.4, 608.2h, 706.2. One simultaneous sacrifice, followed
    /// by a die modified only by the controller's last creature.
    pub(super) fn sacrifice_roll(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        let mut fields = vec![
            ("SP", "Sacrifice"),
            ("SacValid", "Creature.!token"),
            ("Defined", "Player"),
            ("RememberSacrificed", "True"),
            ("SubAbility", next),
        ];
        if let Some(message) = first.get("SacMessage") {
            fields.push(("SacMessage", message));
        }
        require_fields(first, &fields)?;
        let roll = self.sub(next)?;
        let sides = roll.get("Sides")?;
        let bonus = roll.get("Modifier")?;
        let rows = roll.get("ResultSubAbilities")?;
        require_fields(
            roll,
            &[
                ("DB", "RollDice"),
                ("Sides", sides),
                ("Modifier", bonus),
                ("ResultSubAbilities", rows),
            ],
        )?;
        if self.svar(bonus) != Some("RememberedLKI$Valid Card.YouCtrl$CardToughness") {
            return None;
        }
        let sides = u16::try_from(positive_keyword_number(sides)?).ok()?;
        let (end, rows) = rows.strip_prefix("1-")?.split_once(':')?;
        let end = positive_keyword_number(end)?;
        if end >= u32::from(sides) {
            return None;
        }
        let (low, high) = rows.split_once(",Else:")?;
        let low = self.sacrifice_return(low, 1, end, true)?;
        let high = self.sacrifice_return(high, end + 1, u32::MAX, false)?;
        let sacrifice = Effect::Sacrifice {
            who: PlayerRef::Each,
            what: self.selector("Creature.!token")?,
            amount: Amount::Fixed(1),
        };
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(sacrifice)),
                Effect::RollDice(Box::new(card_model::DiceRoll {
                    count: 1,
                    sides,
                    modifier: Amount::YourSacrificedToughness,
                    rows: vec![low, high],
                    otherwise: None,
                    then: None,
                    tally: None,
                    subtract: false,
                    difference: false,
                    choose: false,
                    highest_only: false,
                    each_with_doubles: false,
                })),
            ]),
        })
    }

    // CR 400.7j. One choice from all graveyards, restricted to the
    // resulting cards. The spell controller chooses across owners.
    fn sacrifice_return(
        &mut self,
        name: &'a str,
        low: u32,
        high: u32,
        must: bool,
    ) -> Option<card_model::DieRow> {
        let pick = self.sub(name)?;
        let count = pick.get("ChangeNum")?;
        let cleanup = pick.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChangeZone"),
            ("ChangeType", "Creature.IsRemembered"),
            ("ChangeNum", count),
            ("Hidden", "True"),
            ("Origin", "Graveyard"),
            ("Destination", "Battlefield"),
            ("GainControl", "True"),
            ("SubAbility", cleanup),
        ];
        if must {
            fields.push(("Mandatory", "True"));
        }
        require_fields(pick, &fields)?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(card_model::DieRow {
            low,
            high,
            may_roll_again: false,
            effect: Effect::ChooseCards {
                who: PlayerRef::You,
                from: CardZone::Graveyard,
                cards: vec![card_model::Selector {
                    types: vec![card_model::CardType::Creature],
                    noted: Some(true),
                    ..Default::default()
                }],
                count: Amount::Fixed(positive_keyword_number(count)?),
                must,
                to: CardDest::Battlefield { tapped: false },
                reveal: false,
                shuffle: false,
                optional: false,
                share_land_type: false,
                selection: None,
                by: Picker::Owner,
                shown: card_model::HandShown::No,
                search_also: vec![],
                from_all: true,
                gain_control: true,
            },
        })
    }

    // D-1287. Move the one noted group through both legs of the high
    // result. The delayed ability captures the last group in exile.
    pub(super) fn roll_and_return(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZoneAll"),
                ("ChangeType", "Creature.!token+YouCtrl"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let roll = self.sub(next)?;
        let rows = roll.get("ResultSubAbilities")?;
        require_fields(
            roll,
            &[
                ("DB", "RollDice"),
                ("Sides", "20"),
                ("ResultSubAbilities", rows),
            ],
        )?;
        let (low, high) = rows.strip_prefix("1-9:")?.split_once(",10-20:")?;
        let low = self.sub(low)?;
        let delay = low.get("SubAbility")?;
        require_fields(low, &[("DB", "Pump"), ("SubAbility", delay)])?;
        let back = self.sub(high)?;
        let again = back.get("SubAbility")?;
        require_fields(
            back,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("RememberChanged", "True"),
                ("ForgetOtherRemembered", "True"),
                ("SubAbility", again),
            ],
        )?;
        require_fields(
            self.sub(again)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("RememberChanged", "True"),
                ("ForgetOtherRemembered", "True"),
                ("SubAbility", delay),
            ],
        )?;
        let delay = self.sub(delay)?;
        let clear = delay.get("SubAbility")?;
        let exec = delay.get("Execute")?;
        require_fields(
            delay,
            &[
                ("DB", "DelayedTrigger"),
                ("RememberObjects", "Remembered"),
                ("Mode", "Phase"),
                ("Phase", "End of Turn"),
                ("Execute", exec),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(exec)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "DelayTriggerRememberedLKI"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let group = Effect::MoveAll {
            stat: None,
            from: CardZone::Battlefield,
            whose: PlayerRef::Each,
            cards: vec![self.selector("Creature.!token+YouCtrl")?],
            to: CardDest::Exile,
            shuffle: false,
            random_bottom: false,
            controller: None,
        };
        let back = Effect::PutInto {
            what: ObjRef::Noted,
            to: CardDest::Battlefield { tapped: false },
            controller: None,
            counters: Vec::new(),
            shuffle: false,
            transformed: false,
            below: 0,
            entering: Vec::new(),
        };
        let later = self.next_step_for(
            TriggerStep::EndStep,
            Who::Any,
            ObjRef::Noted,
            false,
            back.clone(),
        );
        let high = Effect::Seq(vec![
            back,
            Effect::Exile {
                what: ObjRef::Noted,
            },
            later.clone(),
        ]);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(group)),
                Effect::RollDice(Box::new(card_model::DiceRoll {
                    highest_only: false,
                    each_with_doubles: false,
                    subtract: false,
                    tally: None,
                    count: 1,
                    sides: 20,
                    modifier: Amount::Fixed(0),
                    difference: false,
                    choose: false,
                    rows: vec![
                        card_model::DieRow {
                            low: 1,
                            high: 9,
                            effect: later,
                            may_roll_again: false,
                        },
                        card_model::DieRow {
                            low: 10,
                            high: 20,
                            effect: high,
                            may_roll_again: false,
                        },
                    ],
                    otherwise: None,
                    then: None,
                })),
            ]),
        })
    }

    fn valid_die_result_name(&self, name: &str) -> bool {
        name.starts_with(char::is_alphabetic)
            && name.chars().all(char::is_alphanumeric)
            && matches!(
                self.face.svars.get(name).map(String::as_str),
                None | Some("Number$0")
            )
    }

    /// CR 601.2c, 706.2. The initial instruction supplies the
    /// target. The final instruction reads the intervening die result.
    pub(super) fn rolled_library_depth(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "Pump"),
                ("Cost", first.get("Cost")?),
                ("ValidTgts", first.get("ValidTgts")?),
                ("SorcerySpeed", "True"),
                ("SubAbility", next),
            ],
        )?;
        let mut chain = Chain::default();
        self.target_slots(&Rd::new(first, "Pump"), &mut chain, false)?;
        if !matches!(chain.targets.as_slice(), [TargetFilter::Permanent(_)])
            || !chain.groups.is_empty()
        {
            return None;
        }
        let roll = self.sub(next)?;
        let die = roll.get("Sides")?;
        let position = roll.get("ResultSVar")?;
        let last = roll.get("SubAbility")?;
        require_fields(
            roll,
            &[
                ("DB", "RollDice"),
                ("Sides", die),
                ("ResultSVar", position),
                ("SubAbility", last),
            ],
        )?;
        if !self.valid_die_result_name(position) {
            return None;
        }
        require_fields(
            self.sub(last)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Targeted"),
                ("Destination", "Library"),
                ("LibraryPosition", position),
            ],
        )?;
        let sides = die.parse::<u16>().ok().filter(|n| *n > 0)?;
        self.used_svars.insert(position.to_string());
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::RollDice(Box::new(card_model::DiceRoll {
                highest_only: false,
                each_with_doubles: false,
                count: 1,
                tally: None,
                sides,
                modifier: Amount::Fixed(0),
                subtract: false,
                difference: false,
                choose: false,
                rows: Vec::new(),
                otherwise: None,
                then: Some(Box::new(Effect::PutBelowByRoll(ObjRef::Target(0)))),
            })),
        })
    }

    /// D-841. The controller announces one target for all rolls.
    /// Every row writes a literal at the end, so no state escapes it.
    pub(super) fn repeat_copy_roll(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::{DiceRoll, DieRow};
        let check = first.get("RepeatCheckSVar")?;
        let next = first.get("RepeatSubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Repeat"),
                ("ValidTgts", "Creature.YouCtrl"),
                ("RepeatCheckSVar", check),
                ("RepeatSVarCompare", "GT0"),
                ("RepeatSubAbility", next),
                ("RepeatOptional", "True"),
            ],
        )?;
        if !self.trig.it_is_this
            || !self.trig.it.contains(&"TriggeredAttacker")
            || self.svar(check)? != "Number$1"
        {
            return None;
        }
        let roll = self.sub(next)?;
        let table = roll.get("ResultSubAbilities")?;
        let die = roll.get("Sides")?;
        require_fields(
            roll,
            &[
                ("DB", "RollDice"),
                ("Sides", die),
                ("ResultSubAbilities", table),
            ],
        )?;
        let sides = die.parse::<u16>().ok().filter(|n| *n > 0)?;
        let mut rows = Vec::new();
        let mut expected = 1;
        for row in table.split(',') {
            let (range, name) = row.split_once(':')?;
            let (low, high) = range.split_once('-').unwrap_or((range, range));
            let low = low.parse::<u32>().ok()?;
            let high = high.parse::<u32>().ok()?;
            if low != expected || low > high || high > u32::from(sides) {
                return None;
            }
            expected = high + 1;
            let copy = self.sub(name)?;
            let last = copy.get("SubAbility")?;
            require_fields(
                copy,
                &[
                    ("DB", "CopyPermanent"),
                    ("Defined", "Targeted"),
                    ("TokenTapped", "True"),
                    ("TokenAttacking", "True"),
                    ("NonLegendary", "True"),
                    ("AddSVars", copy.get("AddSVars")?),
                    ("AddTriggers", copy.get("AddTriggers")?),
                    ("SubAbility", last),
                ],
            )?;
            let except = self.copy_except(&Rd::new(copy, "CopyPermanent"))?;
            let store = self.sub(last)?;
            let flag = store.get("Expression")?;
            require_fields(
                store,
                &[
                    ("DB", "StoreSVar"),
                    ("SVar", check),
                    ("Type", "Number"),
                    ("Expression", flag),
                ],
            )?;
            let may_roll_again = match flag {
                "0" => false,
                "1" => true,
                _ => return None,
            };
            rows.push(DieRow {
                low,
                high,
                may_roll_again,
                effect: Effect::CopyPermanent {
                    what: CopyWhat::Obj(ObjRef::Target(0)),
                    count: Amount::Fixed(1),
                    except,
                    gains: Vec::new(),
                    tapped: true,
                    attacking: true,
                },
            });
        }
        if expected != u32::from(sides) + 1 || rows.iter().all(|row| row.may_roll_again) {
            return None;
        }
        Some(Mode {
            targets: vec![TargetFilter::Permanent(vec![
                self.permanent_selector("Creature.YouCtrl")?,
            ])],
            groups: Vec::new(),
            effect: Effect::RollDice(Box::new(DiceRoll {
                highest_only: false,
                each_with_doubles: false,
                subtract: false,
                tally: None,
                count: 1,
                sides,
                modifier: Amount::Fixed(0),
                difference: false,
                choose: false,
                rows,
                otherwise: None,
                then: None,
            })),
        })
    }

    /// D-2139. CR 115.10, 606.3. These two rows choose no targets.
    /// Require the local cleanup or the whole self-only grant.
    fn loyalty_row(&mut self, first: &'a Record) -> Option<Effect> {
        let sub = first.get("SubAbility")?;
        if let Some(damage) = first.get("NumDmg") {
            require_fields(
                first,
                &[
                    ("DB", "DealDamage"),
                    ("NumDmg", damage),
                    ("CardChoices", "Creature"),
                    ("PlayerChoices", "Player"),
                    ("SubAbility", sub),
                ],
            )?;
            let Amount::CountersOnThis(kind) = self.expr(damage)? else {
                return None;
            };
            let remove = self.sub(sub)?;
            let n = remove.get("CounterNum")?;
            let clear = remove.get("SubAbility")?;
            require_fields(
                remove,
                &[
                    ("DB", "RemoveCounter"),
                    ("CounterType", "LOYALTY"),
                    ("CounterNum", n),
                    ("SubAbility", clear),
                ],
            )?;
            require_fields(
                self.sub(clear)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
            Some(Effect::Seq(vec![
                Effect::DamageChosenCreatureOrPlayer(kind),
                Effect::RemoveCounters {
                    from: card_model::CounterSubject::Object(ObjRef::This),
                    kind: Some(CounterKind::LOYALTY),
                    count: Some(Amount::Fixed(positive_keyword_number(n)?)),
                    up_to: false,
                },
            ]))
        } else {
            let mut fields = vec![
                ("DB", "PutCounter"),
                ("CounterType", "LOYALTY"),
                ("SubAbility", sub),
            ];
            let count = if let Some(n) = first.get("CounterNum") {
                fields.push(("CounterNum", n));
                positive_keyword_number(n)?
            } else {
                1
            };
            require_fields(first, &fields)?;
            let effect = self.sub(sub)?;
            let rule = effect.get("StaticAbilities")?;
            require_fields(
                effect,
                &[
                    ("DB", "Effect"),
                    ("StaticAbilities", rule),
                    ("RememberObjects", "Self"),
                    ("ExileOnMoved", "Battlefield"),
                ],
            )?;
            let rule = self.sub(rule)?;
            let n = rule.get("Additional")?;
            require_fields(
                rule,
                &[
                    ("Mode", "NumLoyaltyAct"),
                    ("ValidCard", "Card.EffectSource"),
                    ("Additional", n),
                    ("OnlySourceAbs", "True"),
                ],
            )?;
            Some(Effect::Seq(vec![
                Effect::PutCounters {
                    what: ObjRef::This,
                    kind: CounterKind::LOYALTY,
                    count: Amount::Fixed(count),
                },
                Effect::ExtraLoyaltyUses(positive_keyword_number(n)?),
            ]))
        }
    }

    /// CR 706.1–4. A table and the instructions using a result
    /// resolve inside the roll, with no opportunity to change targets.
    pub(super) fn roll_dice(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        use card_model::{DiceRoll, DieRow, Outcome};
        if !matches!(rd.get("Defined"), None | Some("You")) {
            self.block("RollDice:roller");
            return None;
        }
        // D-2203. Count the root activation's paying mana. No
        // table or continuation consumes this batch of results.
        if !triggered
            && rd.rec.head() == Some(("AB", "RollDice"))
            && let Some(value) = rd
                .rec
                .get("Amount")
                .and_then(|s| s.strip_prefix("Count$TotalManaSpent "))
            && let Some((source, base)) = value.split_once("/Plus.")
        {
            let source = match source {
                "Treasure" => card_model::PaidSource::Treasure,
                "Creature" => card_model::PaidSource::Creature,
                "Artifact" => card_model::PaidSource::Artifact,
                _ => {
                    self.block("RollDice:unsupported mana source");
                    return None;
                }
            };
            let base = base.parse::<u8>().ok().filter(|&n| n > 0)?;
            let sides = rd
                .get("Sides")
                .unwrap_or("6")
                .parse::<u16>()
                .ok()
                .filter(|&n| n > 0)?;
            rd.get("Amount");
            return Some(Effect::RollDice(Box::new(DiceRoll {
                highest_only: false,
                each_with_doubles: false,
                count: 0,
                tally: Some(Box::new(Amount::Calc(
                    Box::new(Amount::ActivationManaFrom(source)),
                    Calc::Plus(u32::from(base)),
                ))),
                sides,
                modifier: Amount::Fixed(0),
                subtract: false,
                difference: false,
                choose: false,
                rows: vec![],
                otherwise: None,
                then: None,
            })));
        }
        if rd.rec.get("EvenOddResults") == Some("True") {
            rd.get("EvenOddResults");
            let (name, binding) = match rd.get("MaxRollsResults") {
                None => ("OddResults", Outcome::OddDice),
                Some("True") => ("MaxRolls", Outcome::MaximumDice),
                _ => return None,
            };
            if ["OddResults", "EvenResults", "MaxRolls"]
                .iter()
                .any(|key| self.face.svars.contains_key(*key))
            {
                self.block("RollDice:ambiguous result counts");
                return None;
            }
            let count = self.expr(rd.get("Amount")?)?;
            if !matches!(count, Amount::Count(_) | Amount::X | Amount::Fixed(1..=255)) {
                self.block("RollDice:unsupported tally count");
                return None;
            }
            let sides = rd
                .get("Sides")
                .unwrap_or("6")
                .parse::<u16>()
                .ok()
                .filter(|&n| n > 0)?;
            let then = self.outcome_branch(
                "RollDice tallies",
                rd.get("SubAbility")?,
                name,
                binding,
                chain,
                triggered,
            )?;
            return Some(Effect::RollDice(Box::new(DiceRoll {
                highest_only: false,
                each_with_doubles: false,
                subtract: false,
                count: 0,
                tally: Some(Box::new(count)),
                sides,
                modifier: Amount::Fixed(0),
                difference: false,
                choose: false,
                rows: Vec::new(),
                otherwise: None,
                then: Some(then),
            })));
        }
        let Some(count) = rd
            .get("Amount")
            .unwrap_or("1")
            .parse::<u8>()
            .ok()
            .filter(|n| *n > 0)
        else {
            self.block("RollDice:amount");
            return None;
        };
        let Some(sides) = rd
            .get("Sides")
            .unwrap_or("6")
            .parse::<u16>()
            .ok()
            .filter(|n| *n > 0)
        else {
            self.block("RollDice:sides");
            return None;
        };
        let difference = match rd.get("UseDifferenceBetweenRolls") {
            None => false,
            Some("True") if count == 2 => true,
            _ => {
                self.block("RollDice:difference");
                return None;
            }
        };
        let mut subtract = false;
        let modifier = match rd.get("Modifier") {
            None => Amount::Fixed(0),
            Some(name)
                if count == 1
                    && !difference
                    && rd.rec.get("ResultSubAbilities").is_some()
                    && rd.rec.get("ResultSVar").is_none()
                    && rd.rec.get("SubAbility").is_none()
                    && self.face.svars.get(name).map(String::as_str)
                        == Some("Count$ValidHand Card.YouOwn/Negative") =>
            {
                self.used_svars.insert(name.to_string());
                subtract = true;
                Amount::HandSize
            }
            Some(n) if let Ok(m) = n.parse::<u16>() => Amount::Fixed(u32::from(m)),
            Some(name)
                if matches!(
                    self.face.svars.get(name).map(String::as_str),
                    Some("Count$ValidHand Card.YouOwn" | "Count$CardsInYourHand")
                ) =>
            {
                self.used_svars.insert(name.to_string());
                Amount::HandSize
            }
            _ => {
                self.block("RollDice:modifier");
                return None;
            }
        };
        if rd.rec.get("ChosenSVar").is_some() || rd.rec.get("OtherSVar").is_some() {
            let valid_name = |name: &str| {
                name.starts_with(char::is_alphabetic)
                    && name.chars().all(char::is_alphanumeric)
                    && !self.face.svars.contains_key(name)
            };
            if count != 2
                || difference
                || self.outcome.is_some()
                || self.other_die.is_some()
                || self.has_x_cost
                || rd.rec.head() != Some(("SP", "RollDice"))
                || triggered
                || self.in_effect
                || self.in_delayed
                || rd.rec.get("ResultSVar").is_some()
                || rd.rec.get("ResultSubAbilities").is_some()
            {
                self.block("RollDice:unsupported chosen results");
                return None;
            }
            let (Some(chosen), Some(other), Some(next)) = (
                rd.get("ChosenSVar"),
                rd.get("OtherSVar"),
                rd.get("SubAbility"),
            ) else {
                self.block("RollDice:incomplete chosen results");
                return None;
            };
            if chosen == other || !valid_name(chosen) || !valid_name(other) {
                self.block("RollDice:ambiguous chosen results");
                return None;
            }
            self.other_die = Some(other);
            let then = self.outcome_branch(
                "chosen dice",
                next,
                chosen,
                Outcome::ChosenRoll,
                chain,
                false,
            );
            self.other_die = None;
            return Some(Effect::RollDice(Box::new(DiceRoll {
                highest_only: false,
                each_with_doubles: false,
                subtract: false,
                tally: None,
                count,
                sides,
                modifier,
                difference: false,
                choose: true,
                rows: Vec::new(),
                otherwise: None,
                then: Some(then?),
            })));
        }
        // CR 706.6. A fixed pair with a single retained result.
        // The other supported highest-roll table has a variable
        // count and ignores all but one in a single instruction.
        let highest_only = match rd.get("IgnoreLower") {
            None => false,
            Some("1")
                if count == 2
                    && !difference
                    && !subtract
                    && modifier == Amount::Fixed(0)
                    && rd.rec.get("ResultSubAbilities").is_some()
                    && rd.rec.get("SubAbility").is_none()
                    && rd.rec.get("ResultSVar").is_none() =>
            {
                true
            }
            _ => {
                self.block("RollDice:unsupported number of ignored rolls");
                return None;
            }
        };
        let result = match rd.get("ResultSVar") {
            None => "",
            Some(name) if self.valid_die_result_name(name) => {
                self.used_svars.insert(name.to_string());
                name
            }
            _ => {
                self.block("RollDice:result variable");
                return None;
            }
        };
        let each_with_doubles = match (rd.get("SubsForEach"), rd.get("NoteDoubles")) {
            (None, None) => false,
            (Some("True"), Some("True"))
                if count == 2
                    && triggered
                    && !highest_only
                    && !self.face.svars.contains_key("Doubles")
                    && !difference
                    && !subtract
                    && result.is_empty()
                    && rd.rec.head() == Some(("DB", "RollDice"))
                    && rd.rec.get("ResultSubAbilities").is_some()
                    && rd.rec.get("SubAbility").is_some() =>
            {
                true
            }
            _ => {
                self.block("RollDice:unsupported per-die or doubles instruction");
                return None;
            }
        };
        let mut part = |this: &mut Self, name: &str| {
            if result.is_empty()
                && !triggered
                && rd.rec.head() == Some(("AB", "RollDice"))
                && rd.rec.get("Planeswalker") == Some("True")
                && !this.in_effect
                && !this.in_delayed
                && !this.memory
                && this.granting == 0
                && this.outcome.is_none()
                && this.records.iter().any(|(n, row)| {
                    n == name
                        && (row.get("CardChoices").is_some()
                            || row.get("PlayerChoices").is_some()
                            || (row.head() == Some(("DB", "PutCounter"))
                                && row.get("SubAbility").is_some_and(|next| {
                                    this.records.iter().any(|(k, r)| {
                                        k == next && r.head() == Some(("DB", "Effect"))
                                    })
                                })))
                })
            {
                let found = this.sub(name).and_then(|row| this.loyalty_row(row));
                if found.is_none() {
                    this.block("RollDice:unsupported loyalty result");
                }
                return found.map(Box::new);
            }
            if result.is_empty()
                && !triggered
                && rd.rec.head() == Some(("AB", "RollDice"))
                && !this.in_effect
                && !this.in_delayed
                && this.granting == 0
                && this.outcome.is_none()
                && this.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "ChangeZone"))
                        && r.get("Origin") == Some("Library")
                        && r.get("RememberChanged") == Some("True")
                        && r.get("Destination") == Some("Library")
                })
            {
                let found = this.roll_artifact_search(name);
                if found.is_none() {
                    this.block("RollDice:unsupported artifact search");
                }
                return found;
            }
            if result.is_empty()
                && !triggered
                && rd.rec.head() == Some(("AB", "RollDice"))
                && !this.in_effect
                && !this.in_delayed
                && this.granting == 0
                && this.outcome.is_none()
                && this
                    .records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "StoreSVar")))
            {
                let found = this.roll_exile_limit(name);
                if found.is_none() {
                    this.block("RollDice:unsupported exile cast limit");
                }
                return found;
            }
            if result.is_empty()
                && triggered
                && rd.rec.head() == Some(("DB", "RollDice"))
                && rd.rec.get("SubAbility").is_none()
                && !this.in_effect
                && !this.in_delayed
                && !this.memory
                && this.granting == 0
                && this.outcome.is_none()
                && chain.targets.is_empty()
                && chain.noted_at.is_none()
                && this.records.iter().any(|(n, row)| {
                    n == name
                        && row.head() == Some(("DB", "Dig"))
                        && row.get("DestinationZone") == Some("Exile")
                        && row.get("RememberChanged") == Some("True")
                })
            {
                let found = this.roll_exile_turn(name);
                if found.is_none() {
                    this.block("RollDice:unsupported exile and turn permission");
                }
                return found;
            }
            this.outcome_branch("RollDice", name, result, Outcome::Roll, chain, triggered)
        };
        let mut rows: Vec<DieRow> = Vec::new();
        let mut otherwise = None;
        if let Some(table) = rd.get("ResultSubAbilities") {
            for row in table.split(',') {
                let Some((range, name)) = row.split_once(':') else {
                    self.block("RollDice:table");
                    return None;
                };
                if range == "Else" {
                    if otherwise.is_some() {
                        self.block("RollDice:duplicate Else");
                        return None;
                    }
                    otherwise = Some(part(self, name)?);
                    continue;
                }
                let (a, b) = range.split_once('-').unwrap_or((range, range));
                let (Ok(low), Ok(high)) = (a.parse::<u32>(), b.parse::<u32>()) else {
                    self.block("RollDice:range");
                    return None;
                };
                if low > high || rows.iter().any(|r| r.low <= high && low <= r.high) {
                    self.block("RollDice:ambiguous ranges");
                    return None;
                }
                rows.push(DieRow {
                    low,
                    high,
                    effect: *part(self, name)?,
                    may_roll_again: false,
                });
            }
        }
        let then = match rd.get("SubAbility") {
            Some(name) if each_with_doubles => {
                let bonus = self.sub(name)?;
                let word = bonus.get("KW")?;
                require_fields(
                    bonus,
                    &[
                        ("DB", "Pump"),
                        ("KW", word),
                        ("ConditionCheckSVar", "Doubles"),
                    ],
                )?;
                let keywords = super::keywords(word)?;
                Some(Box::new(Effect::Apply {
                    what: ObjRef::This,
                    effects: vec![card_model::ContinuousEffect::AddKeywords(keywords)],
                    until_end_of_turn: true,
                }))
            }
            Some(name)
                if !result.is_empty()
                    && triggered
                    && self.trig.combat_source
                    && self.trig.it.contains(&"TriggeredSource")
                    && self.trig.amount == Some("TriggerCount$DamageAmount")
                    && self.records.iter().any(|(key, r)| {
                        key == name
                            && r.head() == Some(("DB", "MultiplyCounter"))
                            && r.get("ConditionCheckSVar") == Some(result)
                    }) =>
            {
                let double = self.sub(name)?;
                let test = double.get("ConditionSVarCompare")?;
                let threshold = test.strip_prefix("GT")?;
                let kind = double.get("CounterType")?;
                require_fields(
                    double,
                    &[
                        ("DB", "MultiplyCounter"),
                        ("Defined", "TriggeredSourceLKICopy"),
                        ("CounterType", kind),
                        ("ConditionCheckSVar", result),
                        ("ConditionSVarCompare", test),
                    ],
                )?;
                // D-1837. LimitMax simulates the named exception on
                // an unmodified die. Preserve the actual printed
                // equality when a replacement increases the result.
                if count != 1
                    || sides <= 1
                    || !rows.is_empty()
                    || otherwise.is_some()
                    || modifier != Amount::Fixed(0)
                    || difference
                    || subtract
                    || self.svar(threshold)?
                        != format!("TriggerCount$DamageAmount/LimitMax.{}", sides - 1)
                    || !self.oracle_says(&format!(
                        "the result is greater than the damage dealt or the result is {sides},"
                    ))
                {
                    self.block("RollDice:unsupported damage comparison");
                    return None;
                }
                Some(Box::new(Effect::If {
                    test: Condition::RollBeatsDamageOrEquals(sides),
                    then: Box::new(Effect::DoubleCounters {
                        what: ObjRef::Triggering,
                        kind: Some(self.counter_kind(Some(kind))?),
                    }),
                }))
            }
            Some(name) if !result.is_empty() => Some(self.outcome_branch(
                "RollDice continuation",
                name,
                result,
                Outcome::Roll,
                chain,
                triggered,
            )?),
            _ => None,
        };
        if subtract && (rows.is_empty() || rows.iter().any(|r| r.low == 0) || otherwise.is_none()) {
            self.block("RollDice:subtraction needs positive rows and a fallback");
            return None;
        }
        if !result.is_empty() && rows.is_empty() && otherwise.is_none() && then.is_none() {
            self.block("RollDice:result outside this roll");
            return None;
        }
        Some(Effect::RollDice(Box::new(DiceRoll {
            highest_only,
            each_with_doubles,
            subtract,
            tally: None,
            count,
            sides,
            modifier,
            difference,
            choose: false,
            rows,
            otherwise,
            then,
        })))
    }

    /// CR 705.2 (2026-11-06). The flipper calls unless the
    /// instruction only asks about the face of the coin.
    pub(super) fn flip_coin(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        use card_model::Outcome;
        if rd.rec.get("ValidTgts").is_some() {
            self.target(rd, chain, false)?;
            if chain.fresh_group.is_some() {
                self.block("FlipCoin:multiple targets");
                return None;
            }
        }
        let who = match (rd.get("Flipper"), rd.get("Defined")) {
            (None, None | Some("You")) => PlayerRef::You,
            (Some(flipper @ ("You" | "TriggeredActivator" | "TriggeredPlayer")), None) => {
                self.one_player(flipper, chain, triggered, "FlipCoin:flipper ")?
            }
            _ => {
                self.block("FlipCoin:flipper");
                return None;
            }
        };
        let no_call = match rd.get("NoCall") {
            None => false,
            Some("True") => true,
            _ => {
                self.block("FlipCoin:NoCall");
                return None;
            }
        };
        let amount = rd.get("Amount");
        let count = match (rd.get("FlipUntilYouLose"), amount) {
            (None, None) => Some(1),
            (None, Some(n)) => match n.parse::<u8>() {
                Ok(n) if n > 0 => Some(u32::from(n)),
                _ => {
                    self.block("FlipCoin:amount");
                    return None;
                }
            },
            (Some("True"), None) if !no_call => None,
            _ => {
                self.block("FlipCoin:until");
                return None;
            }
        };
        let mut side = |key: &'a str, variable: &'a str, result: Outcome| {
            let Some(name) = rd.get(key) else {
                return Some(Box::new(Effect::Seq(Vec::new())));
            };
            if triggered
                && result == Outcome::Wins
                && who == PlayerRef::You
                && count == Some(1)
                && !self.memory
                && !self.in_effect
                && !self.in_delayed
                && self.granting == 0
                && chain.targets.is_empty()
                && chain.effects.is_empty()
                && chain.noted_at.is_none()
                && rd.rec.get("SubAbility").is_none()
                && self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "ChangeZone"))
                        && r.get("RememberChanged") == Some("True")
                        && r.get("Optional") == Some("True")
                })
            {
                let action = self.optional_transformed_return(name);
                if action.is_none() {
                    self.block("FlipCoin:unsupported optional exile or transformed return");
                }
                return action.map(Box::new);
            }
            self.outcome_branch("FlipCoin", name, variable, result, chain, triggered)
        };
        let (won_or_heads, lost_or_tails) = if no_call {
            // FlipCoinEffect binds X only with an explicit Amount.
            let x = if amount.is_some() { "X" } else { "" };
            (
                side("HeadsSubAbility", x, Outcome::Heads)?,
                side("TailsSubAbility", x, Outcome::Tails)?,
            )
        } else {
            (
                side("WinSubAbility", "Wins", Outcome::Wins)?,
                side("LoseSubAbility", "Losses", Outcome::Losses)?,
            )
        };
        Some(Effect::FlipCoin {
            who,
            count,
            no_call,
            won_or_heads,
            lost_or_tails,
        })
    }

    /// D-1393. The remembered object is local to this branch.
    /// The optional action exiles the source, not another permanent.
    fn optional_transformed_return(&mut self, name: &str) -> Option<Effect> {
        let exile = self.sub(name)?;
        let back = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("RememberChanged", "True"),
                ("Optional", "True"),
                ("SubAbility", back),
            ],
        )?;
        let back = self.sub(back)?;
        let clean = back.get("SubAbility")?;
        require_fields(
            back,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("Defined", "Remembered"),
                ("Transformed", "True"),
                ("ForgetOtherRemembered", "True"),
                ("SubAbility", clean),
            ],
        )?;
        require_fields(
            self.sub(clean)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Effect::May(Box::new(Effect::IfDone {
            first: Box::new(Effect::Note(Box::new(Effect::Exile { what: ObjRef::This }))),
            then: Box::new(Effect::PutInto {
                what: ObjRef::Noted,
                to: CardDest::Battlefield { tapped: false },
                controller: None,
                shuffle: false,
                counters: vec![],
                transformed: true,
                below: 0,
                entering: vec![],
            }),
        })))
    }

    /// The binding exists only in this branch. Keep any earlier
    /// targets, and do not let a condition on the parent lose its object.
    fn outcome_branch(
        &mut self,
        api: &str,
        name: &str,
        variable: &'a str,
        result: card_model::Outcome,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Box<Effect>> {
        if self.outcome.is_some()
            || (result != card_model::Outcome::Roll && self.face.svars.contains_key(variable))
        {
            self.block(format!("{api}:nested or ambiguous result"));
            return None;
        }
        let pending = self.pending_is.take();
        self.outcome = Some((variable, result));
        let branch = self.branch(name, chain, triggered, api);
        self.outcome = None;
        self.pending_is = pending;
        branch.map(Box::new)
    }
}

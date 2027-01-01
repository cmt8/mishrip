//! Player designations, turn structure and game outcomes.

use super::super::{Chain, Rd, Tx, require_fields};
use super::Link;
use card_model::{Amount, Condition, Effect, PlayerRef, TargetFilter};

impl<'a> Tx<'a> {
    pub(super) fn change_day_night(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        // CR 732.1a. Switching is decided during resolution.
        use card_model::DayNightChange;
        let change = match rd.get("Value") {
            Some("Day") => DayNightChange::Day,
            Some("Night") => DayNightChange::Night,
            Some("Switch")
                if self
                    .oracle_says("if it's night, it becomes day. otherwise, it becomes night.") =>
            {
                DayNightChange::Switch
            }
            _ => {
                self.block("DayTime:unsupported designation");
                return None;
            }
        };
        Some(Effect::ChangeDayNight(change))
    }

    pub(super) fn venture_link(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        if !matches!(rd.get("Defined"), None | Some("You")) || rd.rec.get("ValidTgts").is_some() {
            self.block("Venture:expected the ability controller");
            return None;
        }
        self.tokens
            .extend(card_model::Dungeon::TOKENS.into_iter().map(String::from));
        Some(Effect::Venture)
    }

    pub(super) fn take_initiative(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        if rd.rec.get("Defined").is_some() || rd.rec.get("ValidTgts").is_some() {
            self.block("TakeInitiative:expected controller");
            return None;
        }
        self.tokens
            .insert(card_model::UndercityRoom::TREASURE.into());
        self.tokens
            .insert(card_model::UndercityRoom::SKELETON.into());
        Some(Effect::TakeInitiative {
            who: PlayerRef::You,
        })
    }

    pub(super) fn become_monarch(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        // CR 726.3: a single defined or targeted player. Several
        // simultaneous recipients would need a separate ordering rule.
        let who = match self.target(rd, chain, false) {
            Some(slot) => PlayerRef::Target(slot),
            None => self.player(rd, chain, triggered)?,
        };
        let single = match who {
            PlayerRef::Target(i) => {
                matches!(
                    chain.targets.get(i as usize),
                    Some(TargetFilter::Player | TargetFilter::Opponent)
                ) && !chain.groups.iter().any(|g| {
                    g.variable.is_some() || (g.first <= i && i < g.first + g.count && g.count > 1)
                }) && (rd.rec.get("Defined") != Some("Targeted") || chain.targets.len() == 1)
            }
            PlayerRef::You
            | PlayerRef::TriggeringPlayer
            | PlayerRef::TriggeringController
            | PlayerRef::OwnerOf(_)
            | PlayerRef::ControllerOf(_) => true,
            _ => false,
        };
        if !single {
            self.block("BecomeMonarch:expected one player");
            return None;
        }
        Some(Effect::BecomeMonarch { who })
    }

    pub(super) fn win_game(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let who = self.player_subject(rd, chain, triggered)?;
        if matches!(
            who,
            PlayerRef::Each
                | PlayerRef::EachOpponent
                | PlayerRef::NotedControllers
                | PlayerRef::NotNotedControllers
        ) {
            self.block("WinsGame:multiple players");
            return None;
        }
        Some(Effect::WinGame { who })
    }

    pub(super) fn lose_game(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        unless: (Option<&str>, Option<&str>, bool),
    ) -> Option<Effect> {
        let rec = rd.rec;
        // Delayed compulsory payments are read in delayed_tail.
        if unless.0.is_some() {
            self.block("LosesGame:unrecognized payment");
            return None;
        }
        let (who, at_life) = if triggered
            && !self.in_effect
            && rec.get("Defined") == Some("Player.attackedBySourceThisTurn")
        {
            rd.get("Defined");
            (PlayerRef::AttackedBySourceThisTurn, None)
        } else if let Some(n) = rec
            .get("Defined")
            .and_then(|s| s.strip_prefix("Player.lifeEQ"))
        {
            let Ok(n) = n.parse::<i32>() else {
                self.block("LosesGame:life predicate");
                return None;
            };
            rd.get("Defined");
            (PlayerRef::Each, Some(n))
        } else {
            (self.player_subject(rd, chain, triggered)?, None)
        };
        // CR 608.2m. A following instruction may need a
        // departed player to make choices (CR 800.4f–g). Only
        // handle a fixed life change to everyone remaining.
        if let Some(next) = rec.get("SubAbility") {
            let link = self.sub(next)?;
            if !matches!(link.head(), Some(("DB", "LoseLife" | "GainLife")))
                || link.get("Defined") != Some("Player")
                || link
                    .get("LifeAmount")
                    .is_none_or(|s| s.parse::<u32>().is_err())
                || link.params.len() != 3
            {
                self.block("LosesGame:continuation");
                return None;
            }
        }
        Some(Effect::LoseGame { who, at_life })
    }

    pub(super) fn control_player(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let who = self.player_subject(rd, chain, triggered)?;
        if !matches!(who, PlayerRef::Target(_)) {
            self.block("ControlPlayer:expected a target");
            return None;
        }
        Some(if rec.get("Combat") == Some("True") {
            rd.get("Combat");
            Effect::ControlNextCombat { who }
        } else {
            Effect::ControlNextTurn { who, extra: false }
        })
    }

    pub(super) fn end_turn(
        &mut self,
        rd: &Rd<'a>,
        unless: (Option<&str>, Option<&str>, bool),
    ) -> Option<Effect> {
        let rec = rd.rec;
        // CR 725.1. No further work can be left on this resolution.
        if rec.get("SubAbility").is_some() || unless.0.is_some() {
            self.block("EndTurn:unsupported continuation or payment");
            return None;
        }
        let active_may = match (rd.get("Defined"), rd.get("Optional")) {
            (None, None) => false,
            (Some("ActivePlayer"), Some("True")) => true,
            _ => {
                self.block("EndTurn:expected an instruction or the active player's choice");
                return None;
            }
        };
        Some(Effect::EndTurn { active_may })
    }

    pub(super) fn extra_turns(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        condition: &Option<Condition>,
        turn: &Option<Condition>,
        unless: (Option<&str>, Option<&str>, bool),
        link: Link<'_>,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let Link {
            kind,
            triggered,
            root,
        } = link;
        let who = self.player_subject(rd, chain, triggered)?;
        let Some(n) = rd.get("NumTurns") else {
            self.block("AddTurn:no count");
            return None;
        };
        let count = self.amount(n, chain)?;
        let has_rule = [
            "SkipUntap",
            "ExtraTurnDelayedTrigger",
            "ExtraTurnDelayedTriggerExecute",
        ]
        .iter()
        .any(|key| rec.get(key).is_some());
        let special = if has_rule {
            if kind != "SP"
                || !root
                || who != PlayerRef::You
                || count != Amount::Fixed(1)
                || condition.is_some()
                || turn.is_some()
                || unless.0.is_some()
                || rec.get("SubAbility").is_some()
            {
                self.block("AddTurn:special turn on another instruction");
                return None;
            }
            Some(self.extra_turn_rule(rd)?)
        } else {
            None
        };
        Some(Effect::ExtraTurns {
            who,
            count,
            special,
        })
    }

    pub(super) fn roll_planar_die(
        &mut self,
        rd: &Rd<'a>,
        kind: &str,
        triggered: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        if triggered
            || self.in_spell
            || self.in_effect
            || self.in_delayed
            || kind != "AB"
            || require_fields(
                rec,
                &[
                    ("AB", "RollPlanarDice"),
                    ("Cost", "T"),
                    ("SorcerySpeed", "True"),
                ],
            )
            .is_none()
        {
            self.block("RollPlanarDice:unsupported activation or result");
            return None;
        }
        Some(Effect::RollPlanarDie)
    }

    pub(super) fn roll_dice_link(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        condition: &Option<Condition>,
        turn: &Option<Condition>,
        unless: (Option<&str>, Option<&str>, bool),
    ) -> Option<Effect> {
        let rec = rd.rec;
        if (rec.get("ResultSVar").is_some()
            || rec.get("ChosenSVar").is_some()
            || rec.get("EvenOddResults") == Some("True"))
            && rec.get("SubAbility").is_some()
            && (condition.is_some() || turn.is_some() || unless.0.is_some())
        {
            self.block("RollDice:conditional result");
            return None;
        }
        self.roll_dice(rd, chain, triggered)
    }
}

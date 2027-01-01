//! Create tokens and select objects or named cards to copy.

use super::super::{Chain, Rd, Tx, require_fields};
use super::Link;
use card_model::{
    Amount, CardDest, CardZone, Cmp, Condition, CopyExcept, CopyWhat, Effect, ObjRef, PlayerRef,
    TargetFilter, TargetGroup, TriggerStep, Who,
};

impl<'a> Tx<'a> {
    pub(super) fn incubate_effect(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let who = match rd.rec.get("Defined") {
            None | Some("You" | "TargetedController") => self.player(rd, chain, triggered)?,
            Some(_) => {
                self.block("Incubate:player");
                return None;
            }
        };
        let count = match rd.get("Amount") {
            Some(s) if s.starts_with("Count$Valid ") && chain.x.is_none() => {
                let amount = self.expr_text(s, 0)?;
                // Read the count once for both repetitions (CR 608.2h).
                chain.x = Some((s.to_string(), amount));
                chain.x_at = chain.effects.len();
                Amount::X
            }
            Some(n) => self.amount(n, chain)?,
            None => {
                self.block("Incubate:missing amount");
                return None;
            }
        };
        if count.per_player() {
            self.block("Incubate:per-player amount");
            return None;
        }
        let count = if matches!(&count, Amount::Noted(s) if s.is_empty())
            && matches!(chain.effects.as_slice(), [Effect::Note(inner)]
                if matches!(inner.as_ref(), Effect::MoveAll{from:CardZone::Battlefield, to:CardDest::Exile,..}))
        {
            Amount::NotedExiledPermanents
        } else {
            count
        };
        let token = "incubator_c_0_0_a_phyrexian".to_string();
        self.ordinary_token(&token);
        let times = match rd.get("Times") {
            None | Some("1" | "2") => None,
            Some(n)
                if matches!(count, Amount::Fixed(_))
                    && who == PlayerRef::You
                    && ((n == "X" && self.has_x_cost && self.svar(n) == Some("Count$xPaid"))
                        || n.parse::<u32>().is_ok_and(|v| v > 1))
                    && let Some(times @ (Amount::Fixed(2..) | Amount::X)) =
                        self.amount(n, chain) =>
            {
                Some(Box::new(times))
            }
            Some(_) => {
                self.block("Incubate:repetitions");
                return None;
            }
        };
        let one = Effect::Incubate {
            token,
            count,
            who,
            times,
        };
        Some(if rd.rec.get("Times") == Some("2") {
            Effect::Seq(vec![one.clone(), one])
        } else {
            one
        })
    }

    pub(super) fn investigate_effect(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let who = match self.target(rd, chain, false) {
            Some(i)
                if matches!(
                    chain.targets[i as usize],
                    TargetFilter::Player | TargetFilter::Opponent
                ) =>
            {
                PlayerRef::Target(i)
            }
            Some(_) => {
                self.block("Investigate:target");
                return None;
            }
            None => self.player(rd, chain, triggered)?,
        };
        let count = self.amount(rd.get("Num").unwrap_or("1"), chain)?;
        let optional = rd.get("Optional").is_some();
        // Optional is a separate choice per player per action, not one choice
        // for the instruction. Compile that choice only where there is one.
        if optional
            && (count != Amount::Fixed(1)
                || matches!(
                    who,
                    PlayerRef::Each
                        | PlayerRef::EachOpponent
                        | PlayerRef::NotedControllers
                        | PlayerRef::NotNotedControllers
                ))
        {
            self.block("param:Investigate.Optional for several actions");
            return None;
        }
        let token = "c_a_clue_draw".to_string();
        self.ordinary_token(&token);
        let e = Effect::Investigate { token, count, who };
        Some(match (optional, who) {
            (false, _) => e,
            (true, PlayerRef::You) => Effect::May(Box::new(e)),
            (true, _) => Effect::PlayerMay {
                who,
                effect: Box::new(e),
            },
        })
    }

    pub(super) fn copy_named_permanent(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let name = rd.get("DefinedName")?;
        if name.is_empty()
            || name.contains('/')
            || name.chars().any(char::is_control)
            || matches!(
                name,
                "Treasure"
                    | "Food"
                    | "Gold"
                    | "Walker"
                    | "Shard"
                    | "Clue"
                    | "Blood"
                    | "Powerstone"
                    | "Incubator"
                    | "Cursed Role"
                    | "Monster Role"
                    | "Royal Role"
                    | "Sorcerer Role"
                    | "Virtuous Role"
                    | "Wicked Role"
                    | "Young Hero Role"
                    | "Map"
                    | "Junk"
                    | "Lander"
                    | "Mutagen"
                    | "Vibranium"
                    | "Heartwood"
            )
        {
            self.block("CopyPermanent:expected nonpredefined token name");
            return None;
        }
        let count = rd
            .get("NumCopies")
            .unwrap_or("1")
            .parse::<u32>()
            .ok()
            .filter(|&n| n > 0)?;
        let count = Amount::Fixed(count);
        let who = PlayerRef::You;
        let token = format!("{}{name}", card_model::NAMED_TOKEN_PREFIX);
        self.tokens.insert(token.clone());
        Some(match rd.get("TokenTapped") {
            None => Effect::CreateToken { token, count, who },
            Some("True") => Effect::CreateTappedToken { token, count, who },
            _ => {
                self.block("CopyPermanent:unsupported tapped flag");
                return None;
            }
        })
    }

    pub(super) fn clone_matching(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        kind: &str,
        root: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let valid = rd.get("CloneTarget")?.strip_prefix("Valid ")?;
        // CR 608.2b–c, 611.2c. The only target is the model,
        // either here or earlier in this same instruction chain.
        let others = match valid {
            "Creature.NotDefinedTargeted" => Some("Creature"),
            "Creature.YouCtrl+NotDefinedTargeted" => Some("Creature.YouCtrl"),
            _ => None,
        };
        if (!chain.targets.is_empty() && others.is_none()) || rec.get("SubAbility").is_some() {
            self.block("Clone:unexpected group copy sequence");
            return None;
        }
        let until_end_of_turn = self.copy_duration(rd)?;
        let mut except = Vec::new();
        let (target, optional) = match rd.get("Choices") {
            None if others.is_some()
                && rd.get("Defined") == Some("Targeted")
                && until_end_of_turn =>
            {
                let slot = if root && chain.targets.is_empty() {
                    let text = rd.get("ValidTgts")?;
                    if !matches!(
                        text,
                        "Creature"
                            | "Creature.YouCtrl"
                            | "Creature.nonLegendary"
                            | "Creature.nonLegendary+YouCtrl"
                    ) {
                        return None;
                    }
                    self.target_slots_of(text, 1, 1, chain, false, false)?
                } else if !root
                    && chain.target_moved.is_none()
                    && chain.groups.is_empty()
                    && matches!(
                        chain.targets.as_slice(),
                        [TargetFilter::Creature | TargetFilter::Permanent(_)]
                    )
                {
                    chain.refers_to_targets.set(true);
                    0
                } else {
                    self.block("Clone:expected one creature model");
                    return None;
                };
                match rd.get("NonLegendary") {
                    None => {}
                    Some("True") => except.push(CopyExcept::NotLegendary),
                    _ => return None,
                }
                (Some(slot), false)
            }
            Some(choices)
                if choices == valid
                    && matches!(valid, "Card.token+YouCtrl" | "Creature.YouCtrl")
                    && rd.get("ExcludeChosen") == Some("True") =>
            {
                rd.get("ChoiceTitle");
                let optional = match rd.get("ChoiceOptional") {
                    None => false,
                    Some("True") => true,
                    _ => {
                        self.block("Clone:unsupported group choice");
                        return None;
                    }
                };
                (None, optional)
            }
            // D-1532. Target the model only. A nonland model
            // you control is itself among the recipients.
            None if root
                && kind == "SP"
                && self.in_spell
                && !triggered
                && !self.in_effect
                && !self.in_delayed
                && self.granting == 0
                && valid == "Permanent.nonLand+YouCtrl"
                && rd.get("Defined") == Some("Targeted")
                && rd.get("ValidTgts") == Some("Permanent.nonAura")
                && !until_end_of_turn =>
            {
                let slot = self.target_slots_of("Permanent.nonAura", 1, 1, chain, false, false)?;
                (Some(slot), false)
            }
            None if root
                && kind == "AB"
                && !triggered
                && valid == "Equipment.token+YouCtrl"
                && rd.get("Defined") == Some("Targeted")
                && rd.get("ValidTgts") == Some("Equipment.YouCtrl")
                && until_end_of_turn =>
            {
                let slot = self.target_slots_of("Equipment.YouCtrl", 1, 1, chain, false, false)?;
                (Some(slot), false)
            }
            _ => {
                self.block("Clone:unsupported group recipients");
                return None;
            }
        };
        let affected = self.permanent_selector(others.unwrap_or(valid))?;
        Some(Effect::CopyMatching {
            affected,
            target,
            exclude_target: others.is_some(),
            except,
            optional,
            until_end_of_turn,
        })
    }

    pub(super) fn clone_parent_target(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        kind: &str,
        root: bool,
    ) -> Option<Effect> {
        rd.get("CloneTarget");
        let distinct = match rd.get("TargetUnique") {
            Some("True") => true,
            None => self.oracle_says("copy of another target "),
            _ => false,
        };
        if !distinct
            || triggered
            || root
            || kind != "DB"
            || !chain.groups.is_empty()
            || rd.rec.get("SubAbility").is_some()
            || !chain
                .effects
                .iter()
                .all(|e| matches!(e,Effect::Seq(v) if v.is_empty()))
        {
            self.block("Clone:expected two distinct mandatory permanent targets");
            return None;
        }
        let recipient = self.parent_permanent(chain)?;
        let model = self.target_slots_of(rd.get("ValidTgts")?, 1, 1, chain, false, false)?;
        if !matches!(
            chain.targets.get(model as usize),
            Some(TargetFilter::Creature | TargetFilter::Permanent(_))
        ) {
            self.block("Clone:the second target must be a permanent");
            return None;
        }
        chain.groups.push(TargetGroup {
            first: recipient,
            count: 2,
            min: 2,
            one_graveyard: false,
            variable: None,
            division: None,
            pair: None,
        });
        Some(Effect::BecomeCopy {
            recipient: Some(recipient),
            what: ObjRef::Target(model),
            except: self.copy_except(rd)?,
            keep_ability: false,
            until_end_of_turn: self.copy_duration(rd)?,
        })
    }

    pub(super) fn attackers_per_opponent(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        rd.get("TokenOwner");
        rd.get("TokenAttacking");
        let token = rd.get("TokenScript")?;
        let count = rd
            .get("TokenAmount")
            .unwrap_or("1")
            .parse::<u32>()
            .ok()
            .filter(|&n| n > 0)?;
        let tapped = match rd.get("TokenTapped") {
            None => false,
            Some("True") => true,
            _ => {
                self.block("Token:unsupported tapped flag");
                return None;
            }
        };
        self.ordinary_token(token);
        Some(Effect::CreateAttackersPerOpponent {
            token: token.into(),
            count,
            tapped,
            assignment: card_model::AttackAssignment::AttackedOpponent,
        })
    }

    pub(super) fn create_blocker(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        rd.get("TokenBlocking");
        rd.get("TokenOwner");
        let token = rd.get("TokenScript")?;
        self.ordinary_token(token);
        Some(Effect::CreateBlockingToken {
            token: token.into(),
        })
    }

    pub(super) fn copy_attacking(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let rec = rd.rec;
        let power = rd.get("SetPower")?;
        let toughness = rd.get("SetToughness")?;
        require_fields(
            rec,
            &[
                ("DB", "CopyPermanent"),
                (
                    "ValidTgts",
                    "Creature.!token+attacking TriggeredAttackedTarget",
                ),
                ("SetPower", power),
                ("SetToughness", toughness),
                ("TokenTapped", "True"),
                ("TokenAttacking", "TriggeredAttackedTarget"),
                ("AtEOT", "Sacrifice"),
            ],
        )?;
        for key in ["ValidTgts", "TokenTapped", "TokenAttacking", "AtEOT"] {
            rd.get(key);
        }
        chain.targets.push(TargetFilter::NontokenAttackingPlayer);
        let copy = Effect::CopyPermanent {
            what: CopyWhat::AttackingSamePlayer,
            count: Amount::Fixed(1),
            except: vec![CopyExcept::SetPT {
                power: power.parse().ok()?,
                toughness: toughness.parse().ok()?,
            }],
            gains: vec![],
            tapped: true,
            attacking: true,
        };
        Some(self.at_end_of_turn(copy, "Sacrifice", TriggerStep::EndStep, Who::Any))
    }

    pub(super) fn destroy_and_copy(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        condition: &mut Option<Condition>,
    ) -> Option<Effect> {
        rd.get("Defined");
        let dead = matches!(&*condition, Some(Condition::Compare { amount:Amount::Noted(sels),
        cmp:Cmp::AtLeast,n:1}) if sels.is_empty());
        let previous = matches!(chain.effects.as_slice(),[Effect::Note(destroyed)]
        if matches!(**destroyed,Effect::Destroy {what:ObjRef::Target(0)}));
        let count = rd.get("NumCopies").unwrap_or("1").parse::<u32>();
        let Ok(count @ 1..) = count else {
            self.block("CopyPermanent:expected fixed positive copy count");
            return None;
        };
        if !dead
            || !previous
            || !self.memory
            || chain.targets.len() != 1
            || rd.get("Controller") != Some("TargetedController")
            || rd.get("SetPower").and_then(|v| self.svar(v))
                != Some("RememberedLKI$CardPower/HalfUp")
            || rd.get("SetToughness").and_then(|v| self.svar(v))
                != Some("RememberedLKI$CardToughness/HalfUp")
        {
            self.block("CopyPermanent:unsupported remembered destruction");
            return None;
        }
        *condition = None;
        chain.refers_to_targets.set(true);
        Some(Effect::CopyPermanent {
            what: CopyWhat::DeadWithHalfStats,
            count: Amount::Fixed(count),
            except: Vec::new(),
            gains: Vec::new(),
            tapped: false,
            attacking: false,
        })
    }

    pub(super) fn become_cast_spell(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        link: Link<'_>,
    ) -> Option<Effect> {
        let Link {
            kind,
            triggered,
            root,
        } = link;
        rd.get("CloneTarget");
        rd.get("Defined");
        if !triggered
            || !self.trig.spell
            || !root
            || kind != "DB"
            || rd.get("Duration") != Some("UntilEndOfTurn")
            || rd.rec.get("SubAbility").is_some()
            || self.target_slots(rd, chain, false)? != 0
            || !matches!(
                chain.targets.as_slice(),
                [TargetFilter::Permanent(_) | TargetFilter::Creature]
            )
        {
            self.block("Clone:expected one recipient of a cast spell copy");
            return None;
        }
        Some(Effect::BecomeCastSpell)
    }

    pub(super) fn become_linked_creature(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        rd.get("ChoiceZone");
        rd.get("Choices");
        rd.get("ChoiceTitle");
        Some(Effect::Seq(vec![
            Effect::ChooseLinkedCreatureForX,
            Effect::BecomeCopy {
                recipient: None,
                what: ObjRef::Noted,
                except: Vec::new(),
                keep_ability: false,
                until_end_of_turn: false,
            },
        ]))
    }
}

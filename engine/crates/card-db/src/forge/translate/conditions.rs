//! Check static, activation and resolution conditions, including the
//! event operands available to each.

use super::{
    ENTERING_NAME_CHECK, Rd, SourceCheck, Tx, ability_word_condition, card_type, event_controlled,
    monarch_condition, positive_keyword_number, trigger_source_status,
};
use card_model::{
    Amount, Calc, CardType, CardZone, Cmp, Condition, Entered, Measure, ObjRef, PlayerRef,
    Selector, Who,
};

impl<'a> Tx<'a> {
    /// D-453, D-2579. A maximum over registered players, including
    /// opponents who have left the game, is an individual threshold.
    pub(super) fn individual_life_loss(
        &mut self,
        name: &str,
        comparison: &str,
    ) -> Option<(bool, u32)> {
        let opponent = match self.svar(name)? {
            "PlayerCountRegisteredOpponents$HighestLifeLostThisTurn" => true,
            "PlayerCountDefinedRegistered$HighestLifeLostThisTurn" => false,
            _ => {
                self.block("trig:whose individual life loss");
                return None;
            }
        };
        let (Cmp::AtLeast, at_least @ 1..) = self.compare(comparison)? else {
            self.block("trig:individual life loss threshold");
            return None;
        };
        Some((opponent, at_least))
    }

    // ------------------------------------------------------------------ conditions, costs

    /// "As long as …" on a static ability: `IsPresent$` (also "no …": `PresentCompare$
    /// EQ0`, `LE<n>`), or one of Forge's named conditions.
    pub(super) fn static_condition(&mut self, rd: &Rd<'a>) -> Option<Option<Condition>> {
        self.static_test(rd, true)
    }

    /// CR 508.1c, 509.1b. Restrictions use the finished layer view.
    /// A condition on a lasting effect must not depend on its departed source.
    pub(super) fn combat_condition(&mut self, rd: &Rd<'a>) -> Option<Option<Condition>> {
        if !matches!(rd.get("Secondary"), None | Some("True" | "False")) {
            self.block("static:combat Secondary");
            return None;
        }
        if self.in_effect {
            return Some(None);
        }
        // CR 500.7 (2026-11-06). Pending turns and combat
        // phases do not determine whether this turn itself is extra.
        if rd.rec.get("Condition") == Some("ExtraTurn") {
            rd.get("Condition");
            return Some(Some(Condition::ExtraTurn));
        }
        self.static_test(rd, false)
    }

    pub(super) fn static_test(
        &mut self,
        rd: &Rd<'a>,
        in_layers: bool,
    ) -> Option<Option<Condition>> {
        let named = match rd.get("Condition") {
            None => None,
            Some("PlayerTurn") => Some(Condition::YourTurn),
            Some("Monarch") => Some(monarch_condition(Who::You)),
            Some("NotPlayerTurn") => Some(Condition::NotYourTurn),
            Some(other) => match ability_word_condition(other) {
                Some(c) => Some(c),
                None => {
                    self.block(format!("condition:{other}"));
                    return None;
                }
            },
        };
        // "N or fewer": only for permanents on the battlefield.
        let at_most = match (rd.rec.get("IsPresent"), rd.rec.get("PresentCompare")) {
            (Some(_), Some("EQ0")) => Some(0),
            (Some(_), Some(c)) => c.strip_prefix("LE").and_then(|n| n.parse::<u32>().ok()),
            _ => None,
        };
        let present = match at_most {
            // A printed static ability already requires its source
            // to be present on the battlefield (CR 113.6).
            None if in_layers
                && !self.in_effect
                && self.granting == 0
                && self.permanent()
                && rd.rec.get("Condition") == Some("Blessing")
                && rd.rec.get("IsPresent") == Some("Card.Self")
                && rd.rec.get("PresentZone").is_none()
                && rd.rec.get("PresentCompare").is_none()
                && rd.rec.get("CheckSVar").is_none() =>
            {
                rd.get("IsPresent");
                None
            }
            Some(at_most) if rd.rec.get("PresentZone").is_none() => {
                rd.get("PresentCompare");
                let what = rd.get("IsPresent").and_then(|f| self.count_selector(f))?;
                Some(Condition::ControlAtMost { what, at_most })
            }
            _ => self.live_condition(rd, SourceCheck::Static)?,
        };
        if in_layers
            && let Some(Condition::Compare { amount, .. }) = &present
            && !amount.countable_in_layers()
        {
            self.block("condition:not countable by a static ability");
            return None;
        }
        match (named, present) {
            // CR 508.1: only the active player can have declared attackers.
            (
                Some(Condition::YourTurn),
                Some(
                    c @ Condition::Compare {
                        amount: Amount::AttackersDeclared,
                        cmp: Cmp::AtLeast,
                        n: 1..,
                    },
                ),
            ) => Some(Some(c)),
            // D-568. Forge checks a turn restriction in addition to the
            // ordinary presence or amount test on the static ability.
            (Some(turn @ (Condition::YourTurn | Condition::NotYourTurn)), Some(other))
                if in_layers && !self.in_effect && self.granting == 0 && self.permanent() =>
            {
                Some(Some(Condition::DuringTurn {
                    yours: turn == Condition::YourTurn,
                    other: Box::new(other),
                }))
            }
            (Some(_), Some(_)) => {
                self.block("condition:two");
                None
            }
            (a, b) => Some(a.or(b)),
        }
    }

    /// `GE3`, `EQ0`, `LT2`… against a number (Forge's default is `GE1`).
    pub(super) fn compare(&mut self, text: &str) -> Option<(Cmp, u32)> {
        let parsed = text.split_at_checked(2).and_then(|(op, n)| {
            let n = n.parse::<u32>().ok()?;
            match op {
                "GE" => Some((Cmp::AtLeast, n)),
                "GT" => Some((Cmp::AtLeast, n.checked_add(1)?)),
                "LE" => Some((Cmp::AtMost, n)),
                "LT" => Some((Cmp::AtMost, n.checked_sub(1)?)),
                "EQ" => Some((Cmp::Exactly, n)),
                "NE" => Some((Cmp::Not, n)),
                _ => None,
            }
        });
        if parsed.is_none() {
            self.block("condition:compare");
        }
        parsed
    }

    /// "Activate only if …" of an activated ability (mana abilities included, CR 602.5):
    /// Forge's `Activation$ <ability word>` (`Metalcraft`: "Activate only if you control
    /// three or more artifacts"; D-110) or the conditions of [`Self::condition`] — not both.
    pub(super) fn activation_condition(&mut self, rd: &Rd<'a>) -> Option<Option<Condition>> {
        let named = match rd.get("Activation") {
            None => None,
            Some("Solved") if self.printed_case() => Some(Condition::Solved),
            Some(word) => match ability_word_condition(word) {
                Some(c) => Some(c),
                None => {
                    self.block(format!("Activation:{word}"));
                    return None;
                }
            },
        };
        match (named, self.live_condition(rd, SourceCheck::Activation)?) {
            (Some(_), Some(_)) => {
                self.block("condition:two");
                None
            }
            (a, b) => Some(a.or(b)),
        }
    }

    /// D-138. The source of an activated or static ability still exists
    /// here (CR 602.5, 611.3a). The second check for a trigger may have
    /// only its last known characteristics (CR 603.4, 608.2h).
    pub(super) fn live_condition(
        &mut self,
        rd: &Rd<'a>,
        check: SourceCheck,
    ) -> Option<Option<Condition>> {
        if check == SourceCheck::Activation
            && let Some(name) = rd.rec.get("CheckSVar")
            && self.face.svars.get(name).map(String::as_str)
                == Some(
                    "PlayerCountRegisteredOpponents$HasPropertywasDealtCombatDamageThisTurnBy Creature.Legendary GE1",
                )
        {
            self.svar(rd.get("CheckSVar")?)?;
            if !matches!(rd.get("SVarCompare").unwrap_or("GE1"), "GE1" | "GT0") {
                self.block("condition:legendary combat damage threshold");
                return None;
            }
            if ["IsPresent", "PresentZone", "PresentCompare"]
                .iter()
                .any(|key| rd.rec.get(key).is_some())
            {
                self.block("condition:two");
                return None;
            }
            return Some(Some(Condition::OpponentHitByLegendaryCreature));
        }
        // D-1164. The event supplies one player. Their gross loss
        // is live at both checks of the intervening condition.
        if check == SourceCheck::Trigger
            && rd.rec.get("Mode") == Some("DamageDoneOnce")
            && rd.rec.get("CombatDamage") == Some("True")
            && rd.rec.get("ValidSource") == Some("Creature.YouCtrl")
            && matches!(
                rd.rec.get("ValidTarget"),
                Some("Player" | "Opponent" | "Player.Opponent")
            )
            && rd.rec.get("IsPresent").is_none()
            && let Some(name) = rd.rec.get("CheckSVar")
            && self.face.svars.get(name).map(String::as_str)
                == Some("TriggeredTarget$LifeLostThisTurn")
        {
            self.svar(rd.get("CheckSVar")?)?;
            let n = rd
                .get("SVarCompare")?
                .strip_prefix("LT")?
                .parse::<u32>()
                .ok()?;
            if n == 0 {
                self.block("trig:empty recipient life loss range");
                return None;
            }
            if rd.rec.get("ValidTarget") == Some("Player") {
                let clause = format!(
                    "whenever an opponent is dealt combat damage by one or more creatures you control, if that player lost less than {n} life this turn,"
                );
                if !self.oracle_says(&clause)
                    || !rd
                        .rec
                        .get("TriggerDescription")
                        .is_some_and(|s| s.to_lowercase().contains(&clause))
                {
                    self.block("trig:combat damage life loss needs an unambiguous opponent");
                    return None;
                }
            }
            return Some(Some(Condition::Compare {
                amount: Amount::TriggeringPlayerLifeShortfall(n),
                cmp: Cmp::AtLeast,
                n: 1,
            }));
        }
        // D-453. Preserve the registered player set and the
        // individual threshold in an intervening condition.
        if check == SourceCheck::Trigger
            && rd.rec.get("Mode") == Some("Phase")
            && let Some(name) = rd.rec.get("CheckSVar")
            && self
                .face
                .svars
                .get(name)
                .is_some_and(|s| s.ends_with("$HighestLifeLostThisTurn"))
        {
            rd.get("CheckSVar");
            let (opponent, at_least) =
                self.individual_life_loss(name, rd.get("SVarCompare").unwrap_or("GE1"))?;
            let who = if opponent { "an opponent" } else { "a player" };
            if !self.oracle_says(&format!(
                ", if {who} lost {at_least} or more life this turn,"
            )) {
                self.block("trig:individual life loss differs from the card");
                return None;
            }
            return Some(Some(Condition::PlayerComparison(
                card_model::PlayerComparison::LostLifeThisTurn { opponent, at_least },
            )));
        }
        // D-385, CR 603.4. This is an intervening "if" at the
        // start of a phase or step, on the controller's life.
        if check == SourceCheck::Trigger
            && rd.rec.get("Mode") == Some("Phase")
            && rd.rec.get("LifeTotal").is_some()
        {
            let (Some("You"), Some(threshold)) = (rd.get("LifeTotal"), rd.get("LifeAmount")) else {
                self.block("trig:Phase controller life comparison");
                return None;
            };
            let (cmp, value) = self.compare(threshold)?;
            let Ok(n) = i32::try_from(value) else {
                self.block("trig:Phase life total out of range");
                return None;
            };
            let test = match cmp {
                Cmp::AtLeast => Condition::LifeAtLeast(n),
                Cmp::AtMost => Condition::LifeAtMost(n),
                // Amount::LifeTotal treats a negative life total
                // as zero, which only preserves positive equality.
                Cmp::Exactly if n > 0 => Condition::Compare {
                    amount: Amount::LifeTotal,
                    cmp,
                    n: value,
                },
                _ => {
                    self.block("trig:Phase unsupported life comparison");
                    return None;
                }
            };
            return Some(Some(test));
        }
        if check == SourceCheck::Trigger
            && let Some(tapped) = trigger_source_status(rd.rec)
        {
            if self.in_effect
                || self.granting != 0
                || !self.permanent()
                || !matches!(rd.get("PresentCompare"), None | Some("GE1" | "EQ1"))
            {
                self.block("trig:unsupported source status condition");
                return None;
            }
            rd.get("PresentDefined");
            rd.get("IsPresent");
            return Some(Some(Condition::SourceMatches {
                what: Selector {
                    tapped: Some(tapped),
                    ..Selector::default()
                },
                or_control: None,
            }));
        }
        let present = rd.rec.get("IsPresent");
        // D-234. Self is conjunctive. Moving a final Self to the
        // front does not combine alternatives across a comma.
        let trailing = present
            .filter(|s| {
                !s.contains(',')
                    && (check == SourceCheck::Activation
                        || (check == SourceCheck::Trigger && s.starts_with("Card.")))
            })
            .and_then(|f| {
                f.strip_suffix("+Self")
                    .or_else(|| f.strip_suffix(".Self").filter(|ty| card_type(ty).is_some()))
            });
        let Some(filter) = trailing.or_else(|| present.and_then(|f| f.strip_prefix("Card.Self+")))
        else {
            return self.condition(rd);
        };
        // D-715. This source contributes at most one object.
        // With a separate alternative the count could exceed one.
        let single = match rd.rec.get("PresentCompare") {
            None | Some("GE1") => true,
            Some("EQ1") => !filter.contains(','),
            _ => false,
        };
        if self.in_effect
            || rd.rec.get("CheckSVar").is_some()
            || rd.rec.get("PresentZone").is_some()
            || !single
            || !matches!(rd.rec.get("EffectZone"), None | Some("Battlefield"))
            || !matches!(rd.rec.get("ActivationZone"), None | Some("Battlefield"))
        {
            self.block("condition:Self outside one battlefield check");
            return None;
        }
        rd.get("IsPresent");
        rd.get("PresentCompare");
        let (properties, other) = match filter.split_once(',') {
            Some((properties, other)) if check == SourceCheck::Activation => {
                (properties, Some(other))
            }
            Some(_) => {
                self.block("condition:Self with alternatives outside an activation");
                return None;
            }
            None => (filter, None),
        };
        if trailing.is_none()
            && properties == "AttachedTo Creature"
            && other.is_none()
            && matches!(check, SourceCheck::Static | SourceCheck::Activation)
        {
            return Some(Some(card_model::attached_to_creature()));
        }
        let what = if trailing.is_some() {
            self.selector(properties)?
        } else {
            self.selector(&format!("Card.{properties}"))?
        };
        // D-1781, D-2145. For these individual step conditions
        // resolution retains token status and entry history in LKI.
        let step_status = ((what.token.is_some()
            && what
                == (Selector {
                    token: what.token,
                    ..Selector::default()
                }))
            || what
                == (Selector {
                    entered: Some(Entered::ThisTurn),
                    ..Selector::default()
                }))
            && rd.rec.get("Mode") == Some("Phase")
            && rd.rec.get("TriggerZones") == Some("Battlefield")
            && !self.in_delayed;
        if what == Selector::default()
            || what.other
            || what.noted.is_some()
            || (check == SourceCheck::Static && what.looks_at_pt())
            || (check == SourceCheck::Trigger
                && !step_status
                && (!what.asks_only_characteristics() || what.chosen.is_some()))
        {
            self.block("condition:unsupported Self property");
            return None;
        }
        let or_control = if let Some(filter) = other {
            let s = self.selector(filter)?;
            if s.controller != Who::You || s.other || s.noted.is_some() {
                self.block("condition:Self or an uncontrolled object");
                return None;
            }
            Some(Box::new(s))
        } else {
            None
        };
        Some(Some(Condition::SourceMatches { what, or_control }))
    }

    /// When an ability works at all: `IsPresent$ <filter>` (+ `PresentCompare$`,
    /// `PresentZone$ Graveyard`) — "if you control …" — or `CheckSVar$ <amount>`
    /// (+ `SVarCompare$`) — "if [something counted] is N or more".
    pub(super) fn condition(&mut self, rd: &Rd<'a>) -> Option<Option<Condition>> {
        let present = match rd.get("IsPresent") {
            None => None,
            Some("Card.YouCtrl+IsRingbearer")
                if rd.what.starts_with("trig ")
                    && rd.rec.get("PresentZone").is_none()
                    && rd.get("PresentCompare") == Some("EQ0") =>
            {
                Some(Condition::Compare {
                    amount: Amount::HaveRingBearer,
                    cmp: Cmp::Exactly,
                    n: 0,
                })
            }
            Some("Creature.greatestPower+YouCtrl")
                if rd.what.starts_with("trig ")
                    && rd.rec.get("PresentZone").is_none()
                    && rd.get("PresentCompare").unwrap_or("GE1") == "GE1" =>
            {
                Some(Condition::ControlGreatestPower)
            }
            // D-763. The two sets must be the same. Otherwise
            // one direction of the relationship has different rules.
            Some(filter)
                if filter.contains("blockingValid ")
                    && self.equipment
                    && rd.rec.get("Mode") == Some("Continuous")
                    && rd.rec.get("AffectedDefined") == Some("Equipped")
                    && rd.rec.get("Affected") == Some("Creature")
                    && rd.rec.get("PresentZone").is_none()
                    && rd.get("PresentCompare").unwrap_or("GE1") == "GE1" =>
            {
                let mut attacking = Vec::new();
                let mut blocking = Vec::new();
                for clause in filter.split(',') {
                    if let Some(kind) = clause.strip_prefix("Creature.EquippedBy+blockingValid ")
                        && card_model::is_creature_type(kind)
                    {
                        blocking.push(kind.to_string());
                    } else if let Some(kind) =
                        clause.strip_suffix(".blockingValid Creature.EquippedBy")
                        && card_model::is_creature_type(kind)
                    {
                        attacking.push(kind.to_string());
                    } else {
                        self.block(
                            "static:unsupported combat comparison for the equipped creature",
                        );
                        return None;
                    }
                }
                attacking.sort();
                blocking.sort();
                if attacking != blocking || attacking.is_empty() {
                    self.block("static:asymmetric combat comparison for the equipped creature");
                    return None;
                }
                attacking.dedup();
                Some(Condition::EquippedInCombatWith(attacking))
            }
            Some(filter) => Some(self.present(rd, filter)?),
        };
        let checked = match rd.get("CheckSVar") {
            None => None,
            // CR 122.6, 508.1, 715.3. Both exile permissions use
            // the controller of the resolving ability. Lore also
            // requires the original source, including on entry.
            Some(name)
                if self.in_effect
                    && rd.rec.get("Mode") == Some("Continuous")
                    && rd.rec.get("Affected") == Some("Card.IsRemembered")
                    && rd.rec.get("AffectedZone") == Some("Exile")
                    && rd.rec.get("MayPlay") == Some("True")
                    && let Some(test) = self.face.svars.get(name)
                    && matches!(test.as_str(),
                        "Count$CreaturesAttackedThisTurn Creature.token" |
                        "Count$CountersAddedThisTurn LORE You Card.EffectSource") =>
            {
                let lore = self.svar(name)? == "Count$CountersAddedThisTurn LORE You Card.EffectSource";
                if !matches!(rd.get("SVarCompare").unwrap_or("GE1"), "GE1" | "GT0") {
                    self.block(if lore { "condition:lore placement threshold" } else { "condition:token attack threshold" });
                    return None;
                }
                Some(if lore { Condition::PutLoreOnSourceThisTurn } else { Condition::AttackedWithToken })
            }
            // D-2494. Count departures for the controller, even when
            // they happened before this permanent entered the battlefield.
            Some(name) if (rd.what=="activated" || rd.what.starts_with("trig "))
                && !self.in_effect && !self.in_delayed && self.granting==0
                && self.face.svars.get(name).is_some_and(|v|v.starts_with("Count$LeftGraveyardThisTurn ")) => {
                let expression=self.svar(name)?;
                let comparison=rd.get("SVarCompare").unwrap_or("GE1");
                let (minimum,or_sacrificed)=match expression {
                    "Count$LeftGraveyardThisTurn Card.YouOwn" if matches!(comparison,"GE1"|"GT0")=>(1,None),
                    // A single sacrifice supplies the entire threshold.
                    v if rd.what=="activated" && comparison=="GE3"
                        && let Some(other)=v.strip_prefix("Count$LeftGraveyardThisTurn Card.YouOwn/Plus.")
                        && self.svar(other)==Some("PlayerCountPropertyYou$SacrificedThisTurn Food/Times.3")=>
                        (3,Some(card_model::SacrificeKind::Food)),
                    _=>{self.block("condition:unsupported graveyard departure count");return None;}
                };
                Some(Condition::GraveyardDepartures{minimum,or_sacrificed})
            }
            // CR 603.4. This is a yes-or-no history per player.
            // Never expose it as a count of damage events or an amount.
            Some(name) if rd.what.starts_with("trig ")
                && rd.rec.get("Mode")==Some("Phase")
                && rd.rec.get("Phase")==Some("Upkeep")
                && rd.rec.get("ValidPlayer")==Some("You")
                && rd.rec.get("TriggerZones")==Some("Battlefield")
                && !self.in_effect && !self.in_delayed
                && self.face.svars.get(name).is_some_and(|v|v=="PlayerCountPropertyYou$BeenDealtCombatDamageSinceLastTurn")
                && rd.rec.get("SVarCompare")==Some("EQ0") => {
                self.svar(name)?;
                rd.get("SVarCompare");
                Some(Condition::NoCombatDamageSinceLastTurn)
            }
            // D-1523. This is the preceding turn of the game, not
            // necessarily this player's last turn.
            Some(name) if rd.what.starts_with("trig ")
                && rd.rec.get("Mode")==Some("Phase")
                && rd.rec.get("Phase")==Some("Upkeep")
                && rd.rec.get("TriggerZones")==Some("Battlefield")
                && !self.in_effect && !self.in_delayed
                && self.face.svars.get(name).is_some_and(|v|v=="Count$LastTurnEntered_Battlefield_Creature.YouCtrl+Other")
                && matches!(rd.rec.get("SVarCompare"),None|Some("GE1"|"GT0"))=>{
                self.svar(name)?;
                rd.get("SVarCompare");
                Some(Condition::AnotherCreatureEnteredLastTurn)
            }
            // CR 603.4. The phase supplies one definite player.
            Some(name)
                if rd.what.starts_with("trig ")
                    && rd.rec.get("Mode") == Some("Phase")
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && matches!(rd.rec.get("ValidPlayer"), Some("Player" | "Opponent" | "Player.Opponent"))
                    && self.face.svars.get(name).map(String::as_str) == Some("TriggeredPlayer$CardsInHand")
                    && !self.in_effect
                    && !self.in_delayed =>
            {
                self.svar(name)?;
                let (cmp, n) = self.compare(rd.get("SVarCompare")?)?;
                Some(Condition::Compare {
                    amount: Amount::HandOf(PlayerRef::TriggeringPlayer), cmp, n,
                })
            }
            // CR 508.5, 603.4. A strict comparison of the same
            // permanent type for this attacker's defender and you.
            Some(name) if rd.what.starts_with("trig ")
                && rd.rec.get("Mode")==Some("Attacks")
                && rd.rec.get("ValidCard")==Some("Card.Self")
                && rd.rec.get("Attacked").is_none()
                && !self.in_delayed && !self.in_effect
                && let Some(kind)=self.face.svars.get(name)
                    .and_then(|s|s.strip_prefix("Count$Valid "))
                    .and_then(|s|s.strip_suffix(".DefenderCtrl"))
                && let Some(t)=card_type(kind)
                && !matches!(t,CardType::Instant|CardType::Sorcery)
                && let Some(own)=rd.rec.get("SVarCompare").and_then(|s|s.strip_prefix("GT"))
                && self.face.svars.get(own).is_some_and(|s|s==&format!("Count$Valid {kind}.YouCtrl")) =>
            {
                rd.get("SVarCompare");
                self.svar(name)?;
                self.svar(own)?;
                Some(Condition::DefenderControlsMore(t))
            }
            // CR 603.4. The question compares the player attacked
            // with the attacker's opponents, including ties.
            Some("TriggeredDefendingPlayer$LifeTotal")
                if rd.what.starts_with("trig ")
                    && rd.rec.get("Mode") == Some("Attacks")
                    && rd.rec.get("ValidCard") == Some("Card.Self")
                    && rd.rec.get("Attacked") == Some("Player")
                    && !self.in_delayed
                    && !self.in_effect
                    && rd.get("SVarCompare") == Some("GECount$OppGreatestLifeTotal") =>
            {
                Some(Condition::AttackedOpponentHighestLife)
            }
            // CR 603.4, 800.4i. Registered players include those who
            // have left since the damage was dealt.
            Some(name) if rd.rec.get("Mode")==Some("Phase")
                && rd.rec.get("TriggerZones")==Some("Battlefield")
                && let Some(kind)=self.face.svars.get(name)
                    .and_then(|s|s.strip_prefix("PlayerCountDefinedRegistered$HasPropertywasDealtCombatDamageThisTurnBy "))
                    .and_then(|s|s.strip_suffix(" GE1"))
                    .and_then(card_model::CreatureType::named) =>
            {
                self.svar(name)?;
                if !matches!(rd.get("SVarCompare").unwrap_or("GE1"),"GE1"|"GT0"){
                    self.block("condition:combat damage player threshold");
                    return None;
                }
                Some(Condition::CombatDamageBy(kind))
            }
            // D-2277. An intervening condition about actual damage
            // to another creature, including one that has since left.
            Some(name)
                if rd.rec.get("Mode") == Some("Phase")
                    && rd.rec.get("Phase") == Some("End of Turn")
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && self.permanent() && self.granting == 0 && !self.in_effect && !self.in_delayed
                    && self.face.svars.get(name).is_some_and(|s| s == "Count$NumDamageThisTurn Card.Self Creature.Other") =>
            {
                self.svar(name)?;
                if !matches!(rd.get("SVarCompare").unwrap_or("GE1"), "GE1" | "GT0") {
                    self.block("condition:damage to another creature threshold");
                    return None;
                }
                Some(Condition::SourceDamagedAnotherCreature)
            }
            // CR 120.10, 603.4. The end step asks whether there
            // was such an event, including on departed permanents.
            Some(name)
                if rd.rec.get("Mode")==Some("Phase")
                    && rd.rec.get("Phase")==Some("End of Turn")
                    && rd.rec.get("TriggerZones")==Some("Battlefield")
                    && rd.rec.get("ValidPlayer")==Some("You")
                    && self.permanent() && self.granting==0 && !self.in_effect && !self.in_delayed
                    && self.face.svars.get(name).is_some_and(|s|s=="Count$NumDamageThisTurn Card Creature.OppCtrl+wasDealtExcessDamageThisTurn,Planeswalker.OppCtrl+wasDealtExcessDamageThisTurn")=>{
                self.svar(name)?;
                if !matches!(rd.get("SVarCompare").unwrap_or("GE1"),"GE1"|"GT0"){
                    self.block("condition:excess damage threshold");
                    return None;
                }
                Some(Condition::OpponentPermanentExcess)
            }
            // CR 603.4, 122.6. The history records whether any
            // counter was actually placed on this specific object.
            Some(name)
                if rd.rec.get("Mode") == Some("Phase")
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && self.face.svars.get(name).is_some_and(|v| {
                        v == "Count$CountersAddedThisTurn Any Player Card.Self"
                    }) =>
            {
                self.svar(name)?;
                if !matches!(rd.get("SVarCompare").unwrap_or("GE1"), "GE1" | "GT0") {
                    self.block("condition:counter placement threshold");
                    return None;
                }
                Some(Condition::SourceReceivedCounterThisTurn)
            }
            // CR 603.4, 607.2a. Only the printed links checked by
            // validate_face can supply this group of exiled cards.
            Some(name)
                if ((rd.rec.get("Mode") == Some("Phase")
                    && rd.rec.get("Phase") == Some("End of Turn")
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && rd.rec.get("ValidPlayer") == Some("You"))
                    || (rd.rec.get("Mode")==Some("DamageDone")
                        && rd.rec.get("CombatDamage")==Some("True")
                        && rd.rec.get("ValidSource")==Some("Card.Self")
                        && rd.rec.get("ValidTarget")==Some("Player")
                        && self.face.keywords.iter().any(|k|k.starts_with("Hideaway:"))))
                    && self.permanent()
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && self
                        .face
                        .svars
                        .get(name)
                        .is_some_and(|v| v == "Count$ValidExile Card.ExiledWithSource") =>
            {
                self.svar(name)?;
                if !matches!(rd.get("SVarCompare").unwrap_or("GE1"), "GT0" | "GE1") {
                    self.block("condition:linked exile threshold");
                    return None;
                }
                Some(Condition::HasLinkedExile)
            }
            Some(name)
                if rd.rec.get("Mode") == Some("AlternativeCost")
                    && self
                        .face
                        .svars
                        .get(name)
                        .is_some_and(|s| s.starts_with("PlayerCountOpponents$ConditionGE")) =>
            {
                let n = self
                    .svar(name)?
                    .strip_prefix("PlayerCountOpponents$ConditionGE")?
                    .strip_suffix(" SpellsCastThisTurn")
                    .and_then(positive_keyword_number);
                let Some(n) = n.filter(|_| rd.get("SVarCompare").unwrap_or("GE1") == "GE1") else {
                    self.block("condition:opponent spell count");
                    return None;
                };
                Some(Condition::OpponentCastAtLeast(n))
            }
            // CR 603.4, 608.2h. These are the declared attackers
            // and their last known attack destinations, not every
            // creature attacking the defending player.
            Some(name)
                if rd.rec.get("Mode") == Some("AttackersDeclared")
                    && self.face.svars.get(name).is_some_and(|s| {
                        s == "Count$ValidAll Creature.attackingYouOrYourPWLKI"
                    }) =>
            {
                self.svar(name)?;
                let (Cmp::AtLeast, at_least @ 1..) =
                    self.compare(rd.get("SVarCompare").unwrap_or("GE1"))?
                else {
                    self.block("condition:declaration threshold");
                    return None;
                };
                Some(Condition::DeclaredAttackingYouOrWalker { at_least })
            }
            // CR 603.4 (2026-11-06). Bind TriggeredPlayer only
            // for a Phase event. Both sides must count the same
            // permanents with just the player changed.
            Some(name)
                if rd.rec.get("Mode") == Some("Phase")
                    && let Some(plain) = self
                        .face
                        .svars
                        .get(name)
                        .and_then(|s| s.strip_prefix("Count$Valid "))
                        .and_then(event_controlled)
                    && let Some(other) =
                        rd.get("SVarCompare").and_then(|c| c.strip_prefix("GT"))
                    && !other.is_empty()
                    && other.parse::<u32>().is_err() =>
            {
                self.svar(name)?;
                let mut of = self.selector(plain)?;
                if plain.contains(',') || !of.simple_branch() || of.controller != Who::Any {
                    self.block("condition:qualified event controller");
                    return None;
                }
                of.controller = Who::You;
                if self.expr(other) != Some(Amount::Count(of.clone())) {
                    self.block("condition:mismatched step comparison");
                    return None;
                }
                of.controller = Who::Any;
                Some(Condition::TriggeringPlayerControlsMore(of))
            }
            // CR 603.4. The broad Forge properties are not sufficient
            // evidence of a creature-only comparison. Require the same
            // explicit comparison in both places and in both texts.
            Some(name)
                if self.face.svars.get(name).map(String::as_str) == Some(ENTERING_NAME_CHECK) =>
            {
                let phrase = "same name as another creature you control or a creature card in your graveyard";
                let paired = rd.rec.get("Execute").is_some_and(|exec| {
                    self.records.iter().any(|(n, r)| {
                        n == exec
                            && r.get("ConditionCheckSVar") == Some(name)
                            && r.get("ConditionSVarCompare").unwrap_or("GE1") == "GE1"
                            && r.get("SubAbility").is_none()
                    })
                });
                if rd.rec.get("Mode") != Some("ChangesZone")
                    || rd.rec.get("Destination") != Some("Battlefield")
                    || rd.rec.get("Origin") != Some("Any")
                    || rd.get("SVarCompare").unwrap_or("GE1") != "GE1"
                    || rd.rec.get("Secondary").is_some()
                    || !paired
                    || !self.oracle_says(phrase)
                    || !rd
                        .rec
                        .get("TriggerDescription")
                        .is_some_and(|s| s.to_lowercase().contains(phrase))
                {
                    self.block("trig:entering creature name comparison");
                    return None;
                }
                self.svar(name)?;
                Some(Condition::EnteringNameUnique)
            }
            // D-450. "You control" restricts the result, not the
            // set of permanents whose maximum is computed.
            Some(name)
                if rd.rec.get("Mode") == Some("Phase")
                    && rd.what.starts_with("trig ")
                    && self
                        .face
                        .svars
                        .get(name)
                        .is_some_and(|x| x.contains(".greatestCMC_")) =>
            {
                let Some((group, compare)) = self
                    .svar(name)?
                    .strip_prefix("Count$Valid ")
                    .and_then(|s| s.strip_suffix("+YouCtrl"))
                    .and_then(|s| s.split_once(".greatestCMC_"))
                else {
                    self.block("trig:highest mana value needs a controlled permanent");
                    return None;
                };
                let Some(kind) = card_type(group).filter(|t| {
                    !matches!(t, CardType::Instant | CardType::Sorcery | CardType::Kindred)
                }) else {
                    self.block("trig:highest mana value needs a permanent type");
                    return None;
                };
                // Forge and current Oracle use different terms for the maximum.
                let tied = ["greatest", "highest"].iter().any(|word| {
                    self.oracle_says(&format!(
                        ", if you control the {} with the {word} mana value or tied for the {word} mana value,",
                        group.to_lowercase()
                    ))
                });
                if group != compare || rd.get("SVarCompare").unwrap_or("GE1") != "GE1" || !tied {
                    self.block(
                        "trig:highest mana value needs the same type and a tie-inclusive check",
                    );
                    return None;
                }
                Some(Condition::ControlGreatestManaValue(kind))
            }
            Some(name)
                if rd.rec.get("Mode") == Some("AlternativeCost")
                    && self.face.svars.get(name).is_some_and(|v| v == "Count$SearchedLibrary.Opponent")
                    && matches!(rd.get("SVarCompare").unwrap_or("GE1"), "GE1" | "GT0") =>
            {
                self.svar(name)?;
                Some(Condition::OpponentSearchedOwnLibrary)
            }
            Some("Count$ValidSelf Card.!IsPrepared")
                if rd.get("SVarCompare").unwrap_or("GE1") == "GE1" =>
            {
                Some(Condition::Unprepared)
            }
            Some(name) => {
                let test =
                    self.checked_amount(name, rd.get("SVarCompare").unwrap_or("GE1"), false)?;
                if let Condition::Compare { amount, .. } = &test
                    && !amount.stands_alone()
                {
                    self.block("condition:amount needs the ability");
                    return None;
                }
                Some(test)
            }
        };
        match (present, checked) {
            (Some(_), Some(_)) => {
                self.block("condition:two");
                None
            }
            (a, b) => Some(a.or(b)),
        }
    }

    /// The comparison of a checked SVar, whether on an ability
    /// or on one of its instructions. Forge allows an SVar on the right.
    /// Keep numeric tests as before. Only the supported pairs below
    /// may use a variable threshold.
    pub(super) fn checked_amount(
        &mut self,
        name: &str,
        text: &str,
        link: bool,
    ) -> Option<Condition> {
        use card_model::PlayerComparison::*;
        if !link
            && text == "LT1"
            && self.face.svars.get(name).map(String::as_str)
                == Some("DungeonsCompleted$Valid Card.namedTomb of Annihilation")
        {
            self.svar(name)?;
            return Some(Condition::IncompleteTomb);
        }
        if !link
            && matches!(text, "GE1" | "GT0")
            && self.face.svars.get(name).map(String::as_str) == Some("DungeonsCompleted$Amount")
        {
            self.svar(name)?;
            return Some(Condition::CompletedDungeon);
        }
        if self.in_trigger
            && text == "GE1"
            && self.face.svars.get(name).map(String::as_str)
                == Some("Count$Valid Creature.greatestPower+YouCtrl")
        {
            self.svar(name)?;
            return Some(Condition::ControlGreatestPower);
        }
        // D-1822. CR 608.2c,h. Check the original spell on the
        // stack at this instruction, or its last characteristics
        // if it has left. A signed selector preserves negative power.
        if link
            && self.in_trigger
            && self.trig.spell
            && !self.in_delayed
            && !self.in_effect
            && name == "TriggeredSpellAbility$CardPower"
            && let Some(n) = text.strip_prefix("GE").and_then(|v| v.parse::<i32>().ok())
        {
            return Some(Condition::Is {
                what: ObjRef::Triggering,
                matches: vec![Selector {
                    power_min: Some(n),
                    ..Selector::default()
                }],
                negated: false,
            });
        }
        // D-762. The outer GE comparison tests the hand size
        // only if the counter test failed. The constant success
        // branch must itself satisfy that same outer comparison.
        if link
            && self.in_trigger
            && !self.in_effect
            && self.permanent()
            && let Some(cards) = text.strip_prefix("GE").and_then(|s| s.parse::<u32>().ok())
            && cards >= 2
            && let Some((left, rest)) = self
                .face
                .svars
                .get(name)
                .and_then(|v| v.strip_prefix("Count$Compare "))
                .and_then(|v| v.split_once(" GE"))
            && let Some((minimum, rest)) = rest.split_once('.')
            && let Ok(counters) = minimum.parse::<u32>()
            && counters >= 2
            && let Some((yes, right)) = rest.split_once('.')
            && yes.parse::<u32>().is_ok_and(|n| n >= cards)
            && self.svar(left) == Some("Count$CardCounters.ALL")
            && matches!(
                self.svar(right),
                Some("Count$ValidHand Card.YouOwn" | "Count$CardsInYourHand")
            )
        {
            self.svar(name)?;
            return Some(Condition::SourceCountersOrHand { counters, cards });
        }
        // CR 305.2a, 601.2i. Each addend counts actual plays,
        // including plays from a hand other than the actor's own.
        if !link
            && matches!(text, "GE1" | "GT0")
            && let Some(lands) = self.face.svars.get(name).and_then(|s| {
                s.strip_prefix("Count$ThisTurnCast_Card.YouCtrl+!wasCastFromYourHand/Plus.")
            })
            && self.svar(lands)
                == Some("PlayerCountPropertyYou$LandsPlayed Card.!inRealZoneHand,Card.YouDontOwn")
        {
            self.svar(name)?;
            return Some(Condition::PlayedOutsideHandThisTurn);
        }
        // The product of two non-negative counts is positive exactly
        // when both are positive. Do not multiply or test net life.
        if text == "GE1"
            && let Some(other) = self
                .face
                .svars
                .get(name)
                .and_then(|s| s.strip_prefix("PlayerCountPropertyYou$LifeLostThisTurn/Times."))
            && self.svar(other) == Some("Count$LifeYouGainedThisTurn")
        {
            self.svar(name)?;
            return Some(Condition::GainedAndLostLife);
        }
        let Some((op, right)) = text
            .split_at_checked(2)
            .filter(|(_, r)| !r.is_empty() && r.parse::<u32>().is_err())
        else {
            let cmp = self.compare(text);
            let amount = match name.parse::<u32>() {
                Ok(n) => Some(Amount::Fixed(n)),
                // CR 608.2c, 608.2h. An instruction may check the
                // attacker's power after changing it. A positive
                // lower bound preserves the result for negative power.
                Err(_)
                    if link
                        && self.in_trigger
                        && !self.in_effect
                        && !self.in_delayed
                        && self.trig.it == ["TriggeredCard", "TriggeredAttacker"]
                        && name == "TriggeredAttacker$CardPower"
                        && matches!(cmp, Some((Cmp::AtLeast, 1..))) =>
                {
                    self.expr_text(name, 0)
                }
                Err(_)
                    if name.starts_with("Count$ThisTurnCast_")
                        || name.starts_with("Count$Valid ") =>
                {
                    self.expr_text(name, 0)
                }
                Err(_) => self.expr(name),
            };
            let ((cmp, n), amount) = (cmp?, amount?);
            return Some(Condition::Compare { amount, cmp, n });
        };
        // D-847. The maximum explicitly excludes the player dealt
        // damage. A tie fails. Read each operand at this link.
        if link
            && self.in_trigger
            && self.trig.is_player("TriggeredTarget")
            && op == "GT"
            && let Some(left) = self
                .face
                .svars
                .get(name)
                .and_then(|s| s.strip_prefix("TriggeredTarget$"))
            && self
                .face
                .svars
                .get(right)
                .and_then(|s| s.strip_prefix("PlayerCountDefinedNonTriggeredTarget$Highest"))
                == Some(left)
        {
            let what = match left {
                "CardsInHand" => card_model::PlayerMeasure::HandSize,
                "Valid Land.YouCtrl" => card_model::PlayerMeasure::Lands,
                "LifeTotal" => card_model::PlayerMeasure::Life,
                _ => {
                    self.block("condition:unsupported player comparison");
                    return None;
                }
            };
            self.svar(name)?;
            self.svar(right)?;
            return Some(Condition::TriggeringPlayerMost(what));
        }
        // D-305. Membership in the greatest-power set compared with
        // its size stands for exceeding every other creature. Require
        // the strict wording to disambiguate a departed subject (608.2h).
        if link
            && self.in_trigger
            && self.trig.entered
            && !self.trig.it_is_this
            && op == "EQ"
            && self.face.svars.get(name).map(String::as_str)
                == Some("TriggeredCard$Valid Card.greatestPower")
            && self.face.svars.get(right).map(String::as_str)
                == Some("Count$Valid Card.greatestPower")
            && self.oracle_says("if its power is greater than each other creature's power")
        {
            self.svar(name)?;
            self.svar(right)?;
            return Some(Condition::EnteringPowerGreater);
        }
        // Read the left operand with the target context only for an
        // instruction that can bind its target after translation.
        let left = if link && op == "LE" {
            self.chain_targets = Some(1);
            let a = self.expr(name);
            self.chain_targets = None;
            self.read_target = false;
            a
        } else {
            self.expr(name)
        };
        let test = match (op, left, self.expr(right)) {
            (
                "GT",
                Some(Amount::LifeAmong {
                    players: Who::Opponent,
                    highest: true,
                }),
                Some(Amount::LifeTotal),
            ) => return Some(Condition::OpponentHasMoreLife),
            (
                "GT",
                Some(Amount::MostControlled {
                    players: Who::Opponent,
                    of,
                }),
                Some(Amount::Count(mut own)),
            ) if own.controller == Who::You && !of.looks_at_pt() => {
                own.controller = Who::Any;
                if own == of {
                    return Some(Condition::OpponentControlsMore(of));
                }
                None
            }
            (
                "GT",
                Some(Amount::LifeTotal),
                Some(Amount::LifeAmong {
                    players: Who::Opponent,
                    highest: false,
                }),
            ) => Some(OpponentHasLessLife),
            // CR 608.2c. Compare the whole library, never the
            // possibly shorter set of cards a Dig instruction saw.
            (
                "LE",
                Some(Amount::CardsIn {
                    zone: CardZone::Library,
                    cards,
                }),
                Some(limit @ Amount::Devotion(_)),
            ) if link
                && cards
                    == [Selector {
                        controller: Who::You,
                        ..Selector::default()
                    }] =>
            {
                return Some(Condition::LibraryAtMost(limit));
            }
            (
                "GT",
                Some(Amount::CardsIn {
                    zone: CardZone::Hand,
                    cards,
                }),
                Some(Amount::LargestHand(Who::Opponent)),
            ) if cards
                == [Selector {
                    controller: Who::You,
                    ..Selector::default()
                }] =>
            {
                Some(MoreCardsInHandThanEachOpponent)
            }
            ("GT", Some(Amount::LargestHand(Who::Opponent)), Some(Amount::HandSize)) => {
                Some(OpponentHasMoreCardsInHand)
            }
            ("LT", Some(Amount::LifeTotal), Some(Amount::StartingLife)) => Some(LifeBelowStarting),
            ("GE", Some(Amount::LifeTotal), Some(Amount::StartingLife)) => {
                Some(LifeAtLeastStartingPlus(0))
            }
            ("GT", Some(Amount::LifeTotal), Some(Amount::StartingLife)) => {
                Some(LifeAtLeastStartingPlus(1))
            }
            ("GE", Some(Amount::LifeTotal), Some(Amount::Calc(base, Calc::Plus(n))))
                if *base == Amount::StartingLife =>
            {
                Some(LifeAtLeastStartingPlus(n))
            }
            ("LE", Some(Amount::LifeTotal), Some(Amount::Calc(base, Calc::HalfDown)))
                if *base == Amount::StartingLife =>
            {
                Some(LifeAtMostHalfStarting)
            }
            ("LE", Some(Amount::Calc(base, Calc::Times(2))), Some(Amount::StartingLife))
                if *base == Amount::LifeTotal =>
            {
                Some(LifeAtMostHalfStarting)
            }
            // CR 608.2h. Only counts of objects or mana values here,
            // which cannot be negative (CR 107.1b).
            (
                "LE",
                Some(Amount::OfTarget { slot: 0, what }),
                Some(
                    count @ (Amount::Count(_)
                    | Amount::HandSize
                    | Amount::Greatest {
                        what: Measure::ManaValue,
                        ..
                    }
                    | Amount::CardsIn {
                        zone: CardZone::Graveyard,
                        ..
                    }),
                ),
            ) if link => return Some(Condition::TargetAtMost { what, count }),
            (
                "LE",
                Some(Amount::OfTarget { slot: 0, what }),
                Some(Amount::CardsIn {
                    zone: CardZone::Hand,
                    cards,
                }),
            ) if link
                && cards
                    == [Selector {
                        controller: Who::You,
                        ..Selector::default()
                    }] =>
            {
                return Some(Condition::TargetAtMost {
                    what,
                    count: Amount::HandSize,
                });
            }
            _ => None,
        };
        if test.is_none() {
            self.block("condition:compare");
        }
        test.map(Condition::PlayerComparison)
    }

    pub(super) fn event_player_count(
        &mut self,
        filter: &str,
        zone: Option<&str>,
        cmp: Cmp,
        n: u32,
    ) -> Option<Condition> {
        let plain = event_controlled(filter)?;
        let permanents = match zone {
            Some("Hand") if plain == "Card" => None,
            None | Some("Battlefield") if !plain.contains(',') => {
                let sel = self.selector(plain)?;
                if !sel.simple_branch() || sel.controller != Who::Any {
                    self.block("condition:qualified event controller");
                    return None;
                }
                Some(sel)
            }
            _ => {
                self.block("condition:event controller zone or alternatives");
                return None;
            }
        };
        Some(Condition::TriggeringPlayerCount { permanents, cmp, n })
    }

    fn present(&mut self, rd: &Rd<'a>, filter: &'a str) -> Option<Condition> {
        // "If you control a commander" / "… your commander" (CR 903.3d).
        if rd.rec.get("PresentCompare").is_none() && rd.rec.get("PresentZone").is_none() {
            match filter {
                "Card.IsCommander+YouCtrl" => {
                    return Some(Condition::ControlCommander { own: false });
                }
                "Card.IsCommander+YouOwn+YouCtrl" | "Card.IsCommander+YouCtrl+YouOwn" => {
                    return Some(Condition::ControlCommander { own: true });
                }
                _ => {}
            }
        }
        let cmp = self.compare(rd.get("PresentCompare").unwrap_or("GE1"));
        let zone = rd.get("PresentZone");
        // CR 406.3. This threshold concerns the cards themselves,
        // including face-down cards, independent of characteristics.
        if zone == Some("Exile")
            && filter == "Card"
            && rd.rec.get("Mode") == Some("CantAttack,CantBlock")
            && rd.rec.get("ValidCard") == Some("Card.Self")
        {
            let (cmp, n) = cmp?;
            return Some(Condition::Compare {
                amount: Amount::AllCardsInExile,
                cmp,
                n,
            });
        }
        // CR 400.3, 402.3, 109.5. Both spellings count the cards
        // in the ability controller's hand, without inspecting faces.
        if zone == Some("Hand") && matches!(filter, "Card.YouOwn" | "Card.YouCtrl") {
            let (cmp, n) = cmp?;
            return Some(Condition::Compare {
                amount: Amount::HandSize,
                cmp,
                n,
            });
        }
        // The Phase event is built before translating its intervening
        // condition. Other modes need their own player binding.
        if rd.rec.get("Mode") == Some("Phase") && event_controlled(filter).is_some() {
            let (cmp, n) = cmp?;
            return self.event_player_count(filter, zone, cmp, n);
        }
        let sel = match zone {
            // An attachment can have only one host (CR 301.5, 303.4).
            None if filter == "Card.Self+AttachedTo Creature" => {
                self.count_selector("Creature.AttachedBy")
            }
            None => self.count_selector(filter),
            Some(_) => self.card_selector(filter),
        };
        let ((cmp, n), mut sel) = (cmp?, sel?);
        match (zone, cmp) {
            (None, Cmp::AtLeast) => Some(Condition::Control {
                what: sel,
                at_least: n,
            }),
            (None, Cmp::AtMost) => Some(Condition::ControlAtMost {
                what: sel,
                at_most: n,
            }),
            (None, Cmp::Exactly) if n == 0 => Some(Condition::ControlAtMost {
                what: sel,
                at_most: 0,
            }),
            (None, _) => Some(Condition::Compare {
                amount: Amount::Count(sel),
                cmp,
                n,
            }),
            (Some("Graveyard"), _) if sel.controller == Who::You => match cmp {
                Cmp::AtLeast => {
                    sel.controller = Who::Any;
                    Some(Condition::CardsInGraveyard {
                        cards: sel,
                        at_least: n,
                    })
                }
                _ => Some(Condition::Compare {
                    amount: Amount::CardsIn {
                        zone: CardZone::Graveyard,
                        cards: vec![sel],
                    },
                    cmp,
                    n,
                }),
            },
            (Some(z), _) => {
                self.block(format!("condition:zone {z}"));
                None
            }
        }
    }

    /// An amount that is counted without a spell or ability resolving (a replacement
    /// effect's "for each …"): a number, or a count of permanents.
    /// CR 614.12. Use X from the entering spell or the current
    /// characteristics of an external replacement's source.
    pub(super) fn counted(&mut self, text: &str, own: bool) -> Option<Amount> {
        if let Ok(n) = text.parse::<u32>() {
            return Some(Amount::Fixed(n));
        }
        match self.expr(text)? {
            a if a.stands_alone() => Some(a),
            a if own && a.entry_x_multiplier().is_some() => Some(a),
            a @ (Amount::SourcePower | Amount::SourceToughness) if !own => Some(a),
            _ => {
                self.block("expr:not countable by a replacement");
                None
            }
        }
    }
}

//! Translate static rules about players, including spell prohibitions,
//! casting permissions and play from other zones.

use super::{
    Rd, Tx, card_type, keyword, keyword_blocker, keywords, merge, owned, player_word,
    positive_keyword_number, protection, require_fields, shape,
};
use card_model::{
    AbilityDef, Activations, AffectZone, Affected, AltCost, AltKind, CardType, CombatRule,
    Condition, ContinuousEffect, Cost, Keyword, PlayZone, PlayerRule, Quality, ReplaceWith,
    Replaces, Selector, Who,
};

impl<'a> Tx<'a> {
    /// Who a D-109 rule is about: Forge's `Caster$` / `Activator$` (absent: any player).
    pub(super) fn rule_players(&mut self, rd: &Rd<'a>, key: &'a str) -> Option<Who> {
        match rd.get(key) {
            None | Some("Player") => Some(Who::Any),
            Some("Opponent" | "Player.Opponent") => Some(Who::Opponent),
            Some("You") => Some(Who::You),
            Some(other) => {
                self.block(format!("{key}:{}", shape(other)));
                None
            }
        }
    }

    /// Where a D-109 rule works: the battlefield (Forge's default), or — for what an effect
    /// object carries — the command zone. A rule on the card itself that works from every
    /// zone ("this spell can't be cast unless …", "you may cast this spell as though it had
    /// flash if …") is about that card, not about players: not built.
    pub(super) fn rule_works_here(&mut self, rd: &Rd<'a>, mode: &str) -> Option<()> {
        match rd.get("EffectZone") {
            None | Some("Battlefield") => Some(()),
            Some("Command") if self.in_effect => Some(()),
            Some(z) => {
                self.block(format!("static:{mode} works from {}", shape(z)));
                None
            }
        }
    }

    /// The spells a D-109 rule is about (`ValidCard$`): card properties only, judged as the
    /// spell would be cast (CR 601.3e). A quality a choice made while casting can change
    /// (mana value, with X) needs explicit proposal support (CR 601.3a/b).
    pub(super) fn rule_spells(&mut self, text: &'a str, mode: &str) -> Option<Vec<Selector>> {
        if text.split(',').any(|a| a.trim() == "Card.Self") {
            self.block(format!("static:{mode} of this card"));
            return None;
        }
        let s = self.card_selector(text)?;
        if s.controller != Who::Any || s.owner != Who::Any || s.other {
            self.block(format!("static:{mode} of whose spells"));
            return None;
        }
        if s.mana_value_min.is_some() || s.mana_value_max.is_some() {
            self.block(format!("static:{mode} by mana value (CR 601.3a)"));
            return None;
        }
        if s.looks_at_pt() {
            self.block(format!("static:{mode} by power or toughness"));
            return None;
        }
        Some(if s == Selector::default() {
            Vec::new()
        } else {
            vec![s]
        })
    }

    /// D-1674. Both prohibitions use the current phase,
    /// even before attackers are declared or in an extra combat.
    fn prohibition_condition(&mut self, rd: &Rd<'a>) -> Option<Option<Condition>> {
        let condition = self.static_condition(rd)?;
        if rd.rec.get("Phases") == Some("BeginCombat->EndCombat")
            && !self.in_effect
            && self.permanent()
            && condition.is_none()
        {
            rd.get("Phases");
            return Some(Some(Condition::DuringCombat));
        }
        Some(condition)
    }

    /// `S:Mode$ CantBeCast` (D-109, CR 601.3): "[players] can't cast [spells] [from …]",
    /// "… more than N [such] spells each turn" (`NumLimitEachTurn$`), "… can cast spells only
    /// any time they could cast a sorcery" (`OnlySorcerySpeed$`, tested for presence). The
    /// zones are Forge's `Origin$`, or the filter word `!wasCastFromTheirHand` ("from
    /// anywhere other than their hands"). Absent `ValidCard$`/`Caster$`: every spell, every
    /// player (Forge's `matchesValidParam`).
    pub(super) fn cant_cast(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("Secondary");
        let who = self.rule_players(rd, "Caster");
        let here = self.rule_works_here(rd, "CantBeCast");
        if !self.in_effect
            && self.permanent()
            && let Some(n) = rd
                .rec
                .get("ValidCard")
                .and_then(|s| s.strip_prefix("Card.cmcLE"))
            && n.bytes().all(|c| c.is_ascii_digit())
            && let Ok(max) = n.parse::<u16>()
        {
            rd.get("ValidCard");
            here?;
            return Some(AbilityDef::PlayerRule {
                who: who?,
                rule: PlayerRule::ForbidManaValueAtMost(u32::from(max)),
                only_if: None,
            });
        }
        if !self.in_effect
            && self.permanent()
            && rd.rec.get("ValidCard") == Some("Card.nonCreature+cmcEQChosen")
        {
            rd.get("ValidCard");
            here?;
            return Some(AbilityDef::PlayerRule {
                who: who?,
                rule: PlayerRule::ForbidChosenNoncreatureValue,
                only_if: None,
            });
        }
        // D-2503. Keep the mana-value ceiling separate from a
        // prohibition on spells with X in their mana costs.
        if !self.in_effect
            && self.permanent()
            && let Some(n) = rd
                .rec
                .get("ValidCard")
                .and_then(|s| s.strip_prefix("Card.nonCreature+cmcGE"))
                .and_then(positive_keyword_number)
        {
            rd.get("ValidCard");
            here?;
            return Some(AbilityDef::PlayerRule {
                who: who?,
                rule: PlayerRule::NoncreatureManaLimit(n - 1),
                only_if: None,
            });
        }
        if rd.rec.get("cmcGT") == Some("Land")
            && matches!(
                rd.rec.get("ValidCard"),
                Some("Card.nonCreature+nonLand" | "Card.nonCreature")
            )
            && !self.in_effect
            && self.permanent()
        {
            rd.get("cmcGT");
            rd.get("ValidCard");
            here?;
            return Some(AbilityDef::PlayerRule {
                who: who?,
                rule: PlayerRule::NoncreatureLandLimit,
                only_if: None,
            });
        }
        let mut from: Vec<AffectZone> = Vec::new();
        let spells = match rd.get("ValidCard") {
            None => Some(Vec::new()),
            Some("Card.!wasCastFromTheirHand") => {
                from = vec![
                    AffectZone::Graveyard,
                    AffectZone::Library,
                    AffectZone::Exile,
                    AffectZone::Command,
                ];
                Some(Vec::new())
            }
            Some(text) if text.contains("wasCast") => {
                self.block(format!("static:CantBeCast {}", shape(text)));
                None
            }
            // D-784. Consider X during the proposal (CR 601.3a).
            Some("Card.cmcEven")
                if !self.in_effect
                    && ["Origin", "NumLimitEachTurn", "OnlySorcerySpeed"]
                        .iter()
                        .all(|k| rd.rec.get(k).is_none()) =>
            {
                Some(vec![Selector {
                    mana_test: Some(card_model::ManaTest::EvenValue),
                    ..Default::default()
                }])
            }
            Some(text) => self.rule_spells(text, "CantBeCast"),
        };
        if let Some(zones) = rd.get("Origin") {
            if !from.is_empty() {
                self.block("static:CantBeCast two origins");
                return None;
            }
            for z in zones.split(',').map(str::trim) {
                let zone = match z {
                    "Hand" => AffectZone::Hand,
                    "Graveyard" => AffectZone::Graveyard,
                    "Library" => AffectZone::Library,
                    "Exile" => AffectZone::Exile,
                    "Command" => AffectZone::Command,
                    other => {
                        self.block(format!("static:CantBeCast from {}", shape(other)));
                        return None;
                    }
                };
                if !from.contains(&zone) {
                    from.push(zone);
                }
            }
            from.sort();
        }
        let more_than = match rd.get("NumLimitEachTurn") {
            None => Some(None),
            Some(n) => match n.parse::<u32>() {
                Ok(n) if n > 0 => Some(Some(n)),
                _ => {
                    self.block("static:CantBeCast limit");
                    None
                }
            },
        };
        let unless_sorcery_timing = rd.get("OnlySorcerySpeed").is_some();
        let only_if = self.prohibition_condition(rd);
        let (who, _, spells, more_than, only_if) = (who?, here?, spells?, more_than?, only_if?);
        if unless_sorcery_timing && more_than.is_some() {
            self.block("static:CantBeCast limit and timing");
            return None;
        }
        Some(AbilityDef::PlayerRule {
            who,
            rule: PlayerRule::CantCast {
                spells,
                from,
                more_than,
                unless_sorcery_timing,
            },
            only_if,
        })
    }

    /// `S:Mode$ CantGainLife | CantLoseLife | CantChangeLife` (D-111, CR 119.7, 119.8): a
    /// rule about the players of `ValidPlayer$` (Forge: `StaticAbilityCantGainLosePayLife`;
    /// "can't change" is both, and both stop paying life).
    pub(super) fn cant_change_life(&mut self, rd: &Rd<'a>, mode: &str) -> Option<AbilityDef> {
        rd.get("Secondary");
        let enchanted = rd.rec.get("ValidPlayer") == Some("Player.EnchantedBy")
            && matches!(
                self.enchant,
                Some("Player" | "Opponent" | "Player.Opponent")
            )
            && self.granting == 0
            && !self.in_effect
            && !self.in_delayed;
        let who = if enchanted {
            rd.get("ValidPlayer");
            Some(Who::Any)
        } else {
            self.rule_players(rd, "ValidPlayer")
        };
        let here = self.rule_works_here(rd, mode);
        let only_if = self.static_condition(rd);
        let (who, _, only_if) = (who?, here?, only_if?);
        Some(AbilityDef::PlayerRule {
            who,
            rule: PlayerRule::CantChangeLife {
                enchanted,
                gain: mode != "CantLoseLife",
                loss: mode != "CantGainLife",
            },
            only_if,
        })
    }

    /// `S:Mode$ CastWithFlash` (D-109, CR 601.3, 609.4): "[you] may cast [spells] as though
    /// they had flash" — of spells only (`ValidSA$ Spell`; loyalty abilities and equip "as
    /// though they had flash" stay blocked).
    pub(super) fn cast_with_flash(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("Secondary");
        // CR 702.8a. Listing every supported casting zone is equivalent to
        // omitting a zone filter. A narrower list needs a distinct rule.
        if let Some(zones) = rd.get("AffectedZone")
            && zones != "Exile,Graveyard,Hand,Library,Command"
        {
            self.block(format!("static:CastWithFlash in {}", shape(zones)));
            return None;
        }
        let for_spells = match rd.get("ValidSA") {
            Some("Spell") => Some(()),
            other => {
                self.block(format!(
                    "static:CastWithFlash for {}",
                    other.map_or("anything".to_string(), shape)
                ));
                None
            }
        };
        let who = self.rule_players(rd, "Caster");
        let here = self.rule_works_here(rd, "CastWithFlash");
        let spells = match rd.get("ValidCard") {
            None => Some(Vec::new()),
            // CR 601.3. Each alternative qualifies on its own.
            Some(text) if text.contains(',') => {
                let mut spells = Vec::new();
                for part in text.split(',') {
                    let branch = self.rule_spells(part.trim(), "CastWithFlash")?;
                    if branch.is_empty() {
                        self.block("static:CastWithFlash unrestricted alternative");
                        return None;
                    }
                    spells.extend(branch);
                }
                Some(merge(&spells).map_or(spells, |s| vec![s]))
            }
            Some(text) => self.rule_spells(text, "CastWithFlash"),
        };
        let only_if = self.static_condition(rd);
        let (_, who, _, spells, only_if) = (for_spells?, who?, here?, spells?, only_if?);
        Some(AbilityDef::PlayerRule {
            who,
            rule: PlayerRule::CastAsThoughFlash { spells },
            only_if,
        })
    }

    /// `S:Mode$ CantBeActivated` (D-109, CR 602.5): "activated abilities of [`ValidCard$`]
    /// can't be activated [unless they're mana abilities]" / "[`Activator$`] can't activate
    /// abilities of …". `ValidSA$`: absent or `Activated` — every activated ability, mana
    /// abilities included (CR 605.3); `Activated.!ManaAbility` — all but mana abilities;
    /// `Activated.Loyalty`. `AffectedZone$`: the one zone the source must be in (absent: any
    /// zone). With `CantAttack`/`CantBlock` in the same line ("enchanted creature can't
    /// attack or block, and its activated abilities can't be activated"), those are combat
    /// rules about the same creatures.
    pub(super) fn cant_activate(&mut self, rd: &Rd<'a>, mode: &str) -> Option<AbilityDef> {
        rd.get("Secondary");
        let sources = match rd.get("ValidCard") {
            None => Some(Affected::All(Selector::default())),
            Some(text) => self.affected(text),
        };
        let abilities = match rd.get("ValidSA") {
            None | Some("Activated") => Some(Activations::All),
            Some("Activated.!ManaAbility") => Some(Activations::NotMana),
            Some("Activated.Loyalty") => Some(Activations::Loyalty),
            Some(other) => {
                self.block(format!("static:CantBeActivated abilities {}", shape(other)));
                None
            }
        };
        let zones = match rd.get("AffectedZone") {
            None => Some(Vec::new()),
            Some("Battlefield") => Some(vec![AffectZone::Battlefield]),
            Some("Graveyard") => Some(vec![AffectZone::Graveyard]),
            Some(other) => {
                self.block(format!("static:CantBeActivated in {}", shape(other)));
                None
            }
        };
        let who = self.rule_players(rd, "Activator");
        let here = self.rule_works_here(rd, "CantBeActivated");
        let only_if = self.prohibition_condition(rd);
        let (sources, abilities, zones, who, _, only_if) =
            (sources?, abilities?, zones?, who?, here?, only_if?);
        // Forge's default is every zone; "activated abilities of artifacts" with no zone
        // would be about artifact cards in hands and graveyards too — no card has been
        // read that means it: not built.
        // (Loyalty abilities work only on the battlefield: CR 606.3.)
        if zones.is_empty()
            && abilities != Activations::Loyalty
            && matches!(&sources, Affected::All(s) if *s != Selector::default())
        {
            self.block("static:CantBeActivated of cards in every zone");
            return None;
        }
        if matches!(sources, Affected::InZones { .. }) {
            self.block("static:CantBeActivated of cards in other zones");
            return None;
        }
        // The combat rules of the same line, about the same creatures, in printed order.
        let mut out = Vec::new();
        for m in mode.split(',') {
            let rule = match m {
                "CantAttack" => CombatRule::CantAttack,
                "CantBlock" => CombatRule::CantBlock,
                _ => continue,
            };
            if only_if.is_some() || who != Who::Any {
                self.block("static:CantBeActivated with combat rules under a condition");
                return None;
            }
            out.push(AbilityDef::CombatRule {
                affected: sources.clone(),
                rule,
            });
        }
        out.push(AbilityDef::PlayerRule {
            who,
            rule: PlayerRule::CantActivate {
                sources,
                zones,
                abilities,
            },
            only_if,
        });
        let first = out.remove(0);
        self.additional.extend(out);
        Some(first)
    }

    /// Is this `Mode$ Continuous` line (also) a rule about players or about where cards may
    /// be played from? Forge applies these keys to the affected *players* (`Affected$ You`)
    /// or lets the affected *cards* be played from their zone (`MayPlay$`).
    pub(super) fn is_player_static(rd: &Rd<'a>) -> bool {
        const KEYS: [&str; 5] = [
            "SetMaxHandSize",
            "RaiseMaxHandSize",
            "AdjustLandPlays",
            "MayPlay",
            "MayLookAt",
        ];
        KEYS.iter().any(|k| rd.rec.get(k).is_some())
            || rd.rec.get("Affected").is_some_and(|a| {
                a.split(',')
                    .any(|alt| player_word(alt.trim().split('.').next().unwrap_or("")))
            })
    }

    /// A `Mode$ Continuous` line about players (`Affected$ You | SetMaxHandSize$ Unlimited`)
    /// or about cards that may be played from a zone (`Affected$ Land.YouOwn | MayPlay$ True
    /// | AffectedZone$ Graveyard`), compiled to [`AbilityDef::PlayerRule`]s. Card
    /// alternatives of the same line that are given keywords ("you and creatures you
    /// control have hexproof") become static abilities of their own. The first ability is
    /// returned, the rest go to `self.additional`.
    pub(super) fn player_static(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        // (Looked at below; read here so that an early failure names only what failed.)
        for key in ["MayPlay", "MayLookAt", "AffectedZone", "EffectZone"] {
            rd.get(key);
        }
        if rd.get("AffectedDefined").is_some() {
            self.block("static:player rule AffectedDefined");
            return None;
        }
        let Some(affected) = rd.get("Affected") else {
            self.block("static:player rule without Affected");
            return None;
        };
        let mut players: Vec<Who> = Vec::new();
        let mut cards: Vec<&'a str> = Vec::new();
        for alt in affected.split(',').map(str::trim) {
            match alt {
                "You" => players.push(Who::You),
                "Player" => players.push(Who::Any),
                "Opponent" | "Player.Opponent" => players.push(Who::Opponent),
                _ if player_word(alt.split('.').next().unwrap_or("")) => {
                    self.block(format!("filter:player {}", shape(alt)));
                    return None;
                }
                _ => cards.push(alt),
            }
        }
        if players.len() > 1 {
            self.block("filter:several kinds of player");
            return None;
        }
        // CR 613.11. Top-card permissions are rules for a
        // player. They consult the completed layer view and can
        // count distinct current powers. Characteristic-changing
        // abilities below must remain countable inside the walk.
        let library_permission = players.is_empty()
            && !cards.is_empty()
            && rd.rec.get("AffectedZone") == Some("Library")
            && (rd.rec.get("MayPlay").is_some() || rd.rec.get("MayLookAt").is_some())
            && rd.rec.get("AddKeyword").is_none();
        let solved = library_permission
            && self.printed_case()
            && rd.rec.get("IsPresent") == Some("Card.Self+IsSolved");
        let only_if = if solved {
            rd.get("IsPresent");
            if rd.rec.get("MayLookAt") != Some("You") {
                self.block("Case:expected private top card permission");
                return None;
            }
            if rd.rec.get("MayPlay").is_some() {
                // This script also emits its unfiltered inspection rule
                // as a secondary entry. Never silently widen a filter.
                if !self.face.statics.iter().any(|s| {
                    require_fields(
                        s,
                        &[
                            ("Mode", "Continuous"),
                            ("Affected", "Card.TopLibrary+YouCtrl"),
                            ("IsPresent", "Card.Self+IsSolved"),
                            ("AffectedZone", "Library"),
                            ("MayLookAt", "You"),
                            ("Secondary", "True"),
                        ],
                    )
                    .is_some()
                }) {
                    self.block("Case:missing unfiltered inspection rule");
                    return None;
                }
            } else if rd.get("Secondary") != Some("True") || affected != "Card.TopLibrary+YouCtrl" {
                self.block("Case:expected secondary inspection");
                return None;
            }
            Some(Condition::Solved)
        } else {
            self.static_test(rd, !library_permission)?
        };
        let mut out: Vec<AbilityDef> = Vec::new();
        let rule = |who: Who, rule: PlayerRule| AbilityDef::PlayerRule {
            who,
            rule,
            only_if: only_if.clone(),
        };
        // Keywords: players have hexproof or shroud; permanents any keyword.
        let mut keywords: Vec<&'a str> = Vec::new();
        if let Some(kw) = rd.get("AddKeyword") {
            keywords = kw.split('&').map(str::trim).collect();
        }
        if let Some(&who) = players.first() {
            // CR 701.38d. All extra votes occur at the voter's usual place.
            match (rd.get("AdditionalVote"), rd.get("AdditionalOptionalVote")) {
                (None, None) => {}
                (Some("1"), None) | (None, Some("1"))
                    if who == Who::You && only_if.is_none() && self.permanent() =>
                {
                    out.push(rule(
                        who,
                        PlayerRule::AdditionalVote {
                            optional: rd.rec.get("AdditionalOptionalVote").is_some(),
                        },
                    ));
                }
                _ => {
                    self.block("static:unsupported additional vote");
                    return None;
                }
            }
            if let Some(chooser) = rd.get("DeclaresAttackers") {
                if chooser != "You"
                    || !self.in_effect
                    || self.granting == 0
                    || who != Who::Any
                    || only_if.is_some()
                {
                    self.block("static:unsupported attacker decision");
                    return None;
                }
                out.push(rule(who, PlayerRule::ChooseAttackers));
            }
            if let Some(chooser) = rd.get("DeclaresBlockers") {
                let attacking_player = match chooser {
                    "AttackingPlayer"
                        if self.granting == 0
                            && self.permanent()
                            && who == Who::Any
                            && only_if.is_none() =>
                    {
                        true
                    }
                    "You"
                        if self.in_effect
                            && self.granting != 0
                            && who != Who::You
                            && only_if.is_none() =>
                    {
                        false
                    }
                    _ => {
                        self.block("static:unsupported blocker decision");
                        return None;
                    }
                };
                out.push(rule(who, PlayerRule::ChooseBlocks { attacking_player }));
            }
            // A player's maximum hand size (CR 402.2).
            match rd.get("SetMaxHandSize") {
                None => {}
                Some("Unlimited") => out.push(rule(who, PlayerRule::NoMaximumHandSize)),
                Some(n) => match n.parse::<u32>() {
                    Ok(n) => out.push(rule(who, PlayerRule::MaximumHandSize(n))),
                    Err(_) => {
                        self.block("static:SetMaxHandSize variable");
                        return None;
                    }
                },
            }
            if let Some(n) = rd.get("RaiseMaxHandSize") {
                match n.trim_start_matches('+').parse::<i32>() {
                    Ok(n) => out.push(rule(who, PlayerRule::MaximumHandSizeBy(n))),
                    Err(_) => {
                        self.block("static:RaiseMaxHandSize variable");
                        return None;
                    }
                }
            }
            // Land plays (CR 305.2).
            match rd.get("AdjustLandPlays") {
                None => {}
                Some("Unlimited") => out.push(rule(who, PlayerRule::AnyNumberOfLandPlays)),
                Some(n) => match n.parse::<u32>() {
                    Ok(n) if n > 0 => out.push(rule(who, PlayerRule::AdditionalLandPlays(n))),
                    _ => {
                        self.block("static:AdjustLandPlays variable");
                        return None;
                    }
                },
            }
            for k in &keywords {
                if let Some(Keyword::HexproofFrom(q)) = keyword(k) {
                    out.push(rule(who, PlayerRule::HexproofFrom(q)));
                    continue;
                }
                match *k {
                    "Hexproof" => out.push(rule(who, PlayerRule::Hexproof)),
                    "Shroud" => out.push(rule(who, PlayerRule::Shroud)),
                    text if cards.is_empty()
                        && (only_if.is_none()
                            || rd.rec.get("IsPresent") == Some("Card.Self+untapped"))
                        && let Some((
                            kind @ ("Permanent" | "Artifact" | "Land" | "Land.nonBasic"
                            | "Creature"),
                            n,
                        )) = text
                            .strip_prefix("UntapAdjust:")
                            .and_then(|s| s.split_once(':'))
                        && let Ok(count @ 1..) = n.parse::<u32>() =>
                    {
                        let what = Box::new(self.permanent_selector(kind)?);
                        out.push(rule(who, PlayerRule::UntapLimit { what, count }));
                    }
                    "CantSearchLibrary"
                        if who == Who::Any
                            && cards.is_empty()
                            && only_if.is_none()
                            && self.permanent()
                            && !self.in_effect
                            && self.granting == 0
                            && let Some(price) = rd.rec.get("IgnoreEffectCost")
                            && let Some(n) = positive_keyword_number(price)
                            && require_fields(
                                rd.rec,
                                &[
                                    ("Mode", "Continuous"),
                                    ("Affected", "Player"),
                                    ("AddKeyword", "CantSearchLibrary"),
                                    ("IgnoreEffectCost", price),
                                ],
                            )
                            .is_some() =>
                    {
                        rd.get("IgnoreEffectCost");
                        out.push(rule(who, PlayerRule::SearchBanUntilPaid(n)));
                    }
                    keyword @ ("LimitSearchLibrary"
                    | "CantSearchLibrary"
                    | "Spells and abilities you control can't cause you to search your library.")
                        if who == Who::Opponent
                            && cards.is_empty()
                            && only_if.is_none()
                            && self.permanent()
                            && !self.in_effect
                            && self.granting == 0 =>
                    {
                        out.push(rule(
                            who,
                            match keyword {
                                "LimitSearchLibrary" => PlayerRule::SearchTopFour,
                                "CantSearchLibrary" => PlayerRule::CantSearchLibraries,
                                _ => PlayerRule::CantCauseOwnSearch,
                            },
                        ))
                    }
                    "PayLifeInsteadOf:B"
                        if who == Who::You
                            && cards.is_empty()
                            && only_if.is_none()
                            && self.permanent()
                            && !self.in_effect
                            && self.granting == 0 =>
                    {
                        out.push(rule(who, PlayerRule::PayLifeForBlack))
                    }
                    "Protection:ChosenType"
                        if self.permanent() && !self.in_effect && self.granting == 0 =>
                    {
                        out.push(rule(who, PlayerRule::Protection(Quality::ChosenCardType)));
                    }
                    // CR 702.16b, 702.16e: "you have protection from …" (D-108). (A player's
                    // "from the chosen color" isn't bound anywhere: not built.)
                    other
                        if protection(other)
                            .is_some_and(|qs| !qs.contains(&Quality::ChosenColor)) =>
                    {
                        for q in protection(other).unwrap_or_default() {
                            out.push(rule(who, PlayerRule::Protection(q)));
                        }
                    }
                    other => {
                        self.block(format!("player keyword:{}", shape(other)));
                        return None;
                    }
                }
            }
            if out.is_empty() {
                self.block("static:player rule-nothing");
                return None;
            }
        } else {
            // Only cards: what the line says about players means nothing for them.
            for key in ["SetMaxHandSize", "RaiseMaxHandSize", "AdjustLandPlays"] {
                if rd.get(key).is_some() {
                    self.block(format!("static:{key} for cards"));
                    return None;
                }
            }
        }
        if !cards.is_empty() {
            let may_play = rd.get("MayPlay");
            let may_look = rd
                .get("MayLookAt")
                .filter(|_| !solved || may_play.is_none());
            if may_play.is_some() || may_look.is_some() {
                if !keywords.is_empty() {
                    self.block("static:MayPlay with keywords");
                    return None;
                }
                out.extend(self.play_from(rd, &cards, may_play, may_look, &only_if)?);
            } else if !keywords.is_empty() {
                // Each alternative is its own static ability: keywords given twice are
                // given once (CR 702: these keywords are redundant).
                let mut ks = Vec::new();
                for k in &keywords {
                    if *k == "Protection:ChosenType"
                        && self.permanent()
                        && !self.in_effect
                        && self.granting == 0
                    {
                        ks.push(Keyword::Protection(Quality::ChosenCardType));
                        continue;
                    }
                    match self::keywords(k) {
                        Some(k) => ks.extend(k),
                        None => {
                            self.block(keyword_blocker(k));
                            return None;
                        }
                    }
                }
                // Only on the battlefield.
                if rd.get("AffectedZone").is_some_and(|z| z != "Battlefield") {
                    self.block("static:player rule AffectedZone");
                    return None;
                }
                if rd.get("EffectZone").is_some_and(|z| z != "Battlefield") {
                    self.block("static:player rule EffectZone");
                    return None;
                }
                for alt in &cards {
                    let affected = self.affected(alt)?;
                    out.push(AbilityDef::Static {
                        affected,
                        effects: vec![ContinuousEffect::AddKeywords(ks.clone())],
                        only_if: only_if.clone(),
                    });
                }
            } else {
                self.block("static:player rule with cards");
                return None;
            }
        } else if rd.get("MayPlay").is_some() || rd.get("MayLookAt").is_some() {
            self.block("static:MayPlay for players");
            return None;
        }
        if cards.is_empty() || !players.is_empty() {
            // A rule about players works where the permanent is.
            if rd.get("AffectedZone").is_some() {
                self.block("static:player rule AffectedZone");
                return None;
            }
        }
        if out.is_empty() {
            self.block("static:player rule-nothing");
            return None;
        }
        let first = out.remove(0);
        self.additional.extend(out);
        Some(first)
    }

    /// `MayPlay$ True` / `MayLookAt$ …` for the cards `alts` of a static ability: which
    /// cards of which zone the controller may play (CR 601.3, 116.2a) or look at (CR
    /// 401.5).
    fn play_from(
        &mut self,
        rd: &Rd<'a>,
        alts: &[&'a str],
        may_play: Option<&'a str>,
        may_look: Option<&'a str>,
        only_if: &Option<Condition>,
    ) -> Option<Vec<AbilityDef>> {
        let rule = |rule: PlayerRule| AbilityDef::PlayerRule {
            who: Who::You,
            rule,
            only_if: only_if.clone(),
        };
        if may_play.is_some_and(|v| v != "True") {
            self.block("static:MayPlay value");
            return None;
        }
        let mut zones: Vec<PlayZone> = Vec::new();
        let affected_zone = rd.get("AffectedZone");
        if self.granting == 1
            && !self.in_effect
            && self.permanent()
            && only_if.is_none()
            && alts == ["Card.ExiledWithSource"]
            && affected_zone == Some("Exile")
            && may_play == Some("True")
            && may_look.is_none()
            && self
                .class_exile_pair()
                .is_some_and(|(_, rule)| core::ptr::eq(rd.rec, rule))
        {
            self.rule_works_here(rd, "MayPlay")?;
            rd.get("MayPlayIgnoreType");
            return Some(vec![rule(PlayerRule::ClassExile)]);
        }
        // CR 401.5. A public reveal of every library is a rule
        // about each player, with no permission to play any card.
        if alts == ["Card.TopLibrary"]
            && affected_zone == Some("Library")
            && may_look == Some("Player")
            && may_play.is_none()
            && self.permanent()
            && !self.in_effect
            && self.granting == 0
            && only_if.is_none()
            && matches!(rd.rec.get("EffectZone"), None | Some("Battlefield"))
        {
            rd.get("EffectZone");
            return Some(vec![AbilityDef::PlayerRule {
                who: Who::Any,
                rule: PlayerRule::TopCardRevealed,
                only_if: None,
            }]);
        }
        // D-1758. The grant verifies its own duration too.
        if self.in_effect
            && may_play == Some("True")
            && may_look.is_none()
            && affected_zone == Some("Exile")
            && alts == ["Land.IsRemembered"]
            && only_if.is_none()
            && rd.rec.get("Duration") == Some("Permanent")
            && rd.rec.get("Secondary") == Some("True")
        {
            rd.get("Duration");
            rd.get("Secondary");
        }
        // D-1218. Verify the exact activated grant, group and
        // duration in validation before using the shared allowance.
        if self.in_effect
            && may_play == Some("True")
            && may_look.is_none()
            && affected_zone == Some("Exile,Stack")
            && alts == ["Instant.IsRemembered", "Sorcery.IsRemembered"]
            && only_if.is_none()
            && rd.rec.get("MayPlayLimit") == Some("1")
        {
            rd.get("MayPlayLimit");
            return Some(vec![rule(PlayerRule::CastOneExiledSpell)]);
        }
        if self.in_effect
            && may_play == Some("True")
            && may_look.is_none()
            && affected_zone == Some("Graveyard")
            && alts == ["Creature.nonLand+YouCtrl"]
            && only_if.is_none()
            && rd.rec.get("MayPlayLimit") == Some("1")
        {
            rd.get("MayPlayLimit");
            return Some(vec![rule(PlayerRule::ZoneSpell(
                card_model::ZoneSpell::GraveyardCreatureThisTurn,
            ))]);
        }
        if self.in_effect
            && may_play == Some("True")
            && may_look.is_none()
            && affected_zone == Some("Graveyard,Exile")
            && matches!(
                alts,
                ["Card.nonLand+IsRemembered" | "Card.IsRemembered+nonLand"]
            )
            && only_if.is_none()
            && rd.rec.get("MayPlayLimit") == Some("1")
        {
            rd.get("MayPlayLimit");
            return Some(vec![rule(PlayerRule::ZoneSpell(
                card_model::ZoneSpell::MilledThisTurn,
            ))]);
        }
        // D-965. This condition follows every matching exiled card,
        // independent of which effect exiled it.
        if let [filter] = alts
            && let Some(name) = filter.strip_prefix("Card.YouDontOwn+counters_GE1_")
            && affected_zone == Some("Exile")
            && may_play == Some("True")
            && may_look.is_none()
            && self.permanent()
            && !self.in_effect
            && self.granting == 0
            && *only_if == Some(Condition::YourTurn)
            && rd.rec.get("MayPlayIgnoreType") == Some("True")
        {
            self.rule_works_here(rd, "MayPlay")?;
            rd.get("MayPlayIgnoreType");
            return Some(vec![rule(PlayerRule::PlayOthersMarked(
                self.counter_kind(Some(name))?,
            ))]);
        }
        // D-1724. A current, per-source allowance limited to cards
        // this permanent's printed ability exiled on this turn.
        if let [filter] = alts
            && let Some(limit) = filter
                .strip_prefix("Card.nonLand+cmcLE")
                .and_then(|s| s.strip_suffix("+ExiledWithSource+ThisTurnEntered"))
            && affected_zone == Some("Exile")
            && may_play == Some("True")
            && may_look.is_none()
            && !self.in_effect
            && self.granting == 0
            && self.permanent()
            && only_if.is_none()
            && rd.rec.get("MayPlayLimit") == Some("1")
            && rd.rec.get("MayPlayWithoutManaCost") == Some("True")
        {
            self.rule_works_here(rd, "MayPlay")?;
            rd.get("MayPlayLimit");
            rd.get("MayPlayWithoutManaCost");
            let kind = |s: &str| {
                s.strip_suffix(".YouCtrl")
                    .and_then(card_model::CreatureType::named)
            };
            let Some((a, b)) = self
                .svar(limit)
                .and_then(|s| s.strip_prefix("Count$Valid "))
                .and_then(|s| s.split_once(','))
                .and_then(|(a, b)| Some((kind(a)?, kind(b)?)))
            else {
                self.block("static:linked spell mana value limit");
                return None;
            };
            return Some(vec![AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::LimitedPrice(card_model::LimitedPrice::LinkedThisTurn(a, b)),
                cost: Cost::default(),
                own_mana: false,
                only_if: None,
            })]);
        }
        // D-569. One printed instruction exiles the top cards face up.
        // Link the objects actually exiled to this permanent's permission.
        if alts == ["Card.ExiledWithSource"]
            && affected_zone == Some("Exile")
            && may_play == Some("True")
            && may_look.is_none()
            && self.permanent()
            && !self.in_effect
            && self.granting == 0
        {
            self.rule_works_here(rd, "MayPlay")?;
            let exiles = self
                .face
                .abilities
                .iter()
                .chain(self.records.iter().map(|(_, r)| r))
                .filter(|r| {
                    r.get("DestinationZone") == Some("Exile")
                        || r.get("Destination") == Some("Exile")
                })
                .collect::<Vec<_>>();
            // D-577. The linked card can only be cast for life.
            // This does not grant the ordinary spell permission.
            if let [r] = exiles.as_slice()
                && r.head() == Some(("DB", "ChangeZone"))
                && r.get("Defined") == Some("ReplacedCard")
                && self
                    .face
                    .replacements
                    .iter()
                    .any(|rep| rep.get("ValidLKI") == Some("Card.!token+YouDontCtrl+OppOwn"))
                && *only_if == Some(Condition::YourTurn)
                && rd.rec.get("MayPlayAltManaCost") == Some("PayLife<ConvertedManaCost>")
            {
                rd.get("MayPlayAltManaCost");
                return Some(vec![AbilityDef::AlternativeCost(card_model::AltCost {
                    kind: AltKind::LinkedExileLife,
                    cost: Cost::default(),
                    only_if: None,
                    own_mana: false,
                })]);
            }
            if let [r] = exiles.as_slice()
                && r.head().is_some_and(|(_, api)| api == "Dig")
                && r.get("DestinationZone") == Some("Exile")
                && r.get("Defined") == Some("You")
                && r.get("ChangeNum") == Some("All")
                && r.get("ChangeValid").is_none()
                && r.get("Reveal").is_none()
                && !self.oracle_says("look at the top")
            {
                return Some(vec![rule(PlayerRule::PlayLinked)]);
            }
            self.block("static:need one linked top-card exile");
            return None;
        }
        // CR 107.14, 118.9. The grant provides only a price.
        // The caller checks the proposed face and zone permission.
        if alts == ["Card.YouCtrl+Permanent+nonLand"]
            && affected_zone == Some("Hand,Graveyard,Exile,Library,Command")
            && may_play == Some("True")
            && may_look.is_none()
            && only_if.is_none()
            && !self.in_effect
            && self.granting == 0
            && self.permanent()
            && rd.get("MayPlayDontGrantZonePermissions") == Some("True")
            && let Some(energy) = rd
                .get("MayPlayAltManaCost")
                .and_then(|v| v.strip_prefix("PayEnergy<")?.strip_suffix('>'))
                .and_then(positive_keyword_number)
        {
            self.rule_works_here(rd, "MayPlay")?;
            return Some(vec![AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::PermanentEnergyPrice,
                cost: Cost {
                    energy,
                    ..Cost::default()
                },
                only_if: None,
                own_mana: false,
            })]);
        }
        // CR 118.9a, 601.3. A single alternative price for
        // casts independently permitted from these zones.
        if rd.rec.get("MayPlayLimit") == Some("1")
            && may_play == Some("True")
            && may_look.is_none()
            && !self.in_effect
            && self.granting == 0
            && self.permanent()
            && rd.rec.get("EffectZone").is_none()
            && (rd.rec.get("MayPlayAltManaCost").is_some()
                || rd.rec.get("MayPlayWithoutManaCost").is_some())
        {
            use card_model::LimitedPrice::*;
            rd.get("MayPlayLimit");
            let zero = rd.get("MayPlayAltManaCost");
            let free = rd.get("MayPlayWithoutManaCost");
            let no_zone = rd.get("MayPlayDontGrantZonePermissions");
            let price = match (zero, free, no_zone, affected_zone, alts) {
                (
                    Some("0"),
                    None,
                    Some("True"),
                    Some("Hand,Graveyard,Library,Exile,Command"),
                    ["Card.nonLand+cmcLEX"],
                ) if self.svar("X") == Some("Count$CardCounters.TIME") => TimeCounters,
                (
                    Some("0"),
                    None,
                    Some("True"),
                    Some("Hand,Graveyard,Library,Exile,Command"),
                    [test],
                ) if let Some(max) = test
                    .strip_prefix("Card.nonLand+YouDontOwn+cmcLE")
                    .and_then(|x| x.parse().ok()) =>
                {
                    NotOwned { max }
                }
                (
                    Some("0"),
                    None,
                    Some("True"),
                    Some("Hand"),
                    ["Card.nonLand+Colorless+YouOwn"],
                ) => ColorlessInHand,
                (
                    Some("0"),
                    None,
                    Some("True"),
                    Some("Exile"),
                    [which @ ("Card.YouCtrl+nonLand" | "Card.nonLand" | "Creature.nonLand")],
                ) => Exile {
                    creatures: *which == "Creature.nonLand",
                    your_turn: only_if.is_some(),
                },
                (
                    None,
                    Some("True"),
                    Some("True"),
                    Some("Library,Hand"),
                    ["Card.nonLand+TopLibrary+YouCtrl", "Card.nonLand+YouOwn"],
                ) => HandOrTop,
                (
                    None,
                    Some("True"),
                    None,
                    Some("Hand"),
                    ["Card.Instant+YouOwn", "Card.Sorcery+YouOwn"],
                ) => HandInstantOrSorcery,
                (None, Some("True"), None, Some("Hand"), ["Card.nonCreature+YouOwn", other])
                    if let Some(kind) = other
                        .strip_prefix("Card.")
                        .and_then(|t| t.strip_suffix("+YouOwn"))
                        .and_then(card_model::CreatureType::named) =>
                {
                    HandNoncreatureOr(kind)
                }
                (
                    Some("PayLife<ConvertedManaCost>"),
                    None,
                    Some("True"),
                    Some("Hand"),
                    ["Card.YouCtrl+nonLand"],
                ) => LifeFromHand,
                (
                    Some("PayLife<ConvertedManaCost>"),
                    None,
                    Some("True"),
                    Some("Hand,Graveyard,Exile,Library,Command"),
                    ["Card.Enchantment+YouCtrl+nonLand"],
                ) => LifeForEnchantment,
                _ => {
                    self.block("static:limited price or filter");
                    return None;
                }
            };
            if *only_if != price.your_turn().then_some(Condition::YourTurn) {
                self.block("static:limited price condition");
                return None;
            }
            return Some(vec![AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::LimitedPrice(price),
                cost: Cost::default(),
                own_mana: false,
                only_if: None,
            })]);
        }
        // CR 118.8, 601.3. This payment belongs to this permission
        // only. The ordinary top-card rule would omit its payment.
        if !self.in_effect
            && self.granting == 0
            && self.permanent()
            && only_if.is_none()
            && may_play == Some("True")
            && may_look.is_none()
            && affected_zone == Some("Library")
            && alts == ["Card.TopLibrary+YouOwn+nonLand"]
            && let Some(price) = rd.get("RaiseCost")
        {
            let price = self.cost(price)?;
            let permission = if price
                == (Cost {
                    sacrifice: Some(Cost::sacrifice_nonland()),
                    ..Default::default()
                }) {
                card_model::ZoneSpell::TopForNonland
            } else if price
                == (Cost {
                    remove_any: Some(Box::new(card_model::CounterCost::among_creatures(1))),
                    ..Default::default()
                })
            {
                card_model::ZoneSpell::TopForCreatureCounter
            } else {
                self.block("static:unsupported library casting cost");
                return None;
            };
            return Some(vec![rule(PlayerRule::ZoneSpell(permission))]);
        }
        // CR 118.8. The extra cards pay for this permission alone.
        if !self.in_effect
            && self.granting == 0
            && self.permanent()
            && may_play == Some("True")
            && may_look.is_none()
            && *only_if == Some(Condition::YourTurn)
            && alts == ["Creature.YouOwn"]
            && affected_zone == Some("Graveyard")
            && let Some(amount) = rd
                .rec
                .get("RaiseCost")
                .and_then(|s| s.strip_prefix("ExileFromGrave<"))
                .and_then(|s| s.strip_suffix("/Card/other cards>"))
            && let Ok(others @ 1..) = amount.parse::<u32>()
            && amount == others.to_string()
            && rd.get("EffectZone") == Some("Battlefield")
            && rd.get("MayPlayLimit") == Some("1")
        {
            rd.get("RaiseCost");
            return Some(vec![rule(PlayerRule::ZoneSpell(
                card_model::ZoneSpell::GraveyardCreatureForExile { others },
            ))]);
        }
        // CR 118.8, 601.3. The ability may be granted.
        if rd.rec.get("RaiseCost") == Some("Sac<1/Land>")
            && may_play == Some("True")
            && may_look.is_none()
            && self.permanent()
            && !self.in_effect
            && self.granting <= 1
            && *only_if == Some(Condition::YourTurn)
            && alts == ["Permanent.nonLand+YouOwn"]
            && affected_zone == Some("Graveyard")
            && rd.get("EffectZone") == Some("Battlefield")
            && rd.get("MayPlayLimit") == Some("1")
        {
            rd.get("RaiseCost");
            return Some(vec![rule(PlayerRule::ZoneSpell(
                card_model::ZoneSpell::GraveyardForLand,
            ))]);
        }
        // CR 601.3a. The spell restriction checks the spell as
        // proposed. A separate land permission has no minimum.
        if !self.in_effect
            && self.granting == 0
            && self.permanent()
            && affected_zone == Some("Library")
            && may_play == Some("True")
            && may_look.is_none()
            && only_if.is_none()
            && matches!(rd.rec.get("EffectZone"), None | Some("Battlefield"))
            && matches!(
                alts,
                ["Land.TopLibrary+YouCtrl", "Card.TopLibrary+nonLand+YouCtrl"]
                    | ["Card.TopLibrary+nonLand+YouCtrl"]
            )
            && let Some(n) = rd
                .rec
                .get("ValidAfterStack")
                .and_then(|s| s.strip_prefix("Spell.cmcGE"))
            && let Ok(min_mana_value @ 1..) = n.parse::<u32>()
            && n == min_mana_value.to_string()
        {
            rd.get("ValidAfterStack");
            rd.get("EffectZone");
            let mut out = Vec::new();
            if alts.len() == 2 {
                out.push(rule(PlayerRule::PlayFrom {
                    zone: PlayZone::LibraryTop,
                    cards: vec![Selector {
                        types: vec![CardType::Land],
                        ..Selector::default()
                    }],
                }));
            }
            out.push(rule(PlayerRule::ZoneSpell(
                card_model::ZoneSpell::TopManaValueMinimum { min_mana_value },
            )));
            return Some(out);
        }
        // CR 601.3b,e. Keep this timing exception on this casting
        // route, separately from other permissions for the top card.
        if !self.in_effect
            && self.granting == 0
            && self.permanent()
            && only_if.is_none()
            && may_play == Some("True")
            && may_look.is_none()
            && affected_zone == Some("Library")
            && alts == ["Card.TopLibrary+YouCtrl+nonLand+nonCreature"]
            && rd.rec.get("MayPlayWithFlash") == Some("True")
            && self.oracle_says("you may cast noncreature spells from the top of your library")
            && self
                .oracle_says("if you cast a spell this way, you may cast it as though it had flash")
        {
            rd.get("MayPlayWithFlash");
            return Some(vec![rule(PlayerRule::ZoneSpell(
                card_model::ZoneSpell::TopNoncreatureAsFlash,
            ))]);
        }
        // CR 205.3m, 601.3e. Compare the subtype of each proposed
        // spell, leaving any separate land permission unrestricted
        // by that subtype. Neither branch adds a land play.
        if affected_zone == Some("Graveyard")
            && may_play == Some("True")
            && may_look.is_none()
            && only_if.is_none()
            && !self.in_effect
            && self.granting == 0
            && self.permanent()
            && matches!(rd.rec.get("EffectZone"), None | Some("Battlefield"))
            && rd.rec.get("MayPlayLimit").is_none()
            && let Some(name) = rd
                .rec
                .get("ValidAfterStack")
                .and_then(|v| v.strip_prefix("Spell."))
            && let Some(kind) = card_model::CreatureType::named(name)
            && let [text] | ["Land.YouOwn", text] = alts
            && matches!(text.split_once('.'), Some((subtype, "YouCtrl" | "YouOwn")) if subtype == name)
        {
            rd.get("ValidAfterStack");
            rd.get("EffectZone");
            let mut out = Vec::new();
            if alts.len() == 2 {
                out.push(rule(PlayerRule::PlayFrom {
                    zone: PlayZone::Graveyard,
                    cards: vec![Selector {
                        types: vec![CardType::Land],
                        ..Selector::default()
                    }],
                }));
            }
            out.push(rule(PlayerRule::ZoneSpell(
                card_model::ZoneSpell::GraveyardSubtype(kind),
            )));
            return Some(out);
        }
        // D-2716. The two scripts describe independent uses. A
        // selected land face spends only the land play allowance.
        const LAND: &str = "Land.ThisTurnEnteredFrom_Library";
        const SPELL: &str = "Card.nonLand+ThisTurnEnteredFrom_Library";
        if matches!(alts, [LAND] | [SPELL]) && affected_zone == Some("Graveyard") {
            let exact = |affected, label, value| {
                let mut matches = self
                    .face
                    .statics
                    .iter()
                    .filter(|s| s.get("Affected") == Some(affected));
                matches.next().is_some_and(|s| {
                    require_fields(
                        s,
                        &[
                            ("Mode", "Continuous"),
                            ("Affected", affected),
                            ("Condition", "PlayerTurn"),
                            ("MayPlay", "True"),
                            ("MayPlayLimit", "1"),
                            ("EffectZone", "Battlefield"),
                            ("AffectedZone", "Graveyard"),
                            (label, value),
                        ],
                    )
                    .is_some()
                }) && matches.next().is_none()
            };
            let land = alts == [LAND];
            if !self.in_effect
                && self.granting == 0
                && self.permanent()
                && only_if == &Some(Condition::YourTurn)
                && may_play == Some("True")
                && may_look.is_none()
                && exact(LAND, "MayPlayText", "Land")
                && exact(SPELL, "Secondary", "True")
            {
                rd.get("MayPlayLimit");
                rd.get("EffectZone");
                rd.get(if land { "MayPlayText" } else { "Secondary" });
                return Some(vec![rule(PlayerRule::ZoneSpell(
                    card_model::ZoneSpell::AnyGraveyardFromLibrary { land },
                ))]);
            }
            self.block("static:expected separate land and spell uses across graveyards");
            return None;
        }
        // D-518. The permission grants the cast, not a price.
        if rd.rec.get("MayPlayLimit") == Some("1")
            && rd.rec.get("MayPlayText").is_none()
            && may_play == Some("True")
            && may_look.is_none()
            && self.permanent()
            && !self.in_effect
            && self.granting == 0
            && matches!(rd.rec.get("EffectZone"), None | Some("Battlefield"))
        {
            use card_model::ZoneSpell::*;
            let scope = match (affected_zone, alts) {
                (Some("Library"), [text])
                    if let Some(max_power) = text
                        .strip_prefix("Card.Creature+nonLand+powerLE")
                        .and_then(|s| s.strip_suffix("+TopLibrary+YouCtrl"))
                        .and_then(|s| s.parse().ok()) =>
                {
                    Some(TopCreature { max_power })
                }
                (
                    Some("Library"),
                    [
                        "Card.Instant+TopLibrary+YouCtrl+nonLand",
                        "Card.Sorcery+TopLibrary+YouCtrl+nonLand",
                    ],
                ) => Some(TopInstantOrSorcery),
                (Some("Library"), ["Artifact.nonLand+YouCtrl+TopLibrary"]) => Some(TopArtifact),
                (
                    Some("Graveyard"),
                    ["Instant.YouCtrl", "Sorcery.YouCtrl"] | ["Sorcery.YouCtrl", "Instant.YouCtrl"],
                ) if *only_if == Some(Condition::YourTurn)
                    && rd.rec.get("ReplaceGraveyard") == Some("Exile") =>
                {
                    rd.get("ReplaceGraveyard");
                    let exile = self.granted.len() as u16;
                    self.granted.push(AbilityDef::Replacement {
                        replaces: Replaces::RememberedSpellToGraveyard,
                        with: ReplaceWith::Exile,
                    });
                    Some(GraveyardInstantOrSorcery { exile })
                }
                // D-1222. Require the same ceiling on the proposed
                // spell, including its selected face and announced X.
                (Some("Graveyard"), [text])
                    if let Some(limit) = text.strip_prefix("Permanent.nonLand+YouOwn+cmcLE")
                        && let Ok(max_mana_value) = limit.parse::<u32>()
                        && limit == max_mana_value.to_string()
                        && rd
                            .rec
                            .get("ValidAfterStack")
                            .and_then(|s| s.strip_prefix("Spell.cmcLE"))
                            == Some(limit) =>
                {
                    rd.get("ValidAfterStack");
                    Some(GraveyardPermanentSpell { max_mana_value })
                }
                (
                    Some("Graveyard"),
                    ["Creature.YouOwn+nonLand+ThisTurnEntered+!ThisTurnEnteredFrom_Battlefield"],
                ) => Some(GraveyardCreatureFromOutsideBattlefield),
                (
                    Some("Graveyard"),
                    [
                        "Land.YouOwn+ThisTurnEnteredFrom_Library",
                        "Permanent.YouOwn+ThisTurnEnteredFrom_Library",
                    ],
                ) => Some(GraveyardPermanentFromLibrary),
                (Some("Graveyard"), ["Card.nonLand+milledThisTurn+YouOwn"]) => {
                    Some(GraveyardMilled)
                }
                (Some("Graveyard"), ["Aura.YouOwn", "Equipment.YouOwn"]) => {
                    Some(GraveyardAuraOrEquipment)
                }
                (Some("Graveyard"), [text])
                    if let Some(kind) = text
                        .strip_prefix("Creature.")
                        .and_then(|t| t.strip_suffix("+YouOwn"))
                        .and_then(card_model::CreatureType::named) =>
                {
                    Some(GraveyardCreature(kind))
                }
                _ => None,
            };
            if let Some(scope) = scope
                && *only_if == scope.your_turn().then_some(Condition::YourTurn)
            {
                rd.get("MayPlayLimit");
                rd.get("EffectZone");
                return Some(vec![rule(PlayerRule::ZoneSpell(scope))]);
            }
        }
        // CR 110.4, 305.2, 601.3. Keep the permissions separate:
        // a player can select which one they use for a card
        // with multiple permanent types.
        if let Some(label) = rd.get("MayPlayText") {
            if may_play == Some("True")
                && may_look.is_none()
                && !self.in_effect
                && self.granting == 0
                && self.permanent()
                && only_if == &Some(Condition::YourTurn)
                && rd.get("MayPlayLimit") == Some("1")
                && rd.get("EffectZone") == Some("Battlefield")
                && affected_zone == Some("Graveyard")
                && let Some(kind) = card_type(label)
                && !matches!(
                    kind,
                    CardType::Instant | CardType::Sorcery | CardType::Kindred
                )
                && let [filter] = alts
                && *filter
                    == format!(
                        "{label}.YouOwn{}",
                        if kind == CardType::Land {
                            ""
                        } else {
                            "+nonLand"
                        }
                    )
            {
                return Some(vec![rule(PlayerRule::GraveyardPlay(kind))]);
            }
            self.block("static:limited graveyard play");
            return None;
        }
        // CR 118.9, 601.3. These are permissions to use one specific
        // alternative price. Never also grant an ordinary cast.
        if let Some(value) = rd.get("MayPlayWithoutManaCost") {
            if value != "True"
                || may_play != Some("True")
                || may_look.is_some()
                || only_if.is_some()
                || rd.get("EffectZone").is_some()
            {
                self.block("static:free play permission");
                return None;
            }
            let from = match (affected_zone, alts) {
                (Some("Hand,Graveyard,Library,Exile,Command"), [name])
                    if !self.in_effect
                        && self.granting == 0
                        && self.permanent()
                        && rd.get("MayPlayDontGrantZonePermissions") == Some("True")
                        && let Some(kind) = card_model::CreatureType::named(name) =>
                {
                    card_model::FreeCast::Subtype(kind)
                }
                (Some("Hand"), ["Card.nonLand+YouOwn" | "Card.YouOwn+nonLand"])
                    if !self.in_effect && self.granting == 0 && self.permanent() =>
                {
                    card_model::FreeCast::Hand
                }
                (
                    Some("Exile"),
                    [
                        which @ ("Card.IsRemembered"
                        | "Card.IsRemembered+nonLand"
                        | "Card.nonLand+IsRemembered"),
                    ],
                ) if self.in_effect => card_model::FreeCast::Exile {
                    lands: *which == "Card.IsRemembered",
                },
                (
                    Some("Exile"),
                    ["Card.Instant+IsRemembered", "Card.Sorcery+IsRemembered"]
                    | ["Card.Sorcery+IsRemembered", "Card.Instant+IsRemembered"],
                ) if self.in_effect => card_model::FreeCast::ExileInstantSorcery,
                (Some("Exile"), [filter])
                    if self.in_effect
                        && let Some(name) = filter.strip_suffix(".IsRemembered")
                        && let Some(kind) = card_model::ArtifactType::named(name)
                        && rd
                            .get("ValidAfterStack")
                            .and_then(|s| s.strip_prefix("Spell."))
                            == Some(name) =>
                {
                    card_model::FreeCast::ExileArtifactSubtype(kind)
                }
                _ => {
                    self.block("static:free play zone or filter");
                    return None;
                }
            };
            return Some(vec![AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::WithoutManaCost(from),
                cost: Cost::default(),
                own_mana: false,
                only_if: None,
            })]);
        }
        for z in affected_zone
            .unwrap_or("Battlefield")
            .split(',')
            .map(str::trim)
        {
            zones.push(match z {
                "Graveyard" => PlayZone::Graveyard,
                "Library" => PlayZone::LibraryTop,
                "Exile" => PlayZone::Exile,
                other => {
                    self.block(format!("static:MayPlay from {other}"));
                    return None;
                }
            });
        }
        let effect_zone = rd.get("EffectZone");
        let mut out = Vec::new();
        // "You may cast this card from your graveyard": the card's own ability, working
        // from the zones it may be cast from (Forge: `EffectZone$` = `AffectedZone$`).
        if alts == ["Card.Self"] {
            if may_look.is_some() {
                self.block("static:MayLookAt Self");
                return None;
            }
            let same = effect_zone.is_some_and(|e| {
                let mut a: Vec<&str> = e.split(',').map(str::trim).collect();
                let mut b: Vec<&str> = affected_zone
                    .unwrap_or("")
                    .split(',')
                    .map(str::trim)
                    .collect();
                a.sort_unstable();
                b.sort_unstable();
                a == b
            });
            if !same {
                self.block("static:MayPlay Self from another zone");
                return None;
            }
            if self.face.types.iter().any(|t| t == "Land") {
                self.block("static:MayPlay Self land");
                return None;
            }
            if zones.contains(&PlayZone::LibraryTop) {
                self.block("static:MayPlay Self from library");
                return None;
            }
            if rd.rec.get("ValidSA") == Some("Spell.Warp")
                && may_play == Some("True")
                && only_if.is_none()
                && zones == [PlayZone::Graveyard]
                && !self.in_effect
                && self.granting == 0
            {
                rd.get("ValidSA");
                return Some(vec![AbilityDef::GraveyardWarp]);
            }
            if let Some(price) = rd.get("RaiseCost") {
                // D-1026. This is an additional cost of using this
                // permission alone. Never also grant an unpriced cast.
                let cost = self.cost(price)?;
                if only_if.is_some()
                    || zones != [PlayZone::Graveyard]
                    || self.in_effect
                    || self.granting != 0
                    || may_play != Some("True")
                {
                    self.block("static:unsupported graveyard casting cost");
                    return None;
                }
                if cost.life > 0
                    && cost.life <= i32::MAX as u32
                    && cost == Cost::life_and_discard(cost.life)
                {
                    return Some(vec![AbilityDef::GraveyardLifeDiscard { life: cost.life }]);
                }
                if cost.remove_any.is_some()
                    && cost
                        == (Cost {
                            remove_any: cost.remove_any.clone(),
                            ..Default::default()
                        })
                {
                    return Some(vec![AbilityDef::GraveyardCounterCost(*cost.remove_any?)]);
                }
                self.block("static:unsupported graveyard casting cost");
                return None;
            }
            out.push(rule(PlayerRule::PlayThisFrom(zones)));
            return Some(out);
        }
        // D-878. A generated effect can explicitly name the command
        // zone it functions in. It does not put a permanent there.
        let command = self.in_effect
            && effect_zone == Some("Command")
            && alts == ["Card.IsRemembered"]
            && only_if.is_none()
            && may_look.is_none()
            && may_play == Some("True")
            && matches!(affected_zone, Some("Graveyard,Exile" | "Exile"));
        if !command && effect_zone.is_some_and(|z| z != "Battlefield") {
            self.block("static:MayPlay EffectZone");
            return None;
        }
        let mut sels = Vec::new();
        let mut remembered_sels: Vec<Selector> = Vec::new();
        for alt in alts {
            let (head, props) = alt.split_once('.').unwrap_or((alt, ""));
            let mut kept: Vec<&str> = Vec::new();
            let (mut top, mut yours, mut remembered) = (false, false, false);
            for p in props.split('+').map(str::trim).filter(|p| !p.is_empty()) {
                match p {
                    "TopLibrary" => top = true,
                    // A card in a library or graveyard is controlled by its owner.
                    "YouCtrl" | "YouOwn" => yours = true,
                    // "You may play that card this turn": cards an effect remembers.
                    "IsRemembered" if self.in_effect => remembered = true,
                    "IsRemembered" => {
                        self.block("static:MayPlay remembered cards");
                        return None;
                    }
                    other => kept.push(other),
                }
            }
            // D-103: "you may play those cards" — the lasting effect's own cards, whoever
            // owns them.
            if remembered {
                if yours || top {
                    self.block("static:MayPlay remembered cards of yours");
                    return None;
                }
                let text = if kept.is_empty() {
                    head.to_string()
                } else {
                    format!("{head}.{}", kept.join("+"))
                };
                let mut s = self.card_selector(&text)?;
                if s.controller != Who::Any || s.owner != Who::Any || s.other {
                    self.block("static:MayPlay remembered filter");
                    return None;
                }
                // As below: a kind of card that isn't a land is cast, never played.
                let land_kind = matches!(head, "Card" | "Permanent")
                    || s.types.contains(&CardType::Land)
                    || s.all_types.contains(&CardType::Land);
                if !land_kind && !s.not_types.contains(&CardType::Land) {
                    s.not_types.push(CardType::Land);
                }
                remembered_sels.push(s);
                continue;
            }
            if !yours {
                self.block("static:MayPlay from every player's zone");
                return None;
            }
            if top != (zones == [PlayZone::LibraryTop]) {
                self.block("static:MayPlay library card not on top");
                return None;
            }
            let text = if kept.is_empty() {
                head.to_string()
            } else {
                format!("{head}.{}", kept.join("+"))
            };
            let mut s = self.card_selector(&text)?;
            if s != owned(s.clone()) || s.controller != Who::Any || s.other {
                self.block("static:MayPlay filter");
                return None;
            }
            // "Cast creature spells from the top of your library": a kind of card that
            // isn't a land is cast, never played as a land — not even a land that is also
            // that kind (a land creature). Only "cards" (`Card`), "permanent cards"
            // (`Permanent`) and lands by type (CR 205.3i) take in lands, as Oracle's "play
            // lands and cast spells" does.
            let land_kind = matches!(head, "Card" | "Permanent")
                || s.types.contains(&CardType::Land)
                || s.all_types.contains(&CardType::Land)
                || (s.types.is_empty()
                    && s.subtypes
                        .iter()
                        .any(|t| card_model::LAND_TYPES.contains(&t.as_str())));
            // D-720. Forge uses Card plus a keyword for both
            // play and cast permissions. Casting excludes lands.
            let cast_keywords = head == "Card"
                && !s.keywords.is_empty()
                && self.oracle_says("you may cast spells with");
            if (!land_kind || cast_keywords) && !s.not_types.contains(&CardType::Land) {
                s.not_types.push(CardType::Land);
            }
            sels.push(s);
        }
        if !remembered_sels.is_empty() {
            if !sels.is_empty() || may_look.is_some() {
                self.block("static:MayPlay remembered and other cards");
                return None;
            }
            // (Any card: no filter.)
            if remembered_sels.iter().all(|s| *s == Selector::default()) {
                remembered_sels.clear();
            }
            let any_type = match rd.get("MayPlayIgnoreType") {
                None => false,
                Some("True")
                    if zones == [PlayZone::Exile]
                        && may_play == Some("True")
                        && Selector::all_spells(&remembered_sels)
                        && only_if.is_none() =>
                {
                    true
                }
                _ => {
                    self.block(
                        "static:MayPlayIgnoreType requires permission for every exiled spell",
                    );
                    return None;
                }
            };
            let any_color = match rd.get("MayPlayIgnoreColor") {
                None => false,
                Some("True")
                    if !any_type
                        && self.oracle_says("as though it were mana of any color")
                        && zones == [PlayZone::Exile]
                        && may_play == Some("True")
                        && only_if.is_none()
                        && Selector::all_spells(&remembered_sels) =>
                {
                    true
                }
                _ => {
                    self.block(
                        "static:MayPlayIgnoreColor requires an exile play or cast permission",
                    );
                    return None;
                }
            };
            let or_exile = command && zones == [PlayZone::Graveyard, PlayZone::Exile];
            if or_exile {
                zones.truncate(1);
            }
            for zone in zones {
                out.push(rule(PlayerRule::PlayThose {
                    zone,
                    or_exile,
                    cards: remembered_sels.clone(),
                    any_type,
                    any_color,
                    colorless_as_color: false,
                }));
            }
            return Some(out);
        }
        // CR 401.5: the top card of the library, revealed or looked at.
        if let Some(look) = may_look {
            let all = sels.iter().all(|s| *s == Selector::default());
            if zones != [PlayZone::LibraryTop] || !all {
                self.block("static:MayLookAt shape");
                return None;
            }
            match (look, may_play) {
                ("Player", _) => out.push(rule(PlayerRule::TopCardRevealed)),
                ("You", _) | ("True", Some(_)) => out.push(rule(PlayerRule::LookAtTopCard)),
                (other, _) => {
                    self.block(format!("static:MayLookAt {other}"));
                    return None;
                }
            }
        }
        // D-322. One permission. Only lands use normal play
        // permissions. A spell requires this specific alternative cost.
        if rd.rec.get("MayPlayAltManaCost") == Some("PayLife<ConvertedManaCost>") {
            rd.get("MayPlayAltManaCost");
            let paired = self.in_effect && self.granting == 1 && may_look == Some("You");
            let printed =
                !self.in_effect && self.granting == 0 && self.permanent() && may_look.is_none();
            if may_play != Some("True")
                || zones != [PlayZone::LibraryTop]
                || sels != [Selector::default()]
                || only_if.is_some()
                || !(paired || printed)
            {
                self.block("static:top card life permission");
                return None;
            }
            out.push(AbilityDef::AlternativeCost(card_model::AltCost {
                kind: card_model::AltKind::LibraryTopLife,
                cost: Cost::default(),
                own_mana: false,
                only_if: None,
            }));
            return Some(out);
        }
        if may_play.is_some() {
            for zone in zones {
                out.push(rule(PlayerRule::PlayFrom {
                    zone,
                    cards: sels.clone(),
                }));
            }
        }
        Some(out)
    }
}

//! Tap, untap and change the status of permanents or cards.

use super::super::{Chain, Rd, Tx, keyword_blocker, keywords, require_fields};
use card_model::{
    AbilityDef, ActivationZone, Affected, Amount, CardType, ChoiceOf, ContinuousEffect, Effect,
    ObjRef, PlayerRef, Selector, TargetFilter,
};

impl<'a> Tx<'a> {
    pub(super) fn untap_chosen(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let must = match (rd.get("UntapUpTo"), rd.get("UntapExactly")) {
            (Some("True"), None) => false,
            (None, Some("True")) => true,
            _ => {
                self.block("param:Untap.invalid bounds");
                return None;
            }
        };
        if !matches!(rd.get("Defined"), None | Some("You")) {
            self.block("param:Untap.UntapUpTo by another player");
            return None;
        }
        let what = match rd.get("UntapType") {
            Some(f) => self.selector(f),
            None => {
                self.block("param:Untap.UntapUpTo without UntapType");
                None
            }
        };
        let count = rd.get("Amount").and_then(|n| self.amount(n, chain));
        Some(Effect::UntapChosen {
            what: what?,
            must,
            count: count?,
        })
    }

    pub(super) fn choose_tap_or_untap(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        if !matches!(rd.get("Tapper"), None | Some("You")) {
            self.block("TapOrUntap:another player");
            return None;
        }
        let what = if rd.rec.get("TargetUnique").is_some() {
            let prior = matches!(chain.effects.as_slice(), [Effect::May(e)] if matches!(**e, Effect::TapOrUntap { what: ObjRef::Target(0) }));
            self.distinct_tap_target(rd, chain, prior)?
        } else {
            self.permanent_ref(rd, chain, triggered)?
        };
        let change = Effect::TapOrUntap { what };
        Some(match rd.get("Toggle") {
            None => Effect::May(Box::new(change)),
            Some("True") => change,
            Some(_) => {
                self.block("TapOrUntap:Toggle");
                return None;
            }
        })
    }

    pub(super) fn remove_keywords(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let what = self.permanent_ref(rd, chain, triggered)?;
        let until_end_of_turn = match rd.get("Duration") {
            None | Some("EndOfTurn" | "EOT") => true,
            Some("Permanent") => false,
            Some(other) => {
                self.block(format!("Debuff:duration {other}"));
                return None;
            }
        };
        let loss = match (rd.get("Keywords"), rd.get("AllSuffixKeywords")) {
            (Some(list), None) => {
                let mut lose = Vec::new();
                for k in list.split('&').map(str::trim) {
                    let Some(ks) = keywords(k) else {
                        self.block(keyword_blocker(k));
                        return None;
                    };
                    lose.extend(ks);
                }
                ContinuousEffect::LoseKeywords(lose)
            }
            (None, Some("walk")) => ContinuousEffect::LoseLandwalk,
            _ => {
                self.block("Debuff:keywords");
                return None;
            }
        };
        Some(Effect::Apply {
            what,
            effects: vec![loss],
            until_end_of_turn,
        })
    }

    pub(super) fn tap_or_untap(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        api: &str,
        triggered: bool,
    ) -> Option<Effect> {
        // `ETB$`: "enters tapped/untapped", which is a replacement, not this effect.
        if rd.rec.get("ETB").is_some() {
            self.block(format!("{api}:ETB"));
            return None;
        }
        let what = if api == "Untap" && rd.rec.get("TargetUnique").is_some() {
            let prior = matches!(
                chain.effects.as_slice(),
                [Effect::Tap {
                    what: ObjRef::Target(0)
                }]
            );
            self.distinct_tap_target(rd, chain, prior)?
        } else {
            match self.target(rd, chain, false) {
                Some(slot) => ObjRef::Target(slot),
                None => self.group_or_object(rd, chain, triggered)?,
            }
        };
        Some(match api {
            "Tap" => Effect::Tap { what },
            _ => Effect::Untap { what },
        })
    }

    pub(super) fn unattach_source(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let what = match rd.get("Defined") {
            Some("Self") if self.face.types.iter().any(|t| t == "Equipment") => ObjRef::This,
            Some("Enchanted") if self.face.keywords.iter().any(|k| k == "Enchant:Equipment") => {
                ObjRef::Host
            }
            _ => {
                self.block("Unattach:expected this Equipment or enchanted Equipment");
                return None;
            }
        };
        Some(Effect::Unattach { what })
    }

    pub(super) fn turn_face_down(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let group = triggered
            && self.trig.entered
            && rd.rec.get("Defined").is_none()
            && rd.rec.get("SubAbility").is_none()
            && rd.rec.get("ValidTgts") == Some("Creature.tapped+!token")
            && rd.rec.get("TargetMin") == Some("0")
            && rd
                .rec
                .get("TargetMax")
                .and_then(|n| self.face.svars.get(n))
                .is_some_and(|v| v == "Count$Valid Creature.tapped+!token")
            && rd.get("FaceDownSetType") == Some("Horror & Creature")
            && rd.get("FaceDownPower") == Some("2")
            && rd.get("FaceDownToughness") == Some("2");
        if !group
            && !matches!(
                (rd.rec.get("ValidTgts"), rd.rec.get("Defined")),
                (Some("Creature"), None) | (None, Some("Self"))
            )
        {
            self.block("SetState:unsupported object to turn face down");
            return None;
        }
        Some(Effect::TurnFaceDown {
            what: self.permanent_ref(rd, chain, triggered)?,
            how: if group {
                card_model::FaceDown::Horror
            } else {
                self.face_down_values(rd)?
            },
        })
    }

    pub(super) fn choose_group_orientation(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        api: &str,
    ) -> Option<Effect> {
        use card_model::TapAction;
        if !matches!(chain.effects.as_slice(),
        [Effect::Choose(ChoiceOf::CardType(types))]
            if types.options().all(|t| !matches!(t, CardType::Instant | CardType::Sorcery)))
            || !chain.targets.is_empty()
            || !matches!(rd.rec.get("ValidTgts"), Some("Player" | "Opponent"))
            || rd.rec.get("ValidCards") != Some("Card.ChosenType")
            || ["TargetMin", "TargetMax", "SubAbility"]
                .iter()
                .any(|key| rd.rec.get(key).is_some())
        {
            self.block("TapOrUntapAll:expected a chosen card type and one player");
            return None;
        }
        rd.get("ValidMessage");
        let player = self.target(rd, chain, false)?;
        let what = self.valid_cards(rd, api)?;
        Some(Effect::ChooseOne {
            who: PlayerRef::You,
            options: [TapAction::Tap, TapAction::Untap]
                .into_iter()
                .map(|action| Effect::TapControlled {
                    player,
                    what: Selector {
                        tapped: Some(action == TapAction::Untap),
                        ..what.clone()
                    },
                    action,
                })
                .collect(),
        })
    }

    pub(super) fn tap_player_group(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        api: &str,
    ) -> Option<Effect> {
        if !matches!(rd.rec.get("ValidTgts"), Some("Player" | "Opponent"))
            || !matches!(
                rd.rec.get("ValidCards"),
                Some("Creature" | "Land" | "Land.Basic" | "Permanent.nonLand")
            )
            || ["TargetMin", "TargetMax", "Defined"]
                .iter()
                .any(|k| rd.rec.get(k).is_some())
        {
            self.block("tap:expected one player and a permanent filter");
            return None;
        }
        let action = match (api, rd.get("ControllerUntaps")) {
            ("TapAll", None) => card_model::TapAction::Tap,
            ("UntapAll", None) => card_model::TapAction::Untap,
            ("UntapAll", Some("True")) => card_model::TapAction::ControllerUntaps,
            _ => {
                self.block("tap:unsupported controller action");
                return None;
            }
        };
        Some(Effect::TapControlled {
            player: self.target(rd, chain, false)?,
            what: self.valid_cards(rd, api)?,
            action,
        })
    }

    pub(super) fn untap_and_note(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        kind: &str,
    ) -> Option<Effect> {
        // CR 608.2c, 611.2c. Untap the same set just modified,
        // even if the change affected which objects match.
        let selector = self.selector(kind)?;
        if self.memory
            || chain.noted_at.is_some()
            || rd.rec.get("SubAbility").is_some()
            || !matches!(
                chain.targets.as_slice(),
                [TargetFilter::Player | TargetFilter::Opponent]
            )
            || !chain.groups.is_empty()
            || !matches!(chain.effects.as_slice(),
            [Effect::ApplyControlled { target: 0, affected, .. }] if *affected == selector)
        {
            self.block("UntapAll:expected a matching controlled modifier");
            return None;
        }
        rd.get("ValidCards");
        let previous = chain.effects.pop()?;
        chain.effects.push(Effect::Note(Box::new(previous)));
        Some(Effect::Untap {
            what: ObjRef::Noted,
        })
    }

    pub(super) fn untap_group(
        &mut self,
        rd: &Rd<'a>,
        api: &str,
        triggered: bool,
    ) -> Option<Effect> {
        let filter = rd.rec.get("ValidCards").unwrap_or_default();
        Some(
            if !filter.contains(',')
                && let Some(f) = filter
                    .strip_suffix(".attackedThisTurn")
                    .or_else(|| filter.strip_suffix("+attackedThisTurn"))
            {
                rd.get("ValidCards");
                Effect::UntapDeclared(self.selector(f)?)
            } else if let Some(f) = filter.strip_prefix("Card.Self,")
                && triggered
                && self.trig.it_is_this
                && self.trig.it.contains(&"TriggeredAttacker")
            {
                rd.get("ValidCards");
                Effect::UntapIncludingSource(self.selector(f)?)
            } else {
                Effect::UntapAll(self.valid_cards(rd, api)?)
            },
        )
    }

    pub(super) fn plot_noted(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        rd.get("Attributes");
        if !self.memory
            || self.in_effect
            || self.in_delayed
            || !chain.changed_to_exile
            || !matches!(chain.effects.as_slice(), [Effect::Note(_)])
            || rd.get("Defined") != Some("Remembered")
            || !rd
                .rec
                .get("SubAbility")
                .and_then(|n| self.sub(n))
                .is_some_and(|clear| {
                    require_fields(clear, &[("DB", "Cleanup"), ("ClearRemembered", "True")])
                        .is_some()
                })
        {
            self.block("AlterAttribute:plot requires the immediately exiled card");
            return None;
        }
        Some(Effect::PlotNoted)
    }

    pub(super) fn suspect_object(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        rd.get("Attributes");
        let what = match (rec.get("ValidTgts"), rec.get("Defined")) {
            (
                Some(
                    "Creature" | "Creature.YouCtrl" | "Creature.OppCtrl" | "Creature.YouCtrl+Other",
                ),
                defined @ (None | Some("Targeted")),
            ) if rec.get("TargetMax").unwrap_or("1") == "1"
                && rec.get("TgtZone").is_none()
                && (defined.is_none() || chain.targets.is_empty()) =>
            {
                rd.get("Defined");
                ObjRef::Target(self.target_slots(rd, chain, false)?)
            }
            (None, Some("Self"))
                if self.face.types.iter().any(|t| t == "Creature")
                    && self.from_zone == ActivationZone::Battlefield =>
            {
                rd.get("Defined");
                ObjRef::This
            }
            (None, Some("Enchanted")) if self.enchant == Some("Creature") => {
                self.object(rd, chain, triggered)?
            }
            // CR 701.60. The remembered group contains the result
            // of this token creation, including replacement tokens.
            (None, Some("Remembered"))
                if self.memory
                    && !self.in_delayed
                    && chain.noted_at == Some("Battlefield")
                    && matches!(chain.effects.as_slice(),[Effect::Note(first)] if matches!(
                        **first,Effect::CreateToken{count:Amount::Fixed(1),who:PlayerRef::You,..}
                    )) =>
            {
                self.object(rd, chain, triggered)?
            }
            _ => {
                self.block("AlterAttribute:expected a creature to suspect");
                return None;
            }
        };
        let cant_block = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::CombatRule {
            affected: Affected::This,
            rule: card_model::CombatRule::CantBlock,
        });
        Some(Effect::Suspect { cant_block, what })
    }

    pub(super) fn prepare_object(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let prepared = match rd.get("Activate") {
            None | Some("True") => true,
            Some("False") => false,
            _ => {
                self.block("AlterAttribute:Activate");
                return None;
            }
        };
        let what = match (rec.get("ValidTgts"), rec.get("Defined")) {
            (Some(_), None) => {
                let i = self.target(rd, chain, false)?;
                if !chain.targets[i as usize].allows_permanents()
                    || chain.targets[i as usize].allows_players()
                {
                    self.block("AlterAttribute:target");
                    return None;
                }
                ObjRef::Target(i)
            }
            (None, Some("Enchanted")) if self.enchant.is_some() => {
                self.object(rd, chain, triggered)?
            }
            (None, Some("EffectSource")) if self.in_effect && self.in_trigger => {
                rd.get("Defined");
                ObjRef::This
            }
            (None, None | Some("Self")) if !self.in_effect => {
                rd.get("Defined");
                ObjRef::This
            }
            _ => {
                self.block("AlterAttribute:other recipient");
                return None;
            }
        };
        Some(Effect::Prepare { what, prepared })
    }

    pub(super) fn change_door(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let allow_lock = match rd.get("Mode") {
            Some("Unlock") => false,
            Some("LockOrUnlock") => true,
            _ => {
                self.block("UnlockDoor:mode");
                return None;
            }
        };
        let slot = self.target(rd, chain, false)?;
        Some(Effect::ChangeDoor {
            room: Some(ObjRef::Target(slot)),
            allow_lock,
        })
    }
}

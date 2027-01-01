//! Face-down forms, ward, modal costs and built-in abilities.

use super::super::{
    Tx, bushido, mana_cost, modal_price_keyword, positive_keyword_number, reinforce, shape,
};
use super::PrintedFace;
use card_model::{
    AbilityDef, ActivationZone, Affected, Amount, Body, CardDest, CardType, CardZone, Condition,
    ContinuousEffect, Cost, CostChoice, Effect, HandShown, Keyword, ManaCost, Mode, ObjFilter,
    ObjRef, Picker, PlayerRef, Selector, Supertype, Timing, Trigger, Who,
};

impl PrintedFace {
    pub(super) fn ability_keyword<'a>(&mut self, tx: &mut Tx<'a>, k: &'a str) -> bool {
        let face = tx.face;
        if let Some((what @ ("Morph" | "Megamorph" | "Disguise"), rest)) = k.split_once(':') {
            use card_model::TurnUpKind;
            let kind = match what {
                "Morph" => TurnUpKind::Morph,
                "Megamorph" => TurnUpKind::Megamorph,
                _ => TurnUpKind::Disguise,
            };
            if kind == TurnUpKind::Morph && rest.starts_with("Sac<") {
                // Some morph costs spell the land subtype directly in
                // place of a card type (CR 205.3i).
                let cost = if let Some((n, land)) = rest
                    .strip_prefix("Sac<")
                    .and_then(|s| s.strip_suffix('>'))
                    .and_then(|s| s.split_once('/'))
                    && card_model::LAND_TYPES.contains(&land)
                    && let Some(count) = positive_keyword_number(n)
                {
                    Some(Cost {
                        sacrifice: Some(CostChoice {
                            count,
                            what: vec![Selector {
                                subtypes: vec![land.to_string()],
                                ..Default::default()
                            }],
                        }),
                        ..Default::default()
                    })
                } else {
                    tx.cost(rest)
                };
                if let Some(cost) = cost {
                    self.abilities
                        .push((0, AbilityDef::MorphSacrifice(Box::new(cost))));
                }
                return true;
            }
            match mana_cost(rest) {
                Ok(Some(cost)) if !cost.has_x() && !cost.symbols.is_empty() => {
                    self.abilities.push((0, AbilityDef::TurnUp { kind, cost }));
                }
                _ => tx.block(format!("kw:{what} cost {}", shape(rest))),
            }
            return true;
        }
        if let Some(rest) = k.strip_prefix("Ward:") {
            if matches!(
                rest,
                "PayLife<X/life equal to CARDNAME's power>"
                    | "PayLife<X/life equal to NICKNAME's power>"
            ) && tx.face.types.iter().any(|t| t == "Creature")
                && tx.svar("X") == Some("Count$CardPower")
            {
                self.abilities.push((0, card_model::ward_life_for_power()));
            } else if let Some(ward) = tx.ward(rest) {
                self.abilities.push((0, ward));
            }
            return true;
        }
        if modal_price_keyword(k) {
            if face
                .keywords
                .iter()
                .filter(|k| modal_price_keyword(k))
                .count()
                != 1
                || face
                    .abilities
                    .iter()
                    .filter(|rec| rec.head() == Some(("SP", "Charm")))
                    .count()
                    != 1
            {
                tx.block("kw:priced modes without one price scheme and one modal spell");
            }
            return true;
        }
        // Keywords that are shorthand for an ability the engine has.
        match k {
            // CR 702.92a: "Living weapon" means "When this Equipment enters, create a 0/0
            // black Phyrexian Germ creature token, then attach this Equipment to it."
            // CR 702.163a: "For Mirrodin!" means "When this Equipment enters, create a 2/2
            // red Rebel creature token, then attach this Equipment to it." (Forge's
            // `CardFactoryUtil`: the token scripts below, `RememberTokens$`, `Attach |
            // Defined$ Remembered`.)
            // CR 702.182a. Job select uses the same trigger and
            // attachment instruction with a 1/1 colorless Hero.
            "Living Weapon" | "For Mirrodin" | "Job select" => {
                let token = match k {
                    "Living Weapon" => "b_0_0_phyrexian_germ",
                    "For Mirrodin" => "r_2_2_rebel",
                    _ if self.def.creature_types.iter().any(|ty| ty == "Equipment") => "c_1_1_hero",
                    _ => {
                        tx.block("kw:Job select without Equipment");
                        return true;
                    }
                };
                tx.ordinary_token(token);
                self.abilities.push((
                    0,
                    AbilityDef::Triggered {
                        when: Trigger::Enters(ObjFilter::This),
                        intervening_if: None,
                        body: Body::Effect(Mode {
                            targets: Vec::new(),
                            effect: Effect::Seq(vec![
                                Effect::Note(Box::new(Effect::CreateToken {
                                    token: token.to_string(),
                                    count: Amount::Fixed(1),
                                    who: PlayerRef::You,
                                })),
                                Effect::AttachThis { to: ObjRef::Noted },
                            ]),
                            groups: Vec::new(),
                        }),
                        once_each_turn: false,
                    },
                ));
                return true;
            }
            p if p.starts_with("Poisonous:") => {
                tx.block(format!("kw:Poisonous {}", shape(p)));
                return true;
            }
            k if k.starts_with("Ripple:") => {
                if let Some(n) = k
                    .strip_prefix("Ripple:")
                    .and_then(|s| s.parse::<u32>().ok())
                    && n > 0
                    && !face.types.iter().any(|t| t == "Land")
                {
                    self.abilities.push((0, card_model::ripple(n)));
                } else {
                    tx.block("kw:Ripple needs a positive amount on a spell");
                }
                return true;
            }
            "Cascade" => {
                if face.types.iter().any(|t| t == "Land") {
                    tx.block("kw:Cascade on land");
                } else {
                    self.abilities.push((0, card_model::cascade()));
                }
                return true;
            }
            // CR 702.40a: "When you cast this spell, copy it for each other spell that was
            // cast before it this turn. If the spell has any targets, you may choose new
            // targets for any of the copies."
            "Storm" => {
                self.abilities.push((0, card_model::storm()));
                return true;
            }
            "Demonstrate" => {
                if face.types.iter().any(|t| t == "Land") {
                    tx.block("kw:Demonstrate on land");
                } else {
                    self.abilities.push((0, card_model::demonstrate()));
                }
                return true;
            }
            // CR 702.25a: "Whenever this creature becomes blocked by a creature without
            // flanking, the blocking creature gets -1/-1 until end of turn." The keyword
            // itself only marks who has flanking; it can't be granted on its own (each
            // instance triggers separately), so nothing else compiles to it.
            "Flanking" => {
                self.def.keywords.push(Keyword::Flanking);
                self.abilities.push((
                    0,
                    AbilityDef::Triggered {
                        when: Trigger::BlockedBy {
                            attacker: ObjFilter::This,
                            blocker: ObjFilter::Matching(Selector {
                                types: vec![CardType::Creature],
                                not_keywords: vec![Keyword::Flanking],
                                ..Selector::default()
                            }),
                        },
                        intervening_if: None,
                        body: Body::Effect(Mode {
                            targets: Vec::new(),
                            effect: Effect::Apply {
                                what: ObjRef::Triggering,
                                effects: vec![ContinuousEffect::ModifyPT(-1, -1)],
                                until_end_of_turn: true,
                            },
                            groups: Vec::new(),
                        }),
                        once_each_turn: false,
                    },
                ));
                return true;
            }
            // CR 702.161a. This static applies in layer four on its
            // controller's turn. The Vehicle already has printed P/T.
            "Living metal"
                if self.def.creature_types.iter().any(|s| s == "Vehicle")
                    && self.def.has_type(CardType::Artifact)
                    && self.def.power.is_some()
                    && self.def.toughness.is_some() =>
            {
                self.abilities.push((
                    0,
                    AbilityDef::Static {
                        affected: Affected::This,
                        effects: vec![ContinuousEffect::AddTypes {
                            card_types: vec![CardType::Creature],
                            subtypes: Vec::new(),
                            land_types: Vec::new(),
                        }],
                        only_if: Some(Condition::YourTurn),
                    },
                ));
                return true;
            }
            // CR 702.114a: "This object is colorless", everywhere: the same as having no
            // color to begin with (its color identity still comes from its mana cost).
            "Devoid" => {
                self.def.colors = Some(Vec::new());
                self.def.keywords.push(Keyword::Devoid);
                return true;
            }
            _ => {}
        }
        false
    }

    pub(super) fn hand_keyword<'a>(&mut self, tx: &mut Tx<'a>, k: &'a str) -> bool {
        let face = tx.face;
        // CR 702.45a: "Bushido N": "Whenever this creature blocks or becomes blocked, it
        // gets +N/+N until end of turn."
        if let Some(n) = k.strip_prefix("Bushido:") {
            match n.parse::<i32>() {
                Ok(n) => self
                    .abilities
                    .push((0, bushido(ContinuousEffect::ModifyPT(n, n)))),
                Err(_) => tx.block("kw:Bushido amount"),
            }
            return true;
        }
        // CR 702.125. Each instance reduces the generic cost
        // by the number of opponents still in the game.
        if k == "Undaunted" {
            self.abilities.push((
                0,
                AbilityDef::SelfCostReduction(Amount::Players(Who::Opponent)),
            ));
            return true;
        }
        // CR 702.41a: "Affinity for [things]": "This spell costs {1} less to cast for each
        // [thing] you control."
        if let Some(rest) = k.strip_prefix("Affinity:") {
            let what = rest.split(':').next().unwrap_or(rest);
            // The keyword uses the single word in place of the full
            // permanent filter. Count the union only once per object.
            let what = match what {
                "Historic" => "Permanent.Historic",
                "Outlaw" => "Permanent.Outlaw",
                _ => what,
            };
            let before = tx.blockers.len();
            match tx.selector(what) {
                Some(mut s) if s.controller == Who::Any && s.owner == Who::Any => {
                    s.controller = Who::You;
                    self.abilities
                        .push((0, AbilityDef::SelfCostReduction(Amount::Count(s))));
                }
                Some(_) => tx.block("kw:Affinity for something controlled"),
                None => tx.explained(before, "keyword"),
            }
            return true;
        }
        if let Some(text) = k.strip_prefix("Reinforce:") {
            match reinforce(text) {
                Some(ability) => self.abilities.push((0, ability)),
                None => tx.block("kw:Reinforce expects a matching count and mana cost"),
            }
            return true;
        }
        // `Cycling:<cost>` (CR 702.29a): "[cost], discard this card: Draw a card", from the
        // hand. `TypeCycling:<type>:<cost>[:<words>]` (CR 702.29e): "… Search your library
        // for a [type] card, reveal it, put it into your hand, then shuffle."
        // CR 702.53. Transmute uses the same hand cost and search
        // machinery as typecycling, but it has sorcery timing and
        // does not cause a cycling event. Price the card, not the ability.
        let transmute = k.strip_prefix("Transmute:");
        let cycling = k
            .strip_prefix("Cycling:")
            .map(|cost| (None, cost))
            .or_else(|| {
                let mut parts = k.strip_prefix("TypeCycling:")?.splitn(3, ':');
                Some((Some(parts.next()?), parts.next()?))
            });
        if let Some((what, cost)) = cycling.or_else(|| transmute.map(|cost| (None, cost))) {
            let before = tx.blockers.len();
            let announce = what.is_none() && cost.split_whitespace().any(|s| s == "X");
            if announce
                && face
                    .keywords
                    .iter()
                    .filter(|k| k.starts_with("Cycling:") || k.starts_with("TypeCycling:"))
                    .count()
                    != 1
            {
                tx.block("kw:Cycling X with another cycling ability");
            }
            let cost = tx.parse_cost(cost, announce).map(|c| Cost {
                discard_self: true,
                ..c
            });
            if announce
                && cost.as_ref().is_some_and(|c| {
                    *c != (Cost {
                        discard_self: true,
                        mana: c.mana.clone(),
                        ..Default::default()
                    })
                })
            {
                tx.block("kw:Cycling X expects a mana price");
            }
            let effect = match what {
                None if transmute.is_none() => Some(Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(1),
                }),
                filter => {
                    // "Basic landcycling" is written `Basic`.
                    let cards = match filter {
                        None => {
                            let value = self.def.mana_cost.as_ref().map_or(0, ManaCost::mana_value);
                            Some(vec![Selector {
                                mana_value_min: Some(value),
                                mana_value_max: Some(value),
                                ..Selector::default()
                            }])
                        }
                        Some("Basic") => Some(vec![Selector {
                            types: vec![CardType::Land],
                            supertypes: vec![Supertype::Basic],
                            ..Selector::default()
                        }]),
                        Some(other) => tx.card_alts(other, true),
                    };
                    cards.map(|cards| Effect::ChooseCards {
                        who: PlayerRef::You,
                        from: CardZone::Library,
                        cards,
                        count: Amount::Fixed(1),
                        must: false,
                        to: CardDest::Hand,
                        reveal: true,
                        shuffle: true,
                        optional: false,
                        share_land_type: false,
                        selection: None,
                        search_also: Vec::new(),
                        from_all: false,
                        gain_control: false,
                        by: Picker::Owner,
                        shown: HandShown::No,
                    })
                }
            };
            match (cost, effect) {
                (Some(cost), Some(effect)) if cost.discard.is_none() => {
                    self.abilities.push((
                        0,
                        AbilityDef::Activated {
                            cost,
                            timing: if transmute.is_some() {
                                Timing::Sorcery
                            } else {
                                Timing::Instant
                            },
                            only_if: None,
                            body: Body::Effect(Mode {
                                targets: Vec::new(),
                                effect,
                                groups: Vec::new(),
                            }),
                            from: ActivationZone::Hand,
                            cycling: transmute.is_none(),
                            equip: false,
                            reduce: None,
                            limit: None,
                        },
                    ));
                }
                _ => tx.explained(before, "keyword"),
            }
            return true;
        }
        false
    }
}

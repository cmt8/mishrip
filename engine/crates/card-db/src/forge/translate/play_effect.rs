//! D-2041. Cast or play cards while an instruction resolves.
//! Keep this storage off the stack when translating nested grants.
use super::{Chain, Rd, Tx, card_type, require_fields, shape};
use card_model::{
    AbilityDef, Amount, CardDest, CardType, CardZone, Condition, Effect, HandShown, ObjRef, Picker,
    PlaySource, PlayerRef, ReplaceWith, Replaces, Selector, TargetFilter, TargetGroup, Who,
};

impl<'a> Tx<'a> {
    /// CR 118.9, 608.2g. Only this resolving instruction supplies the
    /// permission to use this price.
    pub(super) fn resolving_life_price(&mut self) -> Option<u16> {
        let price = u16::try_from(self.granted.len()).ok()?;
        self.granted
            .push(AbilityDef::AlternativeCost(card_model::AltCost {
                kind: card_model::AltKind::ResolvingLife,
                cost: Default::default(),
                own_mana: false,
                only_if: None,
            }));
        Some(price)
    }

    pub(super) fn play_effect(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        root: bool,
        condition: Option<&Condition>,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let kind = rec.head()?.0;
        // D-2372. The cast filter describes proposed spells. The
        // replacement has a separate, narrower type filter.
        if rec.get("ReplaceGraveyardValid").is_some() {
            if !(triggered
                && root
                && kind == "DB"
                && self.optional_trigger
                && !self.in_delayed
                && !self.in_effect
                && self.granting == 0
                && condition.is_none()
                && rec.get("SubAbility").is_none()
                && rec.get("ValidSA").is_some()
                && rd.get("ValidZone") == Some("Graveyard")
                && rd.get("Valid") == Some("Card.YouOwn")
                && rd.get("Controller") == Some("You")
                && rd.get("Optional") == Some("True")
                && rd.get("ReplaceGraveyard") == Some("Exile")
                && matches!(
                    rd.get("ReplaceGraveyardValid"),
                    Some("Instant,Sorcery" | "Sorcery,Instant")
                ))
            {
                self.block("Play:unsupported graveyard replacement with a type filter");
                return None;
            }
            let mut types = Vec::new();
            for item in rd.get("ValidSA")?.split(',') {
                let Some(ty) = item
                    .strip_prefix("Spell.")
                    .and_then(card_type)
                    .filter(|ty| CardType::SPELL_TYPES.contains(ty))
                else {
                    self.block("Play:expected a list of spell types");
                    return None;
                };
                if !types.contains(&ty) {
                    types.push(ty);
                }
            }
            if !types.contains(&CardType::Instant) || !types.contains(&CardType::Sorcery) {
                self.block("Play:replacement types missing from the proposed spells");
                return None;
            }
            let exile = u16::try_from(self.granted.len()).ok()?;
            self.granted.push(AbilityDef::Replacement {
                replaces: Replaces::RememberedInstantOrSorceryToGraveyard,
                with: ReplaceWith::Exile,
            });
            return Some(Effect::PlayNow {
                from: PlaySource::GraveyardSpell { exile },
                cast_only: true,
                free: false,
                optional: true,
                count: Some(1),
                spells: vec![Selector {
                    types,
                    ..Default::default()
                }],
            });
        }
        // D-2232. One resolving instruction supplies the permission
        // and the only alternative cost available through it.
        if triggered
            && root
            && kind == "DB"
            && self.optional_trigger
            && !self.in_delayed
            && !self.in_effect
            && self.granting == 0
            && condition.is_none()
            && rec.get("SubAbility").is_none()
            && rec.get("ValidZone") == Some("Hand,Graveyard")
            && rec.get("PlayCost") == Some("PayLife<ConvertedManaCost>")
        {
            rd.get("ValidZone");
            rd.get("PlayCost");
            let Some(ty) = rd
                .get("Valid")
                .and_then(|v| v.strip_suffix(".YouOwn"))
                .and_then(card_type)
                .filter(|t| CardType::SPELL_TYPES.contains(t))
            else {
                self.block("Play:expected an owned spell type");
                return None;
            };
            if rd.get("ValidSA") != Some("Spell")
                || rd.get("Controller") != Some("You")
                || rd.get("Amount") != Some("1")
                || rd.get("Optional") != Some("True")
            {
                self.block("Play:expected one optional cast for life");
                return None;
            }
            let price = self.resolving_life_price()?;
            return Some(Effect::PlayNow {
                from: PlaySource::HandOrGraveyardLife { price },
                cast_only: true,
                free: false,
                optional: true,
                count: Some(1),
                spells: vec![Selector {
                    types: vec![ty],
                    ..Default::default()
                }],
            });
        }
        // D-2500. One optional cast across three zones. Keep the
        // ownership check separate from characteristics of the spell.
        if triggered
            && root
            && kind == "DB"
            && self.optional_trigger
            && rd.get("ValidZone") == Some("Hand,Graveyard,Exile")
            && rd.get("Valid") == Some("Card.Legendary+YouOwn")
            && rd.get("ValidSA") == Some("Spell")
            && rd.get("WithoutManaCost") == Some("True")
        {
            return Some(Effect::PlayNow {
                from: PlaySource::OwnedSpellZones,
                cast_only: true,
                free: true,
                optional: true,
                count: Some(1),
                spells: vec![Selector {
                    supertypes: vec![card_model::Supertype::Legendary],
                    ..Default::default()
                }],
            });
        }
        let out = {
            // Who casts: the controller of the effect.
            if !matches!(rd.get("Controller"), None | Some("You")) {
                self.block("param:Play.Controller other than you");
                return None;
            }
            let free = match rd.get("WithoutManaCost") {
                None => false,
                Some("True") => true,
                Some(_) => {
                    self.block("param:Play.WithoutManaCost value");
                    return None;
                }
            };
            let optional = rd.get("Optional").is_some();
            let count = match rd.get("Amount") {
                None => Some(Some(1)),
                Some("All") => Some(None),
                Some(n) => match n.parse::<u32>() {
                    Ok(n) if n > 0 => Some(Some(n)),
                    _ => {
                        self.block(format!("param:Play.Amount {}", shape(n)));
                        None
                    }
                },
            };
            // D-1540. These two direct instructions omit ValidSA.
            // Bind the verb to its target, including a possible
            // land face only when the instruction says "play".
            let direct_graveyard = root
                && free
                && count == Some(Some(1))
                && rd.rec.get("Optional") == Some("True")
                && rd.rec.get("ValidSA").is_none()
                && rd.rec.get("TgtZone") == Some("Graveyard")
                && rd.rec.get("ReplaceGraveyard").is_none()
                && rd.rec.get("SubAbility").is_none()
                && !self.in_delayed
                && !self.in_effect
                && self.granting == 0;
            let play_elemental=direct_graveyard && kind=="AB" && !self.in_trigger && !self.in_spell
                && rd.rec.get("ValidTgts")==Some("Elemental.YouCtrl")
                && self.oracle_says("you may play target elemental card from your graveyard without paying its mana cost");
            let cast_opposing=direct_graveyard && self.in_trigger && kind=="DB"
                && rd.rec.get("ValidTgts")==Some("Instant.OppOwn,Sorcery.OppOwn")
                && self.oracle_says("you may cast target instant or sorcery card from an opponent's graveyard without paying its mana cost");
            // "Cast": spells (`ValidSA$ Spell`, maybe "with mana value N or less").
            let (cast_only, mut spells) = match rd.get("ValidSA") {
                None => (cast_opposing, Vec::new()),
                Some("Spell") => (true, Vec::new()),
                Some(v) if v.starts_with("Spell.") && !v.contains(',') => {
                    let filter = format!("Card.{}", &v["Spell.".len()..]);
                    let s = if free {
                        self.resolving_filter(|tx| tx.card_selector(&filter))?
                    } else {
                        self.card_selector(&filter)?
                    };
                    (true, vec![s])
                }
                // D-1546. Match the face proposed as a spell. The
                // graveyard branch below verifies the targeted mill.
                Some("Instant,Sorcery" | "Sorcery,Instant")
                    if free
                        && rd.rec.get("Optional") == Some("True")
                        && count == Some(Some(1))
                        && rd.rec.get("Defined").is_none()
                        && matches!(
                            (rd.rec.get("ValidZone"), rd.rec.get("Valid")),
                            (Some("Graveyard"), Some("Card.TargetedPlayerCtrl"))
                                | (Some("Hand"), Some("Card.YouOwn"))
                        ) =>
                {
                    (
                        true,
                        vec![Selector {
                            types: vec![CardType::Instant, CardType::Sorcery],
                            ..Default::default()
                        }],
                    )
                }
                // D-2148. Here the same X limits each proposed
                // spell independently, including a back face.
                Some("Instant.cmcLEX,Sorcery.cmcLEX" | "Sorcery.cmcLEX,Instant.cmcLEX")
                    if free
                        && self.has_x_cost
                        && self.svar("X") == Some("Count$xPaid")
                        && self.in_spell
                        && !self.in_trigger
                        && !self.in_effect
                        && !self.in_delayed
                        && self.memory
                        && chain.noted_at == Some("Exile")
                        && rd.rec.get("Optional") == Some("True")
                        && count == Some(None)
                        && rd.rec.get("Valid") == Some("Card.IsRemembered+YouOwn")
                        && rd.rec.get("Defined").is_none()
                        && rd.rec.get("ValidZone") == Some("Exile")
                        && matches!(chain.effects.as_slice(),[Effect::Note(first)]
                            if matches!(**first,Effect::ExileTop{who:PlayerRef::You,count:Amount::X})) =>
                {
                    (
                        true,
                        vec![Selector {
                            types: vec![CardType::Instant, CardType::Sorcery],
                            mana_value_at_most: Some(Box::new(Amount::X)),
                            ..Default::default()
                        }],
                    )
                }
                // D-1776. The two spell types share a bound on
                // the proposed face, not the whole milled card.
                Some(
                    "Spell.Instant+cmcLEX,Spell.Sorcery+cmcLEX"
                    | "Spell.Sorcery+cmcLEX,Spell.Instant+cmcLEX",
                ) if free
                    && self.has_x_cost
                    && self.svar("X") == Some("Count$xPaid")
                    && rd.rec.get("Optional") == Some("True")
                    && count == Some(Some(1))
                    && rd.rec.get("Valid") == Some("Card.IsRemembered")
                    && rd.rec.get("Defined").is_none()
                    && rd.rec.get("ValidZone") == Some("Graveyard")
                    && matches!(chain.effects.last(),Some(Effect::Note(previous))
                            if matches!(previous.as_ref(),Effect::Mill{..})) =>
                {
                    (
                        true,
                        vec![Selector {
                            types: vec![CardType::Instant, CardType::Sorcery],
                            mana_value_at_most: Some(Box::new(Amount::X)),
                            ..Default::default()
                        }],
                    )
                }
                // D-1656. A common mana-value bound on the proposed
                // spell. One selector must preserve the whole union.
                Some(v)
                    if free
                        && rd.rec.get("Optional") == Some("True")
                        && count == Some(Some(1))
                        && rd.rec.get("Valid") == Some("Card.YouOwn")
                        && rd.rec.get("Defined").is_none()
                        && matches!(rd.rec.get("ValidZone"), Some("Hand" | "Graveyard"))
                        && v.split(',').all(|part| {
                            part.split_once('.').is_some_and(|(ty, cmp)| {
                                matches!(ty, "Instant" | "Sorcery")
                                    && !cmp.contains(['+', '.'])
                                    && ["cmcLE", "cmcEQ", "cmcLT"]
                                        .iter()
                                        .any(|prefix| cmp.starts_with(prefix))
                            })
                        }) =>
                {
                    let returned = rd.rec.get("ValidZone") == Some("Hand")
                        && v.split_once(".cmcLE").is_some_and(|(_, tail)| {
                            self.face
                                .svars
                                .get(tail.split(',').next().unwrap_or_default())
                                .is_some_and(|s| s.starts_with("SVar$") && s.contains("/Plus."))
                        });
                    let selector = if returned {
                        let cap = self.returned_target_cap(chain, v);
                        if cap.is_none() {
                            self.block("Play:unsupported returned target limit");
                        }
                        cap?
                    } else {
                        self.resolving_filter(|tx| tx.card_selector(v))?
                    };
                    (true, vec![selector])
                }
                Some(v) => {
                    self.block(format!("param:Play.ValidSA {}", shape(v)));
                    return None;
                }
            };
            // D-1530. Only this direct, paid loyalty ability checks
            // the card's mana value before casting the spell.
            let loyalty_recast = root
                && kind == "AB"
                && !self.in_trigger
                && !self.in_spell
                && !self.in_effect
                && !self.in_delayed
                && self.granting == 0
                && !free
                && rd.rec.get("Planeswalker") == Some("True")
                && rd.rec.get("ValidTgts") == Some("Instant.YouCtrl+cmcLE3,Sorcery.YouCtrl+cmcLE3");
            let from = match (rd.get("Defined"), rd.get("Valid"), rd.get("ValidZone")) {
                // D-877. The target is mandatory. Only the cast
                // itself is optional, with no exile replacement.
                (None, None, None)
                    if root
                        && (self.in_spell || self.in_trigger || play_elemental)
                        && chain.effects.is_empty()
                        && chain.targets.is_empty()
                        && rd.rec.get("TgtZone") == Some("Graveyard")
                        && rd.rec.get("ReplaceGraveyard").is_none()
                        && rd.rec.get("Optional") == Some("True")
                        && rd.rec.get("SubAbility").is_none()
                        && (cast_only || play_elemental)
                        && free
                        && spells.is_empty()
                        && count == Some(Some(1)) =>
                {
                    rd.get("TgtZone");
                    let slot = self.target_slots(rd, chain, true)?;
                    if !matches!(
                        chain.targets.as_slice(),
                        [TargetFilter::CardInGraveyard { .. }]
                    ) || !chain.groups.is_empty()
                    {
                        self.block("Play:expected one mandatory graveyard target");
                        return None;
                    }
                    Some(PlaySource::Objects(ObjRef::Target(slot)))
                }
                // CR 608.2b/g. Bind targets on announcement. Keep
                // the full pool for one or more casts in any order.
                (None, None, None)
                    if (loyalty_recast
                        || self.in_trigger
                        || (root
                            && self.in_spell
                            && free
                            && count == Some(Some(1))
                            && rd.rec.get("ValidTgts")
                                == Some("Instant.OppOwn,Sorcery.OppOwn")))
                        && chain.effects.is_empty()
                        && chain.targets.is_empty()
                        && rd.get("TgtZone") == Some("Graveyard")
                        && rd.get("ReplaceGraveyard") == Some("Exile")
                        && cast_only
                        && spells.is_empty()
                        && rd.rec.get("Optional") == Some("True")
                        && rd.rec.get("SubAbility").is_none() =>
                {
                    // D-2008. Read the player actually dealt the damage
                    // at trigger time, including after a redirection.
                    if self.in_trigger
                        && !self.in_effect
                        && !self.in_delayed
                        && self.trig.is_player("TriggeredTarget")
                        && free
                        && matches!(
                            rd.rec.get("ValidTgts"),
                            Some(
                                "Instant.OwnedBy Player.TriggeredTarget,Sorcery.OwnedBy Player.TriggeredTarget"
                                    | "Sorcery.OwnedBy Player.TriggeredTarget,Instant.OwnedBy Player.TriggeredTarget"
                                    | "Instant.OwnedBy TriggeredTarget,Sorcery.OwnedBy TriggeredTarget"
                                    | "Sorcery.OwnedBy TriggeredTarget,Instant.OwnedBy TriggeredTarget"
                            )
                        )
                    {
                        rd.get("ValidTgts");
                        self.append_targets(
                            chain,
                            TargetFilter::EventPlayersGraveyard {
                                cards: Selector {
                                    types: vec![CardType::Instant, CardType::Sorcery],
                                    ..Default::default()
                                },
                                defender: false,
                            },
                            1,
                            1,
                        )?;
                    } else {
                        self.target_slots(rd, chain, true)?;
                    }
                    let valid = match (chain.targets.as_slice(), chain.groups.as_slice(), count) {
                        (
                            [
                                TargetFilter::EventPlayersGraveyard {
                                    defender: false, ..
                                },
                            ],
                            [],
                            Some(Some(1)),
                        ) => self.in_trigger && free,
                        (targets, groups, Some(Some(1)))
                            if self.in_trigger
                                && free
                                && TargetGroup::any_graveyard_spell(targets, groups) =>
                        {
                            true
                        }
                        (targets, groups, Some(Some(1)))
                            if self.in_trigger
                                && !free
                                && TargetGroup::optional_graveyard_spell(targets, groups) =>
                        {
                            true
                        }
                        (
                            [
                                TargetFilter::CardInGraveyard {
                                    whose: Who::You, ..
                                },
                            ],
                            [],
                            Some(Some(1)),
                        ) => self.in_trigger || loyalty_recast,
                        (
                            [
                                TargetFilter::CardInGraveyard {
                                    whose: Who::Opponent,
                                    ..
                                },
                            ],
                            [],
                            Some(Some(1)),
                        ) => self.in_spell && !self.in_trigger && free,
                        (
                            [
                                TargetFilter::CardInGraveyard {
                                    whose: Who::Opponent,
                                    ..
                                },
                            ],
                            [group],
                            Some(None),
                        ) => {
                            group.variable
                                == Some(card_model::VariableTargets::PerOpponent {
                                    required: false,
                                })
                        }
                        _ => false,
                    };
                    if !valid {
                        self.block("Play:graveyard targets or number");
                        return None;
                    }
                    chain.fresh_group = None;
                    let exile = self.granted.len() as u16;
                    self.granted.push(AbilityDef::Replacement {
                        replaces: Replaces::RememberedSpellToGraveyard,
                        with: ReplaceWith::Exile,
                    });
                    Some(PlaySource::GraveyardTargets { exile })
                }
                (Some("ExiledWith"), None, None)
                    if self
                        .face
                        .keywords
                        .iter()
                        .any(|k| k.starts_with("Hideaway:"))
                        && !self.in_effect
                        && rd.rec.get("Controller") == Some("You")
                        && rd.rec.get("Optional") == Some("True")
                        && free
                        && !cast_only
                        && (count == Some(None)
                            || self.in_trigger
                                && rd.rec.get("Amount") == Some("1")
                                && count == Some(Some(1))) =>
                {
                    Some(PlaySource::Hideaway)
                }
                // D-861. The single local discard is the candidate, not
                // an independent search for cards in the graveyard.
                (Some("Remembered"), Some("Card.IsRemembered"), Some("Graveyard"))
                    if self.in_trigger
                        && self.memory
                        && !self.in_effect
                        && free
                        && cast_only
                        && spells.is_empty()
                        && count == Some(Some(1))
                        && rd.rec.get("Optional") == Some("True")
                        && matches!(condition, Some(Condition::Is { .. }))
                        && rd
                            .rec
                            .get("ConditionPresent")
                            .is_some_and(|s| s.starts_with("Card.Self+counters_"))
                        && matches!(chain.effects.last(), Some(Effect::Note(previous))
                            if matches!(previous.as_ref(), Effect::Discard{
                                who:PlayerRef::You, amount:Amount::Fixed(1), by:Picker::Owner,
                                cards, unless, shown:HandShown::No,
                            } if cards.is_empty() && unless.is_empty())) =>
                {
                    require_fields(
                        self.sub(rd.rec.get("SubAbility")?)?,
                        &[("DB", "Cleanup"), ("ClearRemembered", "True")],
                    )?;
                    rd.get("DefinedDesc");
                    rd.get("IfDesc");
                    Some(PlaySource::Discarded)
                }
                (Some("Remembered" | "RememberedCard"), None, None)
                    if self.memory && !self.in_effect =>
                {
                    // D-1651. A single, immediate copy comes from
                    // the card that this trigger just put in exile.
                    if rec.get("CopyCard").is_some() {
                        if !triggered
                            || self.in_delayed
                            || rd.get("CopyCard") != Some("True")
                            || !cast_only
                            || !spells.is_empty()
                            || count != Some(Some(1))
                            || rec.get("Optional") != Some("True")
                            || chain.noted_at != Some("Exile")
                            || !matches!(chain.effects.last(),Some(Effect::Note(previous))
                                if matches!(previous.as_ref(),
                                    Effect::Exile{what:ObjRef::Target(0)} |
                                    Effect::ChooseCards{from:CardZone::Graveyard,to:CardDest::Exile,count:Amount::Fixed(1),..}))
                        {
                            self.block("Play:expected a single card just exiled");
                            return None;
                        }
                        require_fields(
                            self.sub(rec.get("SubAbility")?)?,
                            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
                        )?;
                        if let Some(raw) = rd.get("PlayCost") {
                            // CR 118.9a. The price belongs only to this copy.
                            let Some(generic) = raw
                                .parse::<u32>()
                                .ok()
                                .filter(|n| *n > 0 && n.to_string() == raw)
                            else {
                                self.block("Play:expected a positive generic copy price");
                                return None;
                            };
                            if free
                                || rec.get("Controller") != Some("You")
                                || !matches!(
                                    chain.targets.as_slice(),
                                    [TargetFilter::EventPlayersGraveyard { defender: true, .. }]
                                )
                            {
                                self.block(
                                    "Play:expected a paid copy from the defender's graveyard",
                                );
                                return None;
                            }
                            let price = u16::try_from(self.granted.len()).ok()?;
                            self.granted
                                .push(AbilityDef::AlternativeCost(card_model::AltCost {
                                    kind: card_model::AltKind::FixedSpellPrice,
                                    cost: card_model::Cost {
                                        mana: Some(card_model::ManaCost {
                                            symbols: vec![card_model::ManaSymbol::Generic(generic)],
                                        }),
                                        ..Default::default()
                                    },
                                    own_mana: false,
                                    only_if: None,
                                }));
                            Some(PlaySource::ExiledCopyForPrice { price, generic })
                        } else {
                            Some(PlaySource::ExiledCopy)
                        }
                    } else {
                        // CR 406.3. The preceding face-up exile already
                        // showed this card to every player. Other zones
                        // and face-down moves need their own look rule.
                        if rd.rec.get("ShowCardToActivator") == Some("True")
                            && matches!(chain.effects.as_slice(),[Effect::Note(previous)]
                            if matches!(previous.as_ref(),Effect::ExileTop{count:Amount::Fixed(1),..}))
                        {
                            rd.get("ShowCardToActivator");
                        }
                        Some(PlaySource::Objects(ObjRef::Noted))
                    }
                }
                // D-2148. All cards from your library are yours.
                // Do not turn ownership into an alternative spell filter.
                (None, Some("Card.IsRemembered+YouOwn"), Some("Exile"))
                    if self.memory
                        && !self.in_effect
                        && chain.noted_at == Some("Exile")
                        && matches!(chain.effects.as_slice(),[Effect::Note(first)]
                            if matches!(**first,Effect::ExileTop{who:PlayerRef::You,..})) =>
                {
                    Some(PlaySource::Objects(ObjRef::Noted))
                }
                // D-1844. The damage event sets two independent
                // limits. The cast checks each proposed spell face,
                // even if its card in exile has another mana value.
                (None, Some(v), Some("Exile"))
                    if self.memory
                        && !self.in_effect
                        && !self.in_delayed
                        && self.in_trigger
                        && self.trig.is_player("TriggeredTarget")
                        && self.trig.amount == Some("TriggerCount$DamageAmount")
                        && cast_only
                        && free
                        && spells.is_empty()
                        && count == Some(None)
                        && rd.rec.get("Optional") == Some("True")
                        && matches!(chain.effects.as_slice(),[Effect::Note(exile)]
                        if matches!(exile.as_ref(), Effect::ExileTop{
                            who: PlayerRef::TriggeringPlayer,
                            count: Amount::TriggeringAmount
                        }))
                        && let Some(limit) = v.strip_prefix("Card.nonLand+IsRemembered+cmcLE")
                        && self.svar(limit) == Some("TriggerCount$DamageAmount") =>
                {
                    spells.push(Selector {
                        mana_value_at_most: Some(Box::new(Amount::TriggeringAmount)),
                        ..Selector::default()
                    });
                    Some(PlaySource::Objects(ObjRef::Noted))
                }
                // "Those cards" of this chain, by a filter.
                (None, Some(v), zone)
                    if self.memory
                        && !self.in_effect
                        && v.split(',').count() == 1
                        && v.split('.')
                            .nth(1)
                            .is_some_and(|p| p.split('+').any(|x| x == "IsRemembered"))
                        && matches!(zone, Some("Exile" | "Graveyard" | "Library" | "Hand")) =>
                {
                    let (head, props) = v.split_once('.').unwrap_or((v, ""));
                    let rest: Vec<&str> =
                        props.split('+').filter(|p| *p != "IsRemembered").collect();
                    if !rest.is_empty() || head != "Card" {
                        let text = if rest.is_empty() {
                            head.to_string()
                        } else {
                            format!("{head}.{}", rest.join("+"))
                        };
                        let sel = self.card_selector(&text)?;
                        spells.push(sel);
                    }
                    Some(PlaySource::Objects(ObjRef::Noted))
                }
                // CR 406.3. No relationship to the source is required.
                (None, Some("Card.faceUp+OwnedBy Player.Opponent"), Some("Exile"))
                    if root
                        && !self.in_effect
                        && !self.in_delayed
                        && self.granting == 0
                        && condition.is_none()
                        && free
                        && cast_only
                        && spells.is_empty()
                        && matches!(count, Some(Some(1..)))
                        && rd.rec.get("Optional") == Some("True")
                        && rd.rec.get("SubAbility").is_none()
                        && chain.targets.is_empty() =>
                {
                    Some(PlaySource::OpponentsExile)
                }
                // D-1244. The marker, not the source that
                // exiled the card, determines eligibility.
                (None, Some(v), Some("Exile"))
                    if root
                        && cast_only
                        && free
                        && spells.is_empty()
                        && rd.rec.get("Optional") == Some("True")
                        && count == Some(Some(1))
                        && let Some(kind) = v.strip_prefix("Card.counters_GE1_") =>
                {
                    Some(PlaySource::MarkedExile(self.counter_kind(Some(kind))?))
                }
                (None, Some("Card.TargetedPlayerCtrl"), Some("Graveyard"))
                    if self.in_spell
                        && !self.in_trigger
                        && !self.in_effect
                        && !self.in_delayed
                        && self.granting == 0
                        && free
                        && cast_only
                        && rd.rec.get("Optional") == Some("True")
                        && count == Some(Some(1))
                        && rd.rec.get("ReplaceGraveyard") == Some("Exile")
                        && rd.rec.get("SubAbility").is_none()
                        && chain.targets.as_slice() == [TargetFilter::Opponent]
                        && chain.groups.is_empty()
                        && matches!(
                            chain.effects.as_slice(),
                            [Effect::Mill {
                                who: PlayerRef::Target(0),
                                amount: Amount::Fixed(1..)
                            }]
                        )
                        && spells
                            == [Selector {
                                types: vec![CardType::Instant, CardType::Sorcery],
                                ..Default::default()
                            }] =>
                {
                    rd.get("ReplaceGraveyard");
                    chain.refers_to_targets.set(true);
                    let exile = self.granted.len() as u16;
                    self.granted.push(AbilityDef::Replacement {
                        replaces: Replaces::RememberedSpellToGraveyard,
                        with: ReplaceWith::Exile,
                    });
                    Some(PlaySource::TargetGraveyardSpell { exile })
                }
                // CR 608.2c/g. A choice from the full graveyard
                // after the preceding instruction, not a target.
                (None, Some("Card.YouOwn"), Some("Graveyard"))
                    if self.in_trigger
                        && free
                        && cast_only
                        && count == Some(Some(1))
                        && rd.rec.get("Optional") == Some("True")
                        && rd.rec.get("ReplaceGraveyard") == Some("Exile")
                        && rd.rec.get("SubAbility").is_none()
                        && chain.targets.is_empty()
                        && chain.groups.is_empty()
                        && matches!(
                            chain.effects.as_slice(),
                            [Effect::Surveil {
                                who: PlayerRef::You,
                                ..
                            } | Effect::Mill {
                                who: PlayerRef::You,
                                ..
                            }]
                        )
                        && matches!(spells.as_slice(), [s] if s.types==[CardType::Instant,CardType::Sorcery] && s.mana_value_max.is_some()) =>
                {
                    rd.get("ReplaceGraveyard");
                    let exile = self.granted.len() as u16;
                    self.granted.push(AbilityDef::Replacement {
                        replaces: Replaces::RememberedSpellToGraveyard,
                        with: ReplaceWith::Exile,
                    });
                    Some(PlaySource::GraveyardSpell { exile })
                }
                // "A spell from your hand": the player's own cards of a zone.
                (None, Some(v), zone) => {
                    let zone = match zone.unwrap_or("Hand") {
                        "Hand" => Some(CardZone::Hand),
                        "Graveyard" => Some(CardZone::Graveyard),
                        other => {
                            self.block(format!("param:Play.ValidZone {other}"));
                            None
                        }
                    };
                    let yours = v.split(',').all(|a| {
                        a.split('.')
                            .nth(1)
                            .is_some_and(|p| p.split('+').any(|x| x == "YouOwn" || x == "YouCtrl"))
                    });
                    if !yours && zone != Some(CardZone::Hand) {
                        self.block("param:Play.Valid of other players' cards");
                        return None;
                    }
                    let cards = self.card_alts(v, true)?;
                    if cards
                        .iter()
                        .any(|s| s.controller != Who::Any && s.controller != Who::You)
                    {
                        self.block("param:Play.Valid whose");
                        return None;
                    }
                    let cards: Vec<Selector> = cards
                        .into_iter()
                        .map(|mut s| {
                            s.controller = Who::Any;
                            s.owner = Who::Any;
                            s
                        })
                        .collect();
                    zone.map(|zone| PlaySource::Zone { zone, cards })
                }
                (Some("Targeted"), None, None) if chain.targets.len() == 1 => {
                    chain.refers_to_targets.set(true);
                    Some(PlaySource::Objects(ObjRef::Target(0)))
                }
                (d, v, z) => {
                    self.block(format!(
                        "param:Play.which {}",
                        shape(&format!("{d:?} {v:?} {z:?}"))
                    ));
                    None
                }
            };
            let mut from = from?;
            // D-1656. The counters restrict a *spell* of the
            // indicated type. Neither test uses its front face.
            if let PlaySource::Zone {
                zone: CardZone::Hand,
                cards,
            } = &mut from
                && let Some(ty) = rd
                    .rec
                    .get("Valid")
                    .and_then(|valid| valid.strip_suffix(".YouOwn"))
                    .and_then(card_type)
                && rd.rec.get("Optional") == Some("True")
                && count == Some(Some(1))
                && let [s] = spells.as_mut_slice()
                && matches!(
                    s.mana_value_at_most.as_deref(),
                    Some(Amount::CountersOnThis(_))
                )
                && *s
                    == (Selector {
                        mana_value_at_most: s.mana_value_at_most.clone(),
                        ..Default::default()
                    })
            {
                s.types.push(ty);
                cards.clear();
            }
            if spells.iter().any(|s| s.resolving_mana_value().is_some()) {
                // A restriction on the proposed spell is not a
                // second, alternative permission for a noted card.
                if spells.len() != 1 {
                    self.block("param:Play.additional spell filter");
                    return None;
                }
                if let PlaySource::Zone { cards, .. } = &mut from {
                    // `Card.nonLand` is redundant for "cast a spell".
                    // A different front face cannot disqualify the
                    // proposed spell (CR 601.3e).
                    let nonland = Selector {
                        not_types: vec![CardType::Land],
                        ..Default::default()
                    };
                    if cards
                        .iter()
                        .any(|s| *s != nonland && *s != Selector::default())
                    {
                        self.block("param:Play.additional card filter");
                        return None;
                    }
                    cards.clear();
                }
            }
            Effect::PlayNow {
                from,
                cast_only,
                spells,
                free,
                optional,
                count: count?,
            }
        };
        Some(out)
    }
}

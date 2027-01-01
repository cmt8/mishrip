//! Turn a trigger record into an event and check its event filters.
//! The trigger body is translated separately using the resulting context.

use super::{
    Alt, Rd, Record, Tx, card_type, cast_test, cost_tokens, counter_recipient,
    enchanted_by_your_aura, phase_step, player_counter_kind, positive_keyword_number,
    require_fields, shape, spell_event_origin, trigger_zone,
};
use card_model::{
    AffectZone, Amount, AttackCheck, Attacked, BasicLandType, CardType, CastTarget, Cmp, Condition,
    DamagePer, DamageTo, ObjFilter, Selector, Supertype, Trigger, TriggerStep, Who,
};

fn numbered_kicker(valid: &str) -> Option<card_model::KickerPayment> {
    match valid {
        "Card.Self+kicked 1" => Some(card_model::KickerPayment::First),
        "Card.Self+kicked 2" => Some(card_model::KickerPayment::Second),
        _ => None,
    }
}

fn play_type_minimum(word: &str) -> Option<u8> {
    let count = positive_keyword_number(word.strip_prefix("numTypesGE")?)?;
    (2..=8).contains(&count).then_some(count as u8)
}

/// D-2565. Keep suffixes such as the card-only test on the origin.
/// Read a mana value only when it precedes a recognized casting zone.
fn origin_with_value(property: &str) -> Option<(card_model::CastTest, Option<&str>)> {
    let (origin, bound) = match property.strip_prefix("cmc").and_then(|s| s.split_once('+')) {
        Some((bound, origin)) => (origin, Some(bound)),
        None => (property, None),
    };
    Some((spell_event_origin(origin)?, bound))
}

impl<'a> Tx<'a> {
    /// CR 202.3e, 601.2i. Check both properties on the same event.
    fn cast_zone_selector(
        &mut self,
        kind: &str,
        mut test: card_model::CastTest,
        bound: Option<&str>,
        by: Option<Who>,
        copies: bool,
    ) -> Option<Selector> {
        // The caster's own zone is "your" zone here.
        if by == Some(Who::You) {
            test.caster_zone = false;
        }
        if copies || test.from.is_none() || (test.by == Who::You && by != Some(Who::You)) {
            self.block("trig:SpellCast ambiguous caster or copy");
            return None;
        }
        let mut selector = Selector {
            cast: Some(test),
            ..Selector::default()
        };
        if let Some(bound) = bound
            && super::narrow(
                bound,
                &mut selector.mana_value_min,
                &mut selector.mana_value_max,
            )
            .is_none()
        {
            self.block("trig:SpellCast cast-zone mana value");
            return None;
        }
        if let Some(t) = card_type(kind) {
            selector.types.push(t);
        } else if let Some(subtype) = card_model::CreatureType::named(kind)
            && bound.is_none()
            && by == Some(Who::You)
            && !test.negated
            && !test.card_only
            && ["a", "an"].iter().any(|article| {
                self.oracle_says(
                    &format!("whenever you cast {article} {kind} creature spell from ")
                        .to_lowercase(),
                )
            })
        {
            // D-881. The script names the subtype alone.
            // Printed creature spells exclude kindred cards.
            selector.types.push(CardType::Creature);
            selector.subtypes.push(subtype.name().to_string());
        } else if kind != "Card" {
            self.block("trig:SpellCast cast-zone kind");
            return None;
        }
        Some(selector)
    }

    /// One `TargetsValid` alternative in Forge's TriggerSpellAbilityCastOrCopy (D-123).
    /// The spell must actually target a matching player or object, in any of its links.
    pub(super) fn cast_target(&mut self, word: &str) -> Option<CastTarget> {
        match word {
            "Card.Self" if self.in_effect => {
                self.block("filter:Self in an effect");
                None
            }
            "Card.Self" => Some(CastTarget::This),
            "Player" => Some(CastTarget::Player(Who::Any)),
            "You" => Some(CastTarget::Player(Who::You)),
            "Opponent" => Some(CastTarget::Player(Who::Opponent)),
            _ => {
                // A target can be outside the battlefield. Require the script to say
                // which zone; pass all the remaining properties to the usual filter.
                let (head, raw) = word.split_once('.').unwrap_or((word, ""));
                let mut props: Vec<_> = raw.split('+').collect();
                // CR 700.9. A modified permanent is necessarily on the battlefield.
                let modified = head == "Permanent" && props.contains(&"modified");
                if (!modified && !props.contains(&"inZoneBattlefield"))
                    || raw.contains('.')
                    || props.contains(&"")
                {
                    self.block(format!("trig:SpellCast TargetsValid {}", shape(word)));
                    return None;
                }
                props.retain(|p| *p != "inZoneBattlefield");
                let s = self.selector(&format!("{head}.{}", props.join("+")))?;
                Some(CastTarget::Permanent(Box::new(s)))
            }
        }
    }

    /// One controller relation, with or without that player's planeswalkers.
    fn attacked(&mut self, word: &str) -> Option<Attacked> {
        match word {
            "You" => Some(Attacked::Player(Who::You)),
            "Opponent" | "Player.Opponent" => Some(Attacked::Player(Who::Opponent)),
            "Player" => Some(Attacked::Player(Who::Any)),
            "Player.withMostLife" => Some(Attacked::HighestLifePlayer),
            text if text.starts_with("Player.controlsLand_GE") => {
                let count = text
                    .strip_prefix("Player.controlsLand_GE")?
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n > 0);
                if count.is_none() {
                    self.block("trig:invalid defending land count");
                }
                count.map(Attacked::PlayerWithLands)
            }
            "Planeswalker.YouCtrl" => Some(Attacked::Planeswalker(Who::You)),
            "Planeswalker.OppCtrl" => Some(Attacked::Planeswalker(Who::Opponent)),
            "Planeswalker" => Some(Attacked::Planeswalker(Who::Any)),
            "You,Planeswalker.YouCtrl" => Some(Attacked::PlayerOrPlaneswalker(Who::You)),
            "Player.Opponent,Planeswalker.OppCtrl" | "Opponent,Planeswalker.OppCtrl" => {
                Some(Attacked::PlayerOrPlaneswalker(Who::Opponent))
            }
            "Player,Planeswalker" => Some(Attacked::PlayerOrPlaneswalker(Who::Any)),
            _ => {
                self.block(format!("trig:attacked {}", shape(word)));
                None
            }
        }
    }

    /// CR 508.1m, 603.4, 608.2i (D-128). A qualification of the declaration
    /// or an immutable fact about it, never a live intervening “if”.
    pub(super) fn attack_check(&mut self, cond: Option<Condition>) -> Option<AttackCheck> {
        let live_if = self.oracle_says("attacks, if") || self.oracle_says("attack, if");
        match cond {
            Some(Condition::Control { mut what, at_least })
                if !live_if && what.attacking == Some(true) && what.other && at_least > 0 =>
            {
                what.attacking = None;
                what.other = false;
                Some(AttackCheck::WithOthers { what, at_least })
            }
            Some(Condition::Compare {
                amount: Amount::TotalPower(what),
                cmp: Cmp::AtLeast,
                n,
            }) if n > 0
                && (!live_if
                    || self.oracle_says("if you attacked with creatures with total power"))
                && what
                    == (Selector {
                        types: vec![CardType::Creature],
                        attacking: Some(true),
                        ..Default::default()
                    }) =>
            {
                Some(AttackCheck::WithTotalPower { at_least: n })
            }
            Some(
                c @ (Condition::Control { .. }
                | Condition::ControlAtMost { .. }
                | Condition::Compare {
                    amount: Amount::TotalPower(_),
                    cmp: Cmp::AtLeast,
                    ..
                }),
            ) if !live_if => Some(AttackCheck::While(c)),
            _ => {
                self.block("trig:Attacks NoResolvingCheck condition");
                None
            }
        }
    }

    // CR 201.5, 603.2c. An explicit reference to the source
    // includes it even when it doesn't satisfy the other filter.
    fn entry_group_filter(&self, rec: &Record, filter: ObjFilter) -> ObjFilter {
        if rec.get("TriggerDescription").is_some_and(|s| {
            s.to_lowercase()
                .contains("whenever cardname and/or one or more other ")
        }) && self.oracle_says(" and/or one or more other ")
            && let ObjFilter::Matching(s) = &filter
            && !s.other
        {
            ObjFilter::ThisOr(s.clone())
        } else {
            filter
        }
    }

    pub(super) fn trigger_event(&mut self, rd: &Rd<'a>) -> Option<Trigger> {
        match rd.rec.get("Mode")? {
            "LosesGame"
                if !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && self.permanent()
                    && matches!(rd.rec.get("TriggerZones"), None | Some("Battlefield")) =>
            {
                use card_model::LosingPlayer;
                match rd.get("ValidPlayer") {
                    Some("Player.Chosen") => Some(Trigger::ChosenOpponentLoses),
                    Some("Player.EnchantedBy") => {
                        Some(Trigger::PlayerLoses(LosingPlayer::Enchanted))
                    }
                    Some("Player.Other" | "Player.Opponent") => {
                        Some(Trigger::PlayerLoses(LosingPlayer::Opponent))
                    }
                    Some(test)
                        if let Some(kind) = test
                            .strip_prefix("Player.Other+wasAttackedThisTurnBy ")
                            .and_then(|s| s.strip_suffix(".YouCtrl"))
                            .and_then(card_model::CreatureType::named) =>
                    {
                        Some(Trigger::PlayerLoses(LosingPlayer::AttackedBy(kind)))
                    }
                    None | Some("Player") => Some(Trigger::PlayerLoses(LosingPlayer::Any)),
                    _ => {
                        self.block("trig:LosesGame player");
                        None
                    }
                }
            }
            "Destroyed" => {
                if rd.get("ValidCauser") != Some("Player.Opponent")
                    || rd.get("ValidCard") != Some("Permanent.nonCreature+YouCtrl")
                {
                    self.block("trig:unsupported destruction event or controller");
                    return None;
                }
                Some(Trigger::OpponentDestroysNoncreature)
            }
            "Always" => {
                let threshold = self.state_threshold(rd);
                if threshold.is_none() {
                    self.block("trig:Always unsupported state or counter threshold");
                }
                threshold
            }
            // CR 603.10d. This is a gain by an opponent, distinct
            // from losing the source when it leaves the battlefield.
            "ChangesController"
                if self.permanent()
                    && self.granting == 0
                    && !self.in_effect
                    && !self.in_delayed
                    && rd.get("ValidCard") == Some("Card.OppCtrl")
                    && rd.get("ValidOriginalController") == Some("You")
                    && rd.rec.get("TriggerZones") == Some("Battlefield") =>
            {
                let exec = rd.rec.get("Execute")?;
                if require_fields(
                    rd.rec,
                    &[
                        ("Mode", "ChangesController"),
                        ("ValidCard", "Card.OppCtrl"),
                        ("ValidOriginalController", "You"),
                        ("TriggerZones", "Battlefield"),
                        ("Execute", exec),
                    ],
                )
                .is_none()
                {
                    self.block("trig:unsupported controller gain filter");
                    return None;
                }
                Some(Trigger::OpponentGainsControlFromYou)
            }
            // D-1662. The other line watches this permanent leaving.
            // It must be the same unconditional ability of that source.
            "ChangesController"
                if self.permanent()
                    && self.granting == 0
                    && !self.in_effect
                    && !self.in_delayed
                    && rd.get("ValidCard") == Some("Card.Self")
                    && rd.get("TriggerController") == Some("TriggeredOriginalController")
                    && rd.rec.get("Secondary") == Some("True")
                    && rd.rec.get("TriggerZones") == Some("Battlefield") =>
            {
                let exec = rd.rec.get("Execute")?;
                let paired = self.face.triggers.iter().any(|r| {
                    require_fields(
                        r,
                        &[
                            ("Mode", "ChangesZone"),
                            ("Origin", "Battlefield"),
                            ("Destination", "Any"),
                            ("ValidCard", "Card.Self"),
                            ("Execute", exec),
                        ],
                    )
                    .is_some()
                });
                if !paired
                    || require_fields(
                        rd.rec,
                        &[
                            ("Mode", "ChangesController"),
                            ("ValidCard", "Card.Self"),
                            ("TriggerController", "TriggeredOriginalController"),
                            ("TriggerZones", "Battlefield"),
                            ("Secondary", "True"),
                            ("Execute", exec),
                        ],
                    )
                    .is_none()
                {
                    self.block("trig:loss of control requires paired departure");
                    return None;
                }
                Some(Trigger::ControlChangedFromYou)
            }
            "ClassLevelGained" => match (rd.get("ValidCard"), rd.get("ClassLevel")) {
                (Some("Card.Self"), Some("2")) => Some(Trigger::ClassLevelReached(2)),
                (Some("Card.Self"), Some("3")) => Some(Trigger::ClassLevelReached(3)),
                _ => {
                    self.block("trig:ClassLevelGained source or level");
                    None
                }
            },
            // D-606. CR 603.10a. This event is a departure
            // for exile, looking back before the move. Keep the
            // ordinary per-creature zone-change path, including
            // replacements and simultaneous departures.
            "Exiled" => {
                let Some(filter @ ("Creature" | "Creature.Other")) = rd.get("ValidCard") else {
                    self.block("trig:Exiled creature");
                    return None;
                };
                if rd.get("Origin") != Some("Battlefield") {
                    self.block("trig:Exiled origin");
                    return None;
                }
                Some(Trigger::ChangesZone {
                    from: vec![AffectZone::Battlefield],
                    to: vec![AffectZone::Exile],
                    what: self.obj_filter(filter)?,
                    one_or_more: false,
                })
            }
            // D-1633. The ownership restriction identifies the
            // graveyard. It does not constrain who gets the permanent.
            "ChangesZone"
                if rd.rec.get("ValidCard") == Some("Card.Self+YouOwn,Creature.YouOwn+Other") =>
            {
                if self.in_effect
                    || self.in_delayed
                    || self.granting != 0
                    || !self.permanent()
                    || rd.get("Origin") != Some("Graveyard")
                    || rd.get("Destination") != Some("Battlefield")
                    || rd.rec.get("TriggerZones") != Some("Battlefield")
                {
                    self.block("trig:expected entry directly from your graveyard");
                    return None;
                }
                rd.get("ValidCard");
                Some(Trigger::direct_from_your_graveyard())
            }
            // D-1249. A direct arrival from your graveyard or an
            // arrival from the stack after you cast it from there.
            // Join the same execution via the ordinary Secondary path.
            "ChangesZone"
                if let [direct, cast] = self.face.triggers.as_slice()
                    && direct.get("ValidCard")
                        == Some("Card.Self+YouOwn,Creature.YouCtrl+YouOwn")
                    && cast.get("ValidCard")
                        == Some(
                            "Card.Self+wasCastFromYourGraveyardByYou,Creature.YouCtrl+wasCastFromYourGraveyardByYou",
                        ) =>
            {
                let from_spell = rd.rec.get("Secondary") == Some("True");
                if self.in_effect
                    || self.in_delayed
                    || self.granting != 0
                    || !self.permanent()
                    || direct.get("Mode") != Some("ChangesZone")
                    || cast.get("Mode") != Some("ChangesZone")
                    || direct.get("Secondary").is_some()
                    || cast.get("Secondary") != Some("True")
                    || direct.get("Execute") != cast.get("Execute")
                    || rd.get("Origin") != if from_spell { None } else { Some("Graveyard") }
                    || rd.get("Destination") != Some("Battlefield")
                    || rd.rec.get("TriggerZones") != Some("Battlefield")
                {
                    self.block("trig:expected paired entries from your graveyard");
                    return None;
                }
                rd.get("ValidCard");
                Some(Trigger::your_graveyard_entry(from_spell))
            }
            // D-1109. Identical object tests on each alternative,
            // applied to a single entry event.
            "ChangesZoneAll"
                if let Some((left, right)) =
                    rd.rec.get("ValidCards").and_then(|s| s.split_once(','))
                    && let Some((left_filter, left_origin)) = left.trim().rsplit_once('+')
                    && let Some((
                        filter @ ("Creature.Other+YouCtrl" | "Creature.YouCtrl"),
                        right_origin,
                    )) = right.trim().rsplit_once('+')
                    && left_filter == filter
                    && matches!(
                        (left_origin, right_origin),
                        ("wasCastFromGraveyard", "ThisTurnEnteredFrom_Graveyard")
                            | ("ThisTurnEnteredFrom_Graveyard", "wasCastFromGraveyard")
                    ) =>
            {
                if self.in_effect
                    || self.in_delayed
                    || self.granting != 0
                    || !self.permanent()
                    || !matches!(rd.get("Origin"), None | Some("Any"))
                    || rd.get("Destination") != Some("Battlefield")
                    || rd.rec.get("TriggerZones") != Some("Battlefield")
                {
                    self.block("trig:graveyard entry group");
                    return None;
                }
                rd.get("ValidCards");
                Some(Trigger::GraveyardEntryGroup(self.obj_filter(filter)?))
            }
            // CR 400.7d, 603.4. Check the group as a whole.
            "ChangesZoneAll"
                if rd.rec.get("ValidCards")
                    == Some(
                        "Creature.YouCtrl+!token+!wasCast,Creature.YouCtrl+!token+CastSa Spell.ManaSpent EQ0",
                    ) =>
            {
                if self.in_effect
                    || self.in_delayed
                    || self.granting != 0
                    || !self.permanent()
                    || rd.get("Origin") != Some("Any")
                    || rd.get("Destination") != Some("Battlefield")
                    || rd.rec.get("TriggerZones") != Some("Battlefield")
                    || !self
                        .oracle_says("if none of them were cast or no mana was spent to cast them")
                {
                    self.block("trig:entry group cast payment");
                    return None;
                }
                rd.get("ValidCards");
                let filter = self.obj_filter("Creature.YouCtrl+!token")?;
                Some(Trigger::NoManaEntryGroup(
                    self.entry_group_filter(rd.rec, filter),
                ))
            }
            "ChangesZoneAll" if rd.rec.get("ValidCause") == Some("LandAbility") => {
                rd.get("ValidCause");
                if rd.get("InvertValidCause") != Some("True")
                    || rd.get("Destination") != Some("Battlefield")
                    || rd.get("ValidCards") != Some("Land.OppCtrl")
                    || !self
                        .oracle_says("lands enter under an opponent's control without being played")
                {
                    self.block("trig:unplayed land entry");
                    return None;
                }
                Some(Trigger::UnplayedLandGroup(self.obj_filter("Land.OppCtrl")?))
            }
            // Zone changes (CR 603.6). `ChangesZone` is about each object; `ChangesZoneAll`
            // (D-112, Forge's TriggerChangesZoneAll: one run for a table of simultaneous zone
            // changes) is "whenever one or more …". `Origin$`/`Destination$` are lists of
            // zones (absent or `Any`: every zone). Forge judges `ValidCard(s)$` on the object
            // as it last was for an origin of exactly the battlefield or a graveyard (CR
            // 603.10a; `TriggerChangesZone.performTest`, `CardZoneTable.filterCards`), on the
            // object where it went otherwise — as the rules do (603.6c: "from anywhere" is no
            // leaves-the-battlefield ability).
            mode @ ("ChangesZone" | "ChangesZoneAll") => {
                let many = mode == "ChangesZoneAll";
                // D-1085. This history applies to one complete event across
                // all zones. Never narrow the scope to one origin.
                if many
                    && rd.rec.get("FirstTime") == Some("True")
                    && rd.rec.get("ValidCards") == Some("Land.YouOwn+!token")
                    && rd.rec.get("Origin") == Some("Any")
                    && rd.rec.get("Destination") == Some("Graveyard")
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                {
                    for key in ["FirstTime", "ValidCards", "Origin", "Destination"] {
                        rd.get(key);
                    }
                    return Some(Trigger::FirstGraveyardLand);
                }
                // D-598. This exact Forge list denotes leaving
                // without dying. Ante has no general zone support.
                if rd.rec.get("Destination") == Some("Ante,Command,Exile,Hand,Library")
                    && rd.rec.get("Origin") == Some("Battlefield")
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && self.oracle_says("the battlefield without dying")
                    && rd
                        .rec
                        .get("TriggerDescription")
                        .is_some_and(|d| d.to_lowercase().contains("the battlefield without dying"))
                {
                    rd.get("Origin");
                    rd.get("Destination");
                    let valid = rd.get(if many { "ValidCards" } else { "ValidCard" })?;
                    if !matches!(valid, "Creature.Other+YouCtrl" | "Creature.YouCtrl")
                        && (many || valid != "Card.Self,Creature.Other+YouCtrl")
                    {
                        self.block("trig:unsupported departure without dying");
                        return None;
                    }
                    return Some(Trigger::LeavesWithoutDying {
                        what: self.obj_filter(valid)?,
                        one_or_more: many,
                    });
                }
                let zones = |me: &mut Self, key: &'static str| -> Option<Vec<AffectZone>> {
                    match rd.get(key) {
                        None | Some("Any") => Some(Vec::new()),
                        Some(list) => {
                            let mut out = Vec::new();
                            for z in list.split(',').map(str::trim) {
                                match trigger_zone(z) {
                                    Some(z) if !out.contains(&z) => out.push(z),
                                    Some(_) => {}
                                    None => {
                                        me.block(format!("trig:{mode} zone {z}"));
                                        return None;
                                    }
                                }
                            }
                            Some(out)
                        }
                    }
                };
                let (from, to) = (zones(self, "Origin")?, zones(self, "Destination")?);
                let valid = rd.get(if many { "ValidCards" } else { "ValidCard" });
                use AffectZone as Z;
                if rd.rec.get("ExcludedOrigins").is_some() {
                    let excluded = zones(self, "ExcludedOrigins")?;
                    if many
                        || !from.is_empty()
                        || to != [Z::Battlefield]
                        || excluded.is_empty()
                        || excluded.contains(&Z::Battlefield)
                    {
                        self.block("trig:unsupported excluded origins");
                        return None;
                    }
                    return Some(Trigger::EntersExceptFrom {
                        what: self.obj_filter(valid?)?,
                        excluded,
                    });
                }
                if !many
                    && from == [Z::Stack]
                    && to == [Z::Battlefield]
                    && self.permanent()
                    && self.has_prowl()
                    && valid == Some("Card.Self+prowled")
                {
                    return Some(Trigger::Enters(ObjFilter::This));
                }
                if !many
                    && from.is_empty()
                    && to == [Z::Battlefield]
                    && self.permanent()
                    && valid == Some("Card.Self+PromisedGift")
                    && self.face.keywords.iter().any(|k| k == "Gift")
                {
                    return Some(Trigger::EntersIfGiftPromised);
                }
                if !many
                    && from.is_empty()
                    && to == [Z::Battlefield]
                    && self.permanent()
                    && self.has_kicker()
                    && let Some(test) = valid
                {
                    if self.has_paired_kicker()
                        && let Some(needed) = numbered_kicker(test)
                    {
                        return Some(Trigger::EntersKicker(needed));
                    }
                    if matches!(test, "Card.Self+kicked" | "Card.Self+!kicked") {
                        return Some(Trigger::EntersKicked(test == "Card.Self+kicked"));
                    }
                }
                let public_after =
                    !to.is_empty() && to.iter().all(|z| matches!(z, Z::Graveyard | Z::Exile));
                let shape = match (from.as_slice(), to.as_slice()) {
                    // D-498. Entering from a graveyard sees the new permanent.
                    // A trigger for leaving a graveyard looks back instead.
                    ([Z::Graveyard], [Z::Battlefield]) => {
                        !many
                            && rd.rec.get("TriggerDescription").is_some_and(|s| {
                                let s = s.to_ascii_lowercase();
                                s.contains(" enters from a graveyard")
                                    || s.contains(" enters from your graveyard")
                            })
                    }
                    (from, [Z::Battlefield]) => {
                        from.is_empty()
                            || !from.contains(&Z::Graveyard) && !from.contains(&Z::Battlefield)
                    }
                    // Leaving the battlefield, for any of these zones (CR 603.6c).
                    ([Z::Battlefield], to) => !to.contains(&Z::Battlefield),
                    // A trigger for leaving a graveyard for any destination
                    // looks back even on a move onto the battlefield.
                    ([Z::Graveyard], to) => {
                        !to.contains(&Z::Battlefield) && !to.contains(&Z::Graveyard)
                    }
                    // Put into a public zone from anywhere (but the battlefield): judged there.
                    _ => public_after,
                };
                if !shape {
                    self.block(format!(
                        "trig:{mode} {}->{}",
                        rd.rec.get("Origin").unwrap_or("Any"),
                        rd.rec
                            .get("Destination")
                            .unwrap_or(if many { "Any" } else { "?" })
                    ));
                    return None;
                }
                if !many
                    && from == [Z::Battlefield]
                    && to == [Z::Graveyard]
                    && matches!(
                        valid,
                        Some(
                            "Creature.attacking+IsGoaded,Creature.blocking+IsGoaded"
                                | "Creature.blocking+IsGoaded,Creature.attacking+IsGoaded"
                        )
                    )
                {
                    return Some(Trigger::GoadedCombatantDies);
                }
                if !many
                    && from == [Z::Battlefield]
                    && to.is_empty()
                    && valid == Some("Card.ChosenCardStrict")
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                {
                    return Some(Trigger::ChosenCreatureLeaves);
                }
                // D-160. Persist and undying are spelled this way by Forge.
                // Some scripts write the filter out, including "this or
                // another creature" with the same test on both alternatives.
                if !many
                    && from == [Z::Battlefield]
                    && to == [Z::Graveyard]
                    && let Some(filter) = valid
                    && let Some(prop) = filter
                        .split(',')
                        .find_map(|v| v.trim().strip_prefix("Card.Self+"))
                    && prop.starts_with("counters_")
                {
                    let suffix = format!("+{prop}");
                    let alts: Option<Vec<_>> = filter
                        .split(',')
                        .map(|v| v.trim().strip_suffix(&suffix))
                        .collect();
                    let Some(alts) = alts.filter(|_| !prop.contains(['+', '.'])) else {
                        self.block("trig:death counter condition must match every alternative");
                        return None;
                    };
                    let what = self.obj_filter(&alts.join(","))?;
                    let selector = self.selector(&format!("Card.{prop}"))?;
                    let [test] = selector.counters.as_slice() else {
                        self.block("trig:death counter condition");
                        return None;
                    };
                    if !matches!((test.min, test.max), (0, Some(0)) | (1.., None))
                        || rd.rec.get("Secondary").is_some()
                    {
                        self.block("trig:death counter comparison or secondary");
                        return None;
                    }
                    return Some(Trigger::DiesWithCounters { what, test: *test });
                }
                // "When this land enters untapped", "… if you cast it" (D-111).
                self.self_props = !many && from.is_empty() && to == [Z::Battlefield];
                let what = match (valid, many) {
                    (None, true) => Some(ObjFilter::Matching(Selector::default())),
                    // D-1810. The qualification is on the dealer at
                    // damage time, not on the controller of the victim.
                    (Some(text), false)
                        if from == [Z::Battlefield]
                            && to == [Z::Graveyard]
                            && !self.in_effect
                            && !self.in_delayed
                            && self.granting == 0
                            && self.permanent()
                            && matches!(rd.rec.get("TriggerZones"), None | Some("Battlefield"))
                            && (text == "Creature.DamagedBy"
                                || text.starts_with("Creature.Other+DamagedBy")) =>
                    {
                        let damage = if text == "Creature.DamagedBy" {
                            card_model::DamageTest::ReceivedFromThis
                        } else {
                            let Some(kind) = text
                                .strip_prefix("Creature.Other+DamagedBy")
                                .and_then(|s| s.strip_suffix(".YouCtrl"))
                                .and_then(card_model::CreatureType::named)
                            else {
                                self.block("trig:unsupported damage dealer on death");
                                return None;
                            };
                            card_model::DamageTest::ReceivedFromYours(kind)
                        };
                        Some(ObjFilter::Matching(Selector {
                            types: vec![CardType::Creature],
                            other: text != "Creature.DamagedBy",
                            damage: Some(damage),
                            ..Selector::default()
                        }))
                    }
                    (Some("Creature.EnchantedPlayerCtrl+!token"), false)
                        if from == [Z::Battlefield]
                            && to == [Z::Graveyard]
                            && rd.rec.get("TriggerZones") == Some("Battlefield")
                            && let Some(mut filter) =
                                self.enchanted_controller("Creature.EnchantedPlayerCtrl") =>
                    {
                        filter.token = Some(false);
                        Some(ObjFilter::Matching(filter))
                    }
                    (Some(text), false)
                        if self.self_props
                            && matches!(rd.rec.get("TriggerZones"), None | Some("Battlefield"))
                            && let Some(filter) = self.enchanted_controller(text) =>
                    {
                        Some(ObjFilter::Matching(filter))
                    }
                    // D-2254. This card must have come from its
                    // controller's own graveyard. Check the owner as
                    // the permanent enters, before control can change.
                    (Some("Card.Self+YouOwn"), false)
                        if from == [Z::Graveyard]
                            && to == [Z::Battlefield]
                            && !self.in_effect
                            && !self.in_delayed
                            && self.granting == 0
                            && self.permanent()
                            && matches!(rd.rec.get("TriggerZones"), None | Some("Battlefield"))
                            && self.oracle_says("enters from your graveyard")
                            && rd.rec.get("TriggerDescription").is_some_and(|s| {
                                s.to_ascii_lowercase()
                                    .contains(" enters from your graveyard")
                            }) =>
                    {
                        Some(ObjFilter::ThisMatching(Selector {
                            owner: Who::You,
                            ..Default::default()
                        }))
                    }
                    // D-934. Hand means its owner's hand. Test the
                    // combat role via the intervening condition below.
                    (Some("Card.Self+attacking"), false)
                        if from == [Z::Hand]
                            && to == [Z::Battlefield]
                            && self.oracle_says(" enters from your hand, if it's attacking,")
                            && rd.rec.get("TriggerDescription").is_some_and(|s| {
                                s.to_lowercase()
                                    .replace('’', "'")
                                    .contains(" enters from your hand, if it's attacking,")
                            }) =>
                    {
                        Some(ObjFilter::ThisMatching(Selector {
                            owner: Who::You,
                            ..Default::default()
                        }))
                    }
                    // CR 400.7d, 603.4 (2026-11-06). The cast history of
                    // this entering object is fixed. Test the event's
                    // subject, which need not be the ability's source.
                    (Some(text), false)
                        if self.self_props
                            && let Some((base, property)) = text.rsplit_once('+')
                            && matches!(
                                (base, property),
                                ("Creature.!token+YouCtrl", "!wasCastFromYourHandByYou")
                                    | ("Aura.YouCtrl", "wasCastByYou")
                            ) =>
                    {
                        let mut s = self.selector(base)?;
                        s.cast = Some(cast_test(property)?);
                        Some(ObjFilter::Matching(s))
                    }
                    (Some(text), false)
                        if self.self_props
                            && !self.in_effect
                            && !self.in_delayed
                            && self.granting == 0
                            && let Some(base @ ("Creature.Other" | "Creature.Other+!token")) =
                                text.strip_suffix("+!wasCast+YouCtrl") =>
                    {
                        let mut s = self.selector(base)?;
                        s.controller = Who::You;
                        s.cast = Some(cast_test("!wasCast")?);
                        Some(ObjFilter::Matching(s))
                    }
                    // D-587. Forge's broader Card filter includes
                    // noncreatures with counters. "A creature dies"
                    // tests its last battlefield type as well.
                    (Some("Card.YouCtrl+counters_GE1_P1P1"), false)
                        if from == [Z::Battlefield]
                            && to == [Z::Graveyard]
                            && self.oracle_says(
                                "whenever a creature you control with a +1/+1 counter on it dies",
                            ) =>
                    {
                        self.obj_filter("Creature.YouCtrl+counters_GE1_P1P1")
                    }
                    (None, false) => None,
                    // CR 603.10a: test both the source's old host and that
                    // permanent's own characteristics before it left.
                    (Some(f), false)
                        if !many
                            && from == [Z::Battlefield]
                            && to == [Z::Graveyard]
                            && matches!(self.enchant, Some("Creature" | "Creature.YouCtrl"))
                            && let Some(kind) = f.strip_prefix("Card.EnchantedBy+")
                            && card_model::is_creature_type(kind) =>
                    {
                        // D-1107. The Aura's host and the creature's
                        // subtype are both tested before departure.
                        self.count_selector(&format!("Creature.EnchantedBy+{kind}"))
                            .map(ObjFilter::Matching)
                    }
                    (Some(f), false) if from == [Z::Battlefield] && f.contains(".AttachedBy+") => {
                        self.count_selector(f).map(ObjFilter::Matching)
                    }
                    // CR 110.4a, 603.6c. Outside the battlefield, "Permanent"
                    // excludes instants and sorceries even with a matching subtype.
                    // An empty origin checks the new card from anywhere.
                    (Some(f), _)
                        if (!many || from.is_empty())
                            && !from.contains(&Z::Battlefield)
                            && !from.contains(&Z::Graveyard)
                            && to == [Z::Graveyard]
                            && f.starts_with("Permanent.") =>
                    {
                        self.card_selector(f).map(ObjFilter::Matching)
                    }
                    // D-1035. Both branches use the same pre-death
                    // information. The source need not meet the other
                    // branch's type and control restrictions.
                    (Some(f), false)
                        if from == [Z::Battlefield]
                            && to == [Z::Graveyard]
                            && !self.in_effect
                            && let Some(others) = f.strip_prefix("Card.Self+HasCounters,") =>
                    {
                        let other = self.selector(others.trim())?;
                        if !other.other
                            || !other.simple_branch()
                            || other.has_counters != Some(true)
                        {
                            self.block("trig:expected another permanent with counters");
                            return None;
                        }
                        Some(ObjFilter::ThisMatchingOr {
                            this: Box::new(Selector {
                                has_counters: Some(true),
                                ..Selector::default()
                            }),
                            other: Box::new(other),
                        })
                    }
                    // CR 700.7. "This creature" identifies the
                    // source, even if it stopped being a creature.
                    (Some("Creature.Self"), false)
                        if !many
                            && !self.in_effect
                            && !self.in_delayed
                            && self.granting == 0
                            && from == [Z::Battlefield]
                            && to == [Z::Graveyard]
                            && self.face.types.iter().any(|t| t == "Creature")
                            && self.oracle_says("when this creature dies,")
                            && rd
                                .rec
                                .get("TriggerDescription")
                                .is_some_and(|t| t.starts_with("When this creature dies,")) =>
                    {
                        Some(ObjFilter::This)
                    }
                    // CR 603.10a. The characteristics and combat role of
                    // a departing source are captured before the event.
                    (Some(f), false)
                        if from == [Z::Battlefield]
                            && !self.in_effect
                            && f.starts_with("Card.Self+")
                            && !f.contains(',') =>
                    {
                        let props = f.strip_prefix("Card.Self+")?;
                        let sel = self.selector(&format!("Card.{props}"))?;
                        if sel == Selector::default()
                            || sel.other
                            || sel.noted.is_some()
                            || sel.entered.is_some()
                            || sel.chosen.is_some()
                        {
                            self.block("filter:departing Self");
                            return None;
                        }
                        Some(ObjFilter::ThisMatching(sel))
                    }
                    (Some(f), _) => self.obj_filter_parts(
                        f,
                        !many && (from == [Z::Battlefield] || to == [Z::Battlefield]),
                    ),
                };
                self.self_props = false;
                let mut what = what?;
                // CR 308.2. A creature subtype alone includes noncreature
                // Kindred permanents. A matching explicit creature clause
                // on both the trigger and the card restricts this event.
                if !many
                    && from == [Z::Battlefield]
                    && to == [Z::Graveyard]
                    && let ObjFilter::Matching(sel) = &mut what
                    && let [subtype] = sel.subtypes.as_slice()
                    && sel.types.is_empty()
                    && sel.other
                    && sel.token == Some(false)
                    && sel.controller == Who::You
                {
                    let phrase = format!(
                        "whenever another nontoken {} creature you control dies,",
                        subtype.to_lowercase()
                    );
                    if self.oracle_says(&phrase)
                        && rd
                            .rec
                            .get("TriggerDescription")
                            .is_some_and(|t| t.to_lowercase().contains(&phrase))
                    {
                        sel.types.push(CardType::Creature);
                    }
                }
                // Judged in a graveyard or exile, "a card" is no token (CR 111.1) — a token is
                // there until state-based actions (704.5d). Forge's scripts write `!token`;
                // where one doesn't, the card's text must say "card" for it to be read so.
                if public_after
                    && !Trigger::looks_back(&from, &to)
                    && let ObjFilter::Matching(sel) = &mut what
                    && sel.token.is_none()
                {
                    let says_card = rd
                        .rec
                        .get("TriggerDescription")
                        .is_some_and(|d| d.to_lowercase().contains(" card"));
                    if !says_card {
                        self.block(format!("trig:{mode} tokens or cards"));
                        return None;
                    }
                    sel.token = Some(false);
                }
                if many && !matches!(what, ObjFilter::Matching(_)) {
                    // One object of the event at a time is "this", never "one or more".
                    self.block("trig:ChangesZoneAll about this object");
                    return None;
                }
                if many && from.is_empty() && to == [Z::Battlefield] {
                    what = self.entry_group_filter(rd.rec, what);
                }
                let back = Trigger::looks_back(&from, &to);
                // The card itself going somewhere other than from the battlefield: a trigger
                // of the card in that zone (D-111's).
                if !back
                    && to != [Z::Battlefield]
                    && matches!(
                        what,
                        ObjFilter::This | ObjFilter::ThisOr(_) | ObjFilter::ThisMatching(_)
                    )
                {
                    self.block(format!("trig:{mode} about this card off the battlefield"));
                    return None;
                }
                Some(match (from.as_slice(), to.as_slice(), many) {
                    ([], [Z::Battlefield], false) => Trigger::Enters(what),
                    ([Z::Battlefield], [Z::Graveyard], false) => Trigger::Dies(what),
                    ([Z::Battlefield], [], false) => Trigger::Leaves(what),
                    _ => Trigger::ChangesZone {
                        from,
                        to,
                        what,
                        one_or_more: many,
                    },
                })
            }
            // CR 603.2c, 706.2. A trigger filtering the natural
            // result still receives the modified result of the roll.
            event @ ("RolledDie" | "RolledDieOnce") => {
                let who = match rd.get("ValidPlayer") {
                    None | Some("Player") => Who::Any,
                    Some("You") => Who::You,
                    Some("Opponent" | "Player.Opponent") => Who::Opponent,
                    _ => {
                        self.block("trig:RolledDie player");
                        return None;
                    }
                };
                if event == "RolledDieOnce" {
                    // D-1137. Bind the aggregate only for the explicit total.
                    // The usual highest-result binding remains distinct.
                    let total = rd
                        .rec
                        .get("Execute")
                        .and_then(|name| self.sub(name))
                        .and_then(|rec| rec.get("CounterNum"))
                        .and_then(|n| self.face.svars.get(n))
                        .is_some_and(|v| v == "TriggerCount$Result");
                    Some(if total {
                        Trigger::RolledDiceResult { who }
                    } else {
                        Trigger::RolledDice { who }
                    })
                } else {
                    use card_model::DieFilter;
                    let sides = match rd.get("ValidSides") {
                        None => None,
                        Some(s) => match s.parse::<u16>() {
                            Ok(n) if n > 0 => Some(n),
                            _ => {
                                self.block("trig:RolledDie sides");
                                return None;
                            }
                        },
                    };
                    let result = match rd.get("ValidResult") {
                        None => None,
                        Some("Highest") => Some(DieFilter::Highest),
                        Some(s) => {
                            let (c, n) = if let Ok(n) = s.parse::<u32>() {
                                (Cmp::Exactly, n)
                            } else {
                                self.compare(s)?
                            };
                            Some(DieFilter::Compare(c, n))
                        }
                    };
                    let natural = match rd.get("Natural") {
                        None => false,
                        Some("True") if result.is_some() => true,
                        _ => {
                            self.block("trig:RolledDie natural");
                            return None;
                        }
                    };
                    Some(Trigger::RolledDie {
                        who,
                        sides,
                        natural,
                        result,
                    })
                }
            }
            // CR 705.2. No-call flips do not generate wins or losses.
            "FlippedCoin" => {
                let who = match rd.get("ValidPlayer") {
                    None | Some("Player") => Who::Any,
                    Some("You") => Who::You,
                    Some("Opponent" | "Player.Opponent") => Who::Opponent,
                    _ => {
                        self.block("trig:FlippedCoin player");
                        return None;
                    }
                };
                let won = match rd.get("ValidResult") {
                    Some("Win") => true,
                    Some("Lose") => false,
                    _ => {
                        self.block("trig:FlippedCoin result");
                        return None;
                    }
                };
                Some(Trigger::FlippedCoin { who, won })
            }
            "Countered" => {
                if rd.get("ValidSA") != Some("Spell") {
                    self.block("trig:Countered requires a spell");
                    return None;
                }
                let by = match rd.get("ValidCause") {
                    Some("SpellAbility.YouCtrl") => Who::You,
                    Some("SpellAbility.OppCtrl") => Who::Opponent,
                    None => Who::Any,
                    Some(_) => {
                        self.block("trig:Countered cause");
                        return None;
                    }
                };
                let cast_by_you = match rd.get("ValidCard") {
                    None => false,
                    Some("Card.wasCastByYou") => true,
                    Some(_) => {
                        self.block("trig:Countered card");
                        return None;
                    }
                };
                Some(Trigger::SpellCountered { by, cast_by_you })
            }
            "SearchedLibrary" => {
                if rd.get("SearchOwnLibrary") != Some("True") {
                    self.block("trig:SearchedLibrary requires the player's own library");
                    return None;
                }
                let who = match rd.get("ValidPlayer") {
                    None | Some("Player") => Who::Any,
                    Some("You") => Who::You,
                    Some("Opponent" | "Player.Opponent") => Who::Opponent,
                    Some(other) => {
                        self.block(format!("trig:SearchedLibrary player {other}"));
                        return None;
                    }
                };
                Some(Trigger::SearchesOwnLibrary(who))
            }
            "AbilityCast"
                if rd.rec.get("ValidSA") == Some("Activated.Loyalty")
                    && rd.rec.get("ValidActivatingPlayer") == Some("You") =>
            {
                rd.get("ValidSA");
                rd.get("ValidActivatingPlayer");
                Some(Trigger::ActivateLoyalty)
            }
            "AbilityCast"
                if rd.rec.get("ValidSA") == Some("Activated.Ninjutsu")
                    && rd.rec.get("ValidActivatingPlayer") == Some("You") =>
            {
                rd.get("ValidSA");
                rd.get("ValidActivatingPlayer");
                Some(Trigger::ActivateNinjutsu)
            }
            "AbilityCast"
                if matches!(
                    rd.rec.get("ValidSA"),
                    Some("SpellAbility.!ManaAbility" | "Activated.!ManaAbility")
                ) && rd
                    .rec
                    .get("ValidCard")
                    .is_some_and(|s| s.contains(".inZoneBattlefield")) =>
            {
                rd.get("ValidSA");
                let by = match rd.get("ValidActivatingPlayer") {
                    Some("Opponent") => Who::Opponent,
                    Some("You") => Who::You,
                    _ => {
                        self.block("trig:AbilityCast player");
                        return None;
                    }
                };
                // CR 110.1. A permanent need not have a listed type.
                let filter = rd.get("ValidCard")?;
                if filter == "Permanent.inZoneBattlefield" {
                    return Some(Trigger::ActivateAnyPermanent(by));
                }
                let mut of = Vec::new();
                for item in filter.split(',') {
                    let ty = match item {
                        "Artifact.inZoneBattlefield" => CardType::Artifact,
                        "Creature.inZoneBattlefield" => CardType::Creature,
                        "Land.inZoneBattlefield" => CardType::Land,
                        _ => {
                            self.block("trig:AbilityCast permanent");
                            return None;
                        }
                    };
                    if !of.contains(&ty) {
                        of.push(ty);
                    }
                }
                Some(Trigger::ActivatePermanent { by, of })
            }
            "CommitCrime" => {
                let who = match rd.get("ValidPlayer") {
                    None | Some("Player") => Who::Any,
                    Some("You") => Who::You,
                    Some("Opponent" | "Player.Opponent") => Who::Opponent,
                    Some(other) => {
                        self.block(format!("trig:CommitCrime player {other}"));
                        return None;
                    }
                };
                Some(Trigger::CommitsCrime(who))
            }
            "Discover" => {
                let who = match rd.get("ValidPlayer") {
                    None | Some("Player") => Who::Any,
                    Some("You") => Who::You,
                    Some("Opponent" | "Player.Opponent") => Who::Opponent,
                    Some(other) => {
                        self.block(format!("trig:Discover player {other}"));
                        return None;
                    }
                };
                Some(Trigger::Discovers(who))
            }
            "Proliferate" if rd.rec.get("TriggerZones") == Some("Battlefield") => {
                let who = match rd.get("ValidPlayer") {
                    None | Some("Player") => Who::Any,
                    Some("You") => Who::You,
                    Some("Opponent" | "Player.Opponent") => Who::Opponent,
                    Some(other) => {
                        self.block(format!("trig:Proliferate player {other}"));
                        return None;
                    }
                };
                Some(Trigger::Proliferates(who))
            }
            // TriggerInvestigated tests the first action of that player this
            // turn, even if this ability didn't exist at the time (CR 608.2i).
            "Investigated" => {
                let who = match rd.get("ValidPlayer") {
                    None | Some("Player") => Who::Any,
                    Some("You") => Who::You,
                    Some("Opponent" | "Player.Opponent") => Who::Opponent,
                    Some(other) => {
                        self.block(format!("trig:Investigated player {other}"));
                        return None;
                    }
                };
                let first_only = match rd.get("FirstTime") {
                    None => false,
                    Some("True") => true,
                    Some(other) => {
                        self.block(format!(
                            "param:trig Investigated.FirstTime={}",
                            shape(other)
                        ));
                        return None;
                    }
                };
                Some(Trigger::Investigates { who, first_only })
            }
            // D-112: "whenever [who] create(s) a token" (Forge's TriggerTokenCreated: one run
            // for each token, `ValidPlayer$` the creator, `ValidToken$` the token) and
            // "… one or more tokens" (TriggerTokenCreatedOnce: one run for the tokens one
            // effect made, `ValidToken$` matched by any of them). `OnlyFirst$` ("for the
            // first time each turn") is not read.
            mode @ ("TokenCreated" | "TokenCreatedOnce") => {
                let many = mode == "TokenCreatedOnce";
                let by = match rd.get("ValidPlayer") {
                    None | Some("Player") => Some(Who::Any),
                    Some("You") => Some(Who::You),
                    Some("Opponent" | "Player.Opponent") => Some(Who::Opponent),
                    Some(other) => {
                        self.block(format!("trig:{mode} player {other}"));
                        None
                    }
                };
                let what = match rd.get("ValidToken") {
                    None => Some(ObjFilter::Matching(Selector::default())),
                    Some(f) => self.obj_filter(f),
                };
                let (mut by, mut what) = (by?, what?);
                if !matches!(what, ObjFilter::Matching(_)) {
                    self.block(format!("trig:{mode} about this object"));
                    return None;
                }
                // A token's owner is the player who created it (CR 111.2): "tokens you own"
                // are tokens you create.
                if let ObjFilter::Matching(sel) = &mut what
                    && by == Who::Any
                    && sel.owner != Who::Any
                {
                    by = std::mem::take(&mut sel.owner);
                }
                Some(Trigger::TokensCreated {
                    by,
                    what,
                    one_or_more: many,
                })
            }
            // D-476. A player event can occur without a bearer.
            "DungeonCompleted" if rd.get("ValidPlayer") == Some("You") => {
                Some(Trigger::DungeonCompleted)
            }
            "RingTemptsYou" => match (rd.get("ValidPlayer"), rd.get("ValidCard")) {
                (Some("You"), None) => Some(Trigger::RingTempted),
                (None, Some("Creature.YouCtrl")) => {
                    Some(Trigger::ChoosesRingBearer { other: false })
                }
                (None, Some("Creature.YouCtrl+Other")) => {
                    Some(Trigger::ChoosesRingBearer { other: true })
                }
                _ => {
                    self.block("trig:RingTemptsYou player or creature");
                    None
                }
            },
            "BecomeMonarch" => {
                let player = |v| match v {
                    "You" => Some(Who::You),
                    "Opponent" | "Player.Opponent" => Some(Who::Opponent),
                    "Player" => Some(Who::Any),
                    _ => None,
                };
                let Some(who) = player(rd.get("ValidPlayer").unwrap_or("Player")) else {
                    self.block("trig:BecomeMonarch player");
                    return None;
                };
                let began = match rd.get("BeginTurn") {
                    None => None,
                    Some(v) => {
                        let Some(w) = player(v) else {
                            self.block("trig:BecomeMonarch BeginTurn");
                            return None;
                        };
                        Some(w)
                    }
                };
                Some(Trigger::BecomesMonarch { who, began })
            }
            "Phase" => {
                if rd.rec.get("FirstUpkeep").is_some() {
                    if rd.get("FirstUpkeep") == Some("True")
                        && rd.get("ValidPlayer") == Some("Player.EnchantedBy")
                        && matches!(
                            self.enchant,
                            Some("Player" | "Opponent" | "Player.Opponent")
                        )
                        && rd.rec.get("TriggerZones") == Some("Battlefield")
                        && self.granting == 0
                        && !self.in_effect
                        && !self.in_delayed
                    {
                        return Some(Trigger::EnchantedFirstUpkeep);
                    }
                    self.block("trig:Phase unsupported first upkeep");
                    return None;
                }
                let step = match (rd.get("Phase"), rd.get("PhaseCount")) {
                    // CR 505.1a–b. Main2 names every postcombat
                    // main phase. PhaseCount counts occurrences.
                    (Some("Main"), Some("2")) => Some(TriggerStep::SecondMain),
                    (Some("EndCombat"), None)
                        if rd.rec.get("FirstCombat") == Some("True") && !self.in_delayed =>
                    {
                        rd.get("FirstCombat");
                        Some(TriggerStep::EndFirstCombat)
                    }
                    // D-1074. The delayed path splits the alternatives
                    // separately and uses its own lifetime.
                    (Some("Main1,Main2"), None) if !self.in_delayed => Some(TriggerStep::EachMain),
                    (Some(name), None) => phase_step(name),
                    _ => None,
                };
                if step.is_none() {
                    self.block(format!("trig:Phase {}", rd.rec.get("Phase").unwrap_or("?")));
                }
                let whose = match rd.get("ValidPlayer") {
                    None | Some("Player") => Some(Who::Any),
                    Some("You") => Some(Who::You),
                    // D-2350. CR 102.2, 806.1. Other players are
                    // opponents in all supported nonteam games.
                    Some("Opponent" | "Player.Opponent" | "Player.Other") => Some(Who::Opponent),
                    Some("You.descended")
                        if step == Some(TriggerStep::EndStep)
                            && rd.rec.get("TriggerZones") == Some("Battlefield")
                            && !self.in_effect
                            && !self.in_delayed
                            && self.permanent() =>
                    {
                        Some(Who::You)
                    }
                    Some(filter @ ("Player.EnchantedBy" | "Opponent.EnchantedBy"))
                        if matches!(
                            self.enchant,
                            Some("Player" | "Opponent" | "Player.Opponent")
                        ) && rd.rec.get("TriggerZones") == Some("Battlefield")
                            && self.granting == 0
                            && !self.in_effect
                            && !self.in_delayed =>
                    {
                        return Some(Trigger::EnchantedPlayerStep {
                            step: step?,
                            opponent: filter == "Opponent.EnchantedBy",
                        });
                    }
                    Some("Player.EnchantedController")
                        if step == Some(TriggerStep::Upkeep)
                            && self.enchant.is_some()
                            && self.granting == 0
                            && !self.in_effect =>
                    {
                        return Some(Trigger::EnchantedUpkeep);
                    }
                    Some(other) => {
                        self.block(format!("trig:Phase player {other}"));
                        None
                    }
                };
                Some(Trigger::BeginningOf {
                    step: step?,
                    whose: whose?,
                })
            }
            // CR 116.2a. The play supplies the player, even if
            // another player owns the card.
            "LandPlayed" => {
                let valid = rd.get("ValidCard").unwrap_or("Land");
                let mut land = if let Some(n) = valid
                    .strip_prefix("Land.")
                    .and_then(|s| s.strip_suffix("+YouCtrl"))
                    .and_then(play_type_minimum)
                {
                    Selector {
                        types: vec![CardType::Land],
                        controller: Who::You,
                        min_card_types: Some(n),
                        ..Selector::default()
                    }
                } else {
                    self.selector(valid)?
                };
                let mut by = std::mem::take(&mut land.controller);
                if land.types.is_empty() && !land.subtypes.is_empty() {
                    land.types.push(CardType::Land);
                }
                if !land.land_play_filter() {
                    self.block("trig:LandPlayed card");
                    return None;
                }
                if let Some(player) = rd.get("ValidActivatingPlayer") {
                    by = match player {
                        "You" if by != Who::Opponent => Who::You,
                        "Opponent" | "Player.Opponent" if by != Who::You => Who::Opponent,
                        "Player" => by,
                        _ => {
                            self.block("trig:LandPlayed ambiguous player");
                            return None;
                        }
                    };
                }
                let origin = rd.get("Origin").unwrap_or("Any");
                if origin == "Any" {
                    return Some(Trigger::PlaysLand {
                        by,
                        land,
                        from: None,
                    });
                }
                // D-1233. One play has one origin. Keep an explicit
                // list as disjoint alternatives of a single ability.
                // Ante is absent from our format (CR 407.1–2).
                let origins = origin
                    .strip_prefix("Ante,")
                    .filter(|s| *s == "Command,Exile,Graveyard,Library")
                    .unwrap_or(origin);
                let mut zones = Vec::new();
                for z in origins.split(',') {
                    match trigger_zone(z) {
                        Some(zone)
                            if !matches!(zone, AffectZone::Battlefield | AffectZone::Stack)
                                && !zones.contains(&zone) =>
                        {
                            zones.push(zone)
                        }
                        _ => {
                            self.block(format!("trig:LandPlayed origin {z}"));
                            return None;
                        }
                    }
                }
                let play = |from| Trigger::PlaysLand {
                    by,
                    land: land.clone(),
                    from: Some(from),
                };
                Some(match zones.as_slice() {
                    [zone] => play(*zone),
                    _ => Trigger::Any(zones.into_iter().map(play).collect()),
                })
            }
            // CR 115.9a. Number of announced targets, with no
            // tests on their types or their current legality.
            "SpellCast"
                if rd.rec.get("ValidSA") == Some("Spell.numTargets GE1")
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && !self.in_effect
                    && !self.in_delayed
                    && self.permanent() =>
            {
                rd.get("ValidSA");
                let by = match rd.get("ValidActivatingPlayer") {
                    Some("You") => Who::You,
                    Some("Opponent") => Who::Opponent,
                    None | Some("Player") => Who::Any,
                    _ => {
                        self.block("trig:unsupported caster for target count");
                        return None;
                    }
                };
                Some(Trigger::CastWithTargets(by))
            }
            "SpellCast"
                if rd.rec.get("ValidCard") == Some("Card.sharesCreatureTypeWith")
                    && rd.rec.get("ValidActivatingPlayer") == Some("You")
                    && !self.in_effect
                    && !self.in_delayed
                    && self.permanent() =>
            {
                rd.get("ValidActivatingPlayer");
                rd.get("ValidCard");
                Some(Trigger::CastSharingCreatureType)
            }
            "SpellCast"
                if rd.rec.get("ValidActivatingPlayer") == Some("Player.EnchantedBy")
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && matches!(
                        self.enchant,
                        Some("Player" | "Opponent" | "Player.Opponent")
                    )
                    && self.granting == 0
                    && !self.in_effect
                    && !self.in_delayed =>
            {
                rd.get("ValidActivatingPlayer");
                let noncreature = match rd.get("ValidCard") {
                    Some("Card.nonCreature") => true,
                    Some("Card") => false,
                    _ => {
                        self.block("trig:SpellCast enchanted player spell filter");
                        return None;
                    }
                };
                Some(Trigger::EnchantedPlayerCasts { noncreature })
            }
            // D-1344. A phase filter on the cast event, distinct
            // from an intervening condition checked at resolution.
            "SpellCast"
                if rd.rec.get("Phase") == Some("BeginCombat->EndCombat")
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && self.permanent()
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && rd.get("ValidActivatingPlayer") == Some("You")
                    && rd.get("ValidCard") == Some("Card") =>
            {
                rd.get("Phase");
                Some(Trigger::CastDuringCombat)
            }
            // D-440. Player.Active describes the actor, not a
            // turn restriction relative to this ability's controller.
            "SpellCast" if rd.rec.get("ValidActivatingPlayer") == Some("Opponent.!Active") => {
                rd.get("ValidActivatingPlayer");
                if rd.get("ValidCard") == Some("Card")
                    && !self.in_effect
                    && !self.in_delayed
                    && self.permanent()
                {
                    Some(Trigger::Cast {
                        by: Who::Opponent,
                        types: Vec::new(),
                        spells: Vec::new(),
                        nth: None,
                        copies: false,
                    })
                } else {
                    self.block("trig:SpellCast nonactive opponent needs all spells");
                    None
                }
            }
            "SpellCast" if rd.rec.get("ValidActivatingPlayer") == Some("Player.!Active") => {
                rd.get("ValidActivatingPlayer");
                if rd.get("ValidCard") == Some("Card") && !self.in_effect && self.permanent() {
                    Some(Trigger::OutsideOwnTurnCast)
                } else {
                    self.block("trig:SpellCast nonactive caster needs all spells");
                    None
                }
            }
            "SpellCast" if rd.rec.get("ValidActivatingPlayer") == Some("Player.Active") => {
                rd.get("ValidActivatingPlayer");
                if matches!(rd.get("ValidCard"), None | Some("Card"))
                    && let Some(n) = rd
                        .get("ActivatorThisTurnCast")
                        .and_then(|value| value.strip_prefix("EQ"))
                        .and_then(|s| s.parse::<u32>().ok())
                    && n > 0
                {
                    Some(Trigger::ActiveCast(n))
                } else {
                    self.block("trig:SpellCast active player requires an ordinal of all spells");
                    None
                }
            }
            "Drawn" if rd.rec.get("ValidPlayer") == Some("Player.Active") => {
                rd.get("ValidPlayer");
                if matches!(rd.get("ValidCard"), None | Some("Card"))
                    && let Some(n) = rd.get("Number").and_then(|s| s.parse::<u32>().ok())
                    && n > 0
                {
                    Some(Trigger::ActiveDraw(n))
                } else {
                    self.block("trig:Drawn active player requires an ordinal of all draws");
                    None
                }
            }
            "SpellCast"
                if rd.rec.get("ValidActivatingPlayer") == Some("Player.Chosen")
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && rd.rec.get("ValidCard") == Some("Card")
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0 =>
            {
                rd.get("ValidActivatingPlayer");
                rd.get("ValidCard");
                Some(Trigger::ChosenPlayerCasts)
            }
            "SpellCast" if rd.rec.get("ActivatorThisTurnCastEach").is_some() => {
                let kind = rd
                    .get("ValidCard")
                    .and_then(|s| s.strip_prefix("Instant,Sorcery,"))
                    .and_then(|s| s.strip_suffix(".!CastSaSource"))
                    .filter(|name| card_model::is_creature_type(name));
                if let Some(subtype) = kind
                    && rd.get("ActivatorThisTurnCastEach") == Some("EQ1")
                    && rd.get("ValidActivatingPlayer") == Some("You")
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                {
                    Some(Trigger::FirstCastOfEach {
                        subtype: subtype.into(),
                    })
                } else {
                    self.block("trig:unsupported first cast categories");
                    None
                }
            }
            // "Whenever you cast or copy …" (magecraft): Forge runs `SpellCastOrCopy` for a
            // spell cast and for a copy of a spell put on the stack (MagicStack.add), the
            // copy's controller as the activator.
            mode @ ("SpellCast" | "SpellCastOrCopy" | "SpellCopy") => {
                let copies = mode == "SpellCastOrCopy";
                // D-967. This asks Forge to prompt for the order even
                // when two triggers have the same description. CR 603.3b
                // already gives our controller that choice.
                if mode == "SpellCast" && rd.rec.get("OrderDuplicates") == Some("True") {
                    rd.get("OrderDuplicates");
                }
                let by = match rd.get("ValidActivatingPlayer") {
                    None | Some("Player") => Some(Who::Any),
                    Some("You") => Some(Who::You),
                    Some("Opponent" | "Player.Opponent" | "Player.Other") => Some(Who::Opponent),
                    Some(other) => {
                        self.block(format!("trig:SpellCast player {other}"));
                        None
                    }
                };
                if mode == "SpellCopy" {
                    if self.in_effect
                        || self.in_delayed
                        || self.granting != 0
                        || !self.permanent()
                        || rd.rec.get("TriggerZones") != Some("Battlefield")
                    {
                        self.block("trig:unsupported spell-copy source");
                        return None;
                    }
                    return by.map(Trigger::SpellCopied);
                }
                // CR 603.2, 607.2d. One event tests all mentioned
                // characteristics, never three independent triggers.
                if !copies
                    && !self.in_effect
                    && !self.in_delayed
                    && self.permanent()
                    && self.granting == 0
                    && by == Some(Who::Opponent)
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && let Some(
                        filter @ ("Card.cmcEQChosen"
                        | "Card.cmcEQChosen,Card.powerEQChosen,Card.toughnessEQChosen"),
                    ) = rd.rec.get("ValidCard")
                {
                    rd.get("ValidCard");
                    return Some(Trigger::OpponentCastChosenNumber {
                        include_stats: filter.contains(','),
                    });
                }
                // D-875. ValidSAonCard is relative to the caster.
                // A regular ownership test has that meaning only when
                // the caster must be the ability's controller.
                if !copies && !self.in_effect && !self.in_delayed && self.permanent() {
                    match (rd.rec.get("ValidCard"), rd.rec.get("ValidSAonCard"), by) {
                        (Some("Card"), Some("Spell.YouDontOwn"), Some(who)) => {
                            rd.get("ValidCard");
                            rd.get("ValidSAonCard");
                            return Some(Trigger::CastUnowned(who));
                        }
                        (Some("Card.YouDontOwn"), None, Some(Who::You)) => {
                            rd.get("ValidCard");
                            return Some(Trigger::CastUnowned(Who::You));
                        }
                        _ => {}
                    }
                }
                // CR 601.2i, 702.33d–e. A printed ability of the
                // spell itself triggers from the stack, once per cast.
                if !copies
                    && let Some(valid) = rd.rec.get("ValidCard")
                    && (matches!(
                        valid,
                        "Card.Self" | "Card.Self+kicked" | "Card.Self+!kicked"
                    ) || numbered_kicker(valid).is_some())
                {
                    rd.get("ValidCard");
                    if self.granting != 0
                        || self.in_effect
                        || self.face.types.iter().any(|t| t == "Land")
                        || !matches!(by, Some(Who::Any | Who::You))
                        || rd.rec.get("ActivationLimit").is_some()
                        || rd.rec.get("Secondary").is_some()
                    {
                        self.block("trig:SpellCast requires a printed trigger on this spell");
                        return None;
                    }
                    if valid == "Card.Self" {
                        if rd.rec.get("CheckSVar") == Some("CastSA>Count$xPaid")
                            && self.has_x_cost
                            && self.face.abilities.iter().any(|a| {
                                a.get("Cost").is_some_and(|text| {
                                    cost_tokens(text).contains(&"Sac<X/Creature>")
                                })
                            })
                        {
                            rd.get("CheckSVar");
                            return Some(Trigger::CastThisSacrificed);
                        }
                        return Some(Trigger::CastThis);
                    }
                    if let Some(needed) = numbered_kicker(valid) {
                        if !self.has_paired_kicker() {
                            self.block("trig:SpellCast unlinked numbered kicker");
                            return None;
                        }
                        return Some(Trigger::CastThisKicker(needed));
                    }
                    if !self.has_kicker() {
                        self.block("trig:SpellCast unlinked kicker");
                        return None;
                    }
                    return Some(Trigger::CastThisKicked(valid == "Card.Self+kicked"));
                }
                // Card types alone ("Creature", "Instant,Sorcery"), any "Card", or what the
                // spell has to be ("Card.nonCreature", "Spirit", "Card.MultiColor").
                let mut types = Vec::new();
                let mut spells: Vec<Selector> = Vec::new();
                let mut any = false;
                // CR 601.2a. A single noncreature spell's controller
                // at casting is its caster. Do not infer a caster
                // for a copy or broaden an alternative filter.
                let valid = rd.get("ValidCard").unwrap_or("Card");
                let (by, valid) = match (copies, by, valid) {
                    (false, Some(Who::Any | Who::You), "Card.nonCreature+YouCtrl") => {
                        (Some(Who::You), "Card.nonCreature")
                    }
                    (false, Some(Who::Any | Who::Opponent), "Card.nonCreature+OppCtrl") => {
                        (Some(Who::Opponent), "Card.nonCreature")
                    }
                    _ => (by, valid),
                };
                for word in valid.split(',') {
                    // D-2130. When alternatives use the same player
                    // counter threshold, bind that single comparison
                    // at the cast event for the union of those types.
                    if by == Some(Who::You)
                        && let Some((head, name)) = word.split_once(".cmcGT")
                        && let Some(ty) = card_type(head)
                        && self
                            .svar(name)
                            .is_some_and(|s| s.starts_with("Count$YourCounters"))
                        && let Some(
                            a @ Amount::PlayerCounters {
                                players: Who::You,
                                highest: false,
                                ..
                            },
                        ) = self.expr(name)
                    {
                        let test = card_model::ManaValueTest::GreaterThan(a);
                        if let [first] = spells.as_mut_slice()
                            && first.mana_value_test.as_deref() == Some(&test)
                        {
                            if !first.types.contains(&ty) {
                                first.types.push(ty);
                            }
                        } else {
                            spells.push(Selector {
                                types: vec![ty],
                                mana_value_test: Some(Box::new(test)),
                                ..Selector::default()
                            });
                        }
                        continue;
                    }
                    // CR 601.2a,i. The zone belongs to the spell's
                    // actual casting event. A copy has no such event.
                    if word == "Card.Legendary+wasCastFromYourHandByYou"
                        && !copies
                        && by == Some(Who::You)
                    {
                        spells.push(Selector {
                            supertypes: vec![Supertype::Legendary],
                            cast: Some(spell_event_origin("wasCastFromYourHandByYou")?),
                            ..Selector::default()
                        });
                        continue;
                    }
                    if let Some((kind, property)) = word.trim().split_once('.')
                        && let Some((test, bound)) = origin_with_value(property)
                    {
                        let selector = self.cast_zone_selector(kind, test, bound, by, copies)?;
                        spells.push(selector);
                        continue;
                    }
                    // CR 601.2a (2026-11-06): the caster controls the spell. A
                    // controller repeated on the same filter adds no restriction.
                    let word = word.trim();
                    let word = match (word.split_once('.'), by) {
                        (Some((kind, "YouCtrl")), Some(Who::You))
                        | (Some((kind, "OppCtrl")), Some(Who::Opponent))
                            if kind == "Card" || card_type(kind).is_some() =>
                        {
                            kind
                        }
                        _ => word,
                    };
                    if let Some(minimum) = word.strip_prefix("Card.").and_then(play_type_minimum) {
                        spells.push(Selector::played_spell_card(minimum));
                        continue;
                    }
                    match (word, card_type(word)) {
                        ("Card", _) => any = true,
                        ("Legendary", _) => spells.push(Selector {
                            supertypes: vec![Supertype::Legendary],
                            ..Selector::default()
                        }),
                        ("Card.Legendary+YouCtrl", _) if by == Some(Who::You) => {
                            spells.push(Selector {
                                supertypes: vec![Supertype::Legendary],
                                ..Selector::default()
                            })
                        }
                        (_, Some(t)) => types.push(t),
                        (w, None) => {
                            let saved = self.blockers.clone();
                            let mut alt = self.resolving_filter(|tx| tx.alt(w));
                            // CR 110.4b (2026-11-06). On the stack
                            // Permanent is a restriction, unlike on
                            // the battlefield.
                            if w.split('.').next() == Some("Permanent")
                                && let Some(Alt::Sel(s)) = &mut alt
                            {
                                s.not_types.extend([CardType::Instant, CardType::Sorcery]);
                            }
                            match alt {
                                // D-720, CR 400.7, 601.2a. A battlefield
                                // observer can never be that spell. Keep
                                // other zones and cast history out of this.
                                Some(Alt::Sel(mut s))
                                    if s.controller == Who::Any
                                        && s.other
                                        && !copies
                                        && !self.in_delayed
                                        && !self.in_effect
                                        && self.granting == 0
                                        && rd.rec.get("TriggerZones") == Some("Battlefield")
                                        && rd.rec.get("ActivatorThisTurnCast").is_none() =>
                                {
                                    s.other = false;
                                    spells.push(s)
                                }
                                // Whose spell it is, is `ValidActivatingPlayer$`.
                                Some(Alt::Sel(s)) if s.controller == Who::Any && !s.other => {
                                    spells.push(s)
                                }
                                _ => {
                                    self.blockers = saved;
                                    self.block(format!("trig:SpellCast card {}", shape(w)));
                                    return None;
                                }
                            }
                        }
                    }
                }
                // CR 603.2, 603.4. Bind this one comparison at the
                // event. A resolving or intervening test is different.
                if spells.iter().any(|s| s.resolving_mana_value().is_some())
                    && (copies
                        || self.in_delayed
                        || self.in_effect
                        || self.granting != 0
                        || any
                        || !types.is_empty()
                        || spells.len() != 1
                        || !spells[0].compares_cast_mana_value()
                        || rd.rec.get("ActivatorThisTurnCast").is_some()
                        || rd.rec.get("TargetsValid").is_some()
                        || self.oracle_says("if its mana value")
                        || self.oracle_says("if that spell's mana value"))
                {
                    self.block("trig:SpellCast unsupported mana value comparison");
                    return None;
                }
                if let Some(test) = spells.iter().find_map(|s| s.cast)
                    && (any || !types.is_empty() || spells.iter().any(|s| s.cast != Some(test)))
                {
                    self.block("trig:SpellCast different casting zones");
                    return None;
                }
                if any {
                    // "Card" among the alternatives: any spell.
                    types.clear();
                    spells.clear();
                }
                // D-2278. The same completed cast history supports
                // every spell after the first matching one.
                if rd.rec.get("ActivatorThisTurnCast") == Some("GT1")
                    && !copies
                    && !self.in_delayed
                    && !self.in_effect
                    && self.granting == 0
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && rd.rec.get("TargetsValid").is_none()
                    && types.len() <= 1
                    && spells.is_empty()
                {
                    rd.get("ActivatorThisTurnCast");
                    return Some(Trigger::CastAfterFirst {
                        by: by?,
                        kind: types.first().copied(),
                    });
                }
                // "… their first noncreature spell each turn" (Forge's TriggerSpellCast:
                // the spells matching `ValidCard$` the caster cast this turn, this one
                // included, compared; only `EQ<n>` is compiled).
                let nth = match rd.get("ActivatorThisTurnCast") {
                    None => Some(None),
                    Some(_) if copies => {
                        self.block("param:trig SpellCastOrCopy.ActivatorThisTurnCast");
                        None
                    }
                    Some(c) => match c.strip_prefix("EQ").and_then(|n| n.parse::<u32>().ok()) {
                        Some(n) if n > 0 => Some(Some(n)),
                        _ => {
                            self.block(format!(
                                "param:trig SpellCast.ActivatorThisTurnCast {}",
                                shape(c)
                            ));
                            None
                        }
                    },
                };
                if let Some(text) = rd.get("TargetsValid") {
                    // A copy's targets can still change (CR 707.10c). The caster's
                    // history counts kinds of spells, not what each targeted (D-080).
                    if copies || nth?.is_some() {
                        self.block(format!(
                            "param:trig {mode}.TargetsValid with copy or cast count"
                        ));
                        return None;
                    }
                    // An intervening “if” would also need to recheck on resolution.
                    if self.oracle_says("if it targets")
                        || self.oracle_says("if that spell targets")
                    {
                        self.block("trig:SpellCast if it targets");
                        return None;
                    }
                    let only = match rd.get("IsSingleTarget") {
                        None => false,
                        Some("True") => true,
                        Some(_) => {
                            self.block("param:trig SpellCast.IsSingleTarget");
                            return None;
                        }
                    };
                    let targets = text
                        .split(',')
                        .map(|w| self.cast_target(w.trim()))
                        .collect::<Option<Vec<_>>>()?;
                    return Some(Trigger::CastTargeting {
                        by: by?,
                        types,
                        spells,
                        targets,
                        only,
                    });
                }
                Some(Trigger::Cast {
                    by: by?,
                    types,
                    spells,
                    nth: nth?,
                    copies,
                })
            }
            "BecomesTarget"
                if rd.rec.get("ValidSource") == Some("Ability.YouCtrl")
                    && rd.rec.get("ValidTarget") == Some("Player,Permanent")
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && rd.rec.get("Valiant").is_none()
                    && rd.rec.get("FirstTime").is_none() =>
            {
                rd.get("ValidSource");
                rd.get("ValidTarget");
                Some(Trigger::YourAbilityTargetsPlayerOrPermanent)
            }
            "BecomesTargetOnce"
                if rd.get("ValidSource") == Some("Activated")
                    && rd.get("ValidTarget") == Some("Creature.YouCtrl+inZoneBattlefield")
                    && rd.rec.get("TriggerZones") == Some("Battlefield") =>
            {
                Some(Trigger::CreaturesTargetedByActivation)
            }
            // "Whenever this permanent becomes the target of a spell or ability [an opponent
            // controls]" (Forge's TriggerBecomesTarget: `ValidSource$` is the spell or
            // ability, `ValidTarget$` what it targets).
            "BecomesTarget" => {
                // D-1491. Check the spell branch on the stack and
                // keep the creature branch on the battlefield.
                if rd.rec.get("ValidTarget")
                    == Some("Creature.YouCtrl+inZoneBattlefield,Spell.Creature+YouCtrl")
                    && rd.rec.get("ValidSource") == Some("SpellAbility.OppCtrl")
                    && rd.rec.get("FirstTime").is_none()
                    && rd.rec.get("Valiant").is_none()
                {
                    rd.get("ValidSource");
                    rd.get("ValidTarget");
                    return Some(Trigger::OpponentTargetsCreatureOrSpell);
                }
                // D-1078. This use of TriggeredSourceSA concerns
                // the targeting stack object, not TriggeredTarget.
                if rd.rec.get("ValidSource") == Some("SpellAbility.OppCtrl")
                    && rd.rec.get("FirstTime").is_none()
                    && rd.rec.get("Valiant").is_none()
                    && let Some(filter) = rd
                        .rec
                        .get("ValidTarget")
                        .and_then(|v| v.strip_suffix("+inZoneBattlefield"))
                    && let Some((what, also_you)) = (match filter {
                        "You,Permanent.YouCtrl" => Some(("Permanent.YouCtrl", true)),
                        "You,Permanent.YouCtrl+Other" => Some(("Permanent.YouCtrl+Other", true)),
                        f if f
                            .strip_prefix("Creature.")
                            .and_then(|q| q.strip_suffix("+YouCtrl"))
                            .is_some_and(card_model::is_creature_type) =>
                        {
                            Some((f, false))
                        }
                        _ => None,
                    })
                {
                    rd.get("ValidSource");
                    rd.get("ValidTarget");
                    return Some(Trigger::OpponentTargets {
                        what: self.obj_filter(what)?,
                        also_you,
                    });
                }
                let target = match rd.get("ValidTarget") {
                    Some("Card.Self") => None,
                    Some("Creature.inZoneBattlefield+YouCtrl") => {
                        Some(self.obj_filter("Creature.YouCtrl")?)
                    }
                    // D-2137. The zone and controller tests commute.
                    Some(f)
                        if let Some(kind) = f.strip_suffix(".inZoneBattlefield+YouCtrl")
                            && card_model::is_creature_type(kind) =>
                    {
                        Some(self.obj_filter(&format!("{kind}.YouCtrl"))?)
                    }
                    // D-1077. A subtype alone includes kindred permanents.
                    Some(f)
                        if f.strip_suffix(".YouCtrl+inZoneBattlefield")
                            .is_some_and(card_model::is_creature_type) =>
                    {
                        Some(self.obj_filter(f.strip_suffix("+inZoneBattlefield")?)?)
                    }
                    Some(
                        f @ ("Creature.YouCtrl+inZoneBattlefield"
                        | "Permanent.YouCtrl+inZoneBattlefield"
                        | "Creature.OppCtrl+inZoneBattlefield"
                        | "Creature.Other+YouCtrl+inZoneBattlefield"
                        | "Creature.YouCtrl+counters_GE1_P1P1"
                        | "Creature.YouCtrl+counters_GE1_P1P1+inZoneBattlefield"),
                    ) => Some(self.obj_filter(f.strip_suffix("+inZoneBattlefield").unwrap_or(f))?),
                    other => {
                        self.block(format!(
                            "trig:BecomesTarget target {}",
                            shape(other.unwrap_or("?"))
                        ));
                        return None;
                    }
                };
                // D-1773. FirstTime counts every spell and ability.
                // Valiant counts the controller's spells and abilities.
                if target.is_none() {
                    match (
                        rd.rec.get("FirstTime"),
                        rd.rec.get("Valiant"),
                        rd.rec.get("ValidSource"),
                    ) {
                        (Some("True"), None, None | Some("SpellAbility")) => {
                            rd.get("FirstTime");
                            rd.get("ValidSource");
                            return Some(Trigger::FirstTargetThisTurn { valiant: false });
                        }
                        (None, Some("True"), Some("SpellAbility.YouCtrl")) => {
                            rd.get("Valiant");
                            rd.get("ValidSource");
                            return Some(Trigger::FirstTargetThisTurn { valiant: true });
                        }
                        _ => {}
                    }
                }
                for k in ["FirstTime", "Valiant"] {
                    if rd.rec.get(k).is_some() {
                        self.block(format!("param:trig BecomesTarget.{k}"));
                        return None;
                    }
                }
                use card_model::TargetingSource;
                if let Some(what) = target.as_ref()
                    && rd.rec.get("ValidSource") == Some("Instant,Sorcery")
                {
                    rd.get("ValidSource");
                    return Some(Trigger::PermanentTargeted {
                        what: what.clone(),
                        by: Who::Any,
                        source: TargetingSource::InstantOrSorcery,
                    });
                }
                let (by, only_spells) = match rd.get("ValidSource") {
                    None | Some("Card" | "Card,Emblem" | "SpellAbility") => (Who::Any, false),
                    Some(
                        "SpellAbility.OppCtrl" | "Card.OppCtrl,Emblem.OppCtrl" | "Card.OppCtrl",
                    ) => (Who::Opponent, false),
                    Some("Spell") => (Who::Any, true),
                    Some("Spell.OppCtrl") => (Who::Opponent, true),
                    Some("Spell.YouCtrl") => (Who::You, true),
                    Some("SpellAbility.YouCtrl") => (Who::You, false),
                    Some(other) => {
                        self.block(format!("trig:BecomesTarget source {}", shape(other)));
                        return None;
                    }
                };
                match target {
                    None => Some(Trigger::BecomesTarget { by, only_spells }),
                    Some(what) => Some(Trigger::PermanentTargeted {
                        what,
                        by,
                        source: if only_spells {
                            TargetingSource::Spell
                        } else {
                            TargetingSource::SpellOrAbility
                        },
                    }),
                }
            }
            "Attacks" if rd.rec.get("ValidCard") == Some("Card.Self+IsSaddled") => {
                rd.get("ValidCard");
                Some(Trigger::AttacksWhen {
                    attacker: ObjFilter::This,
                    check: Box::new(AttackCheck::Saddled),
                })
            }
            "Attacks" if rd.rec.get("ValidCard") == Some("Creature.IsGoaded") => {
                rd.get("ValidCard");
                Some(Trigger::AttacksWhen {
                    attacker: self.combatant_filter("Creature")?,
                    check: Box::new(AttackCheck::Goaded),
                })
            }
            "Attacks" => {
                // D-1513. Consume the redundant counts only on the
                // single-target fight by this attacking creature.
                if rd.rec.get("ValidCard") == Some("Card.Self")
                    && rd.rec.get("TargetMin") == Some("1")
                    && rd.rec.get("TargetMax") == Some("1")
                    && let Some(key) = rd.rec.get("Execute")
                    && self.records.iter().any(|(name, r)| {
                        name == key
                            && require_fields(
                                r,
                                &[
                                    ("DB", "Fight"),
                                    ("Defined", "Self"),
                                    ("ValidTgts", "Creature.DefenderCtrl"),
                                ],
                            )
                            .is_some()
                    })
                {
                    rd.get("TargetMin");
                    rd.get("TargetMax");
                }
                // D-968. TriggerAttacks checks the attacker. The source
                // filter belongs to the paired BecomesTarget event.
                if rd.rec.get("ValidCard") == Some("Card.Self")
                    && rd.rec.get("ValidSource") == Some("Card.OppCtrl")
                    && let Some(exec) = rd.rec.get("Execute")
                    && self.face.triggers.iter().any(|t| {
                        t.get("Mode") == Some("BecomesTarget")
                            && t.get("ValidTarget") == Some("Card.Self")
                            && t.get("ValidSource") == Some("Spell.OppCtrl")
                            && t.get("Execute") == Some(exec)
                            && t.get("Secondary") == Some("True")
                    })
                {
                    rd.get("ValidSource");
                }
                let filter = match rd.get("ValidCard") {
                    // D-2415. One declaration supplies one attacking
                    // object, even when an Equipment watches two roles.
                    Some("Card.Self,Creature.EquippedBy" | "Creature.EquippedBy,Card.Self")
                        if self.equipment
                            && self.granting == 0
                            && !self.in_effect
                            && !self.in_delayed =>
                    {
                        Some(ObjFilter::this_or_equipped())
                    }
                    Some(f) if let Some(s) = Self::mana_creature_filter(f) => {
                        Some(ObjFilter::Matching(s))
                    }
                    Some(f) => self.combatant_filter(f),
                    None => None,
                };
                if rd.rec.get("FirstAttack").is_some() || rd.rec.get("FirstCombat").is_some() {
                    let check = match (
                        rd.get("FirstAttack"),
                        rd.get("FirstCombat"),
                        rd.get("Alone"),
                    ) {
                        (Some("True"), None, None) => AttackCheck::FirstAttack,
                        (None, Some("True"), alone) => AttackCheck::FirstCombat {
                            alone: alone.is_some(),
                        },
                        _ => {
                            self.block("trig:Attacks first qualification");
                            return None;
                        }
                    };
                    return Some(Trigger::AttacksWhen {
                        attacker: filter?,
                        check: Box::new(check),
                    });
                }
                if let Some(target) = rd.get("Attacked") {
                    return Some(Trigger::AttacksWhen {
                        attacker: filter?,
                        check: Box::new(AttackCheck::Against(self.attacked(target)?)),
                    });
                }
                // "Attacks alone" (CR 506.5): Forge only tests that the key is there.
                match rd.get("Alone") {
                    None => filter.map(Trigger::Attacks),
                    Some(_) => filter.map(Trigger::AttacksAlone),
                }
            }
            // CR 615.6–7. The event is prevention itself, including
            // prevention from another ability or replacement.
            "DamagePreventedOnce"
                if self.permanent()
                    && self.granting == 0
                    && !self.in_effect
                    && !self.in_delayed
                    && rd.get("ValidTarget") == Some("You") =>
            {
                Some(Trigger::DamagePreventedToYou)
            }
            // CR 120.9, 603.2c. A source is not restricted to
            // permanents. Preserve each source and player separately.
            "DamageDone"
                if self.permanent()
                    && !self.in_effect
                    && self.granting == 0
                    && matches!(
                        rd.rec.get("ValidSource"),
                        Some(
                            "Card.YouCtrl,Emblem.YouCtrl"
                                | "Card.Other+YouCtrl,Emblem.YouCtrl"
                                | "Card.OppCtrl,Emblem.OppCtrl"
                                | "Card,Emblem"
                        )
                    )
                    && matches!(
                        rd.rec.get("ValidTarget"),
                        Some(
                            "Player"
                                | "You"
                                | "Opponent"
                                | "Player.Opponent"
                                | "Player,Permanent"
                                | "Permanent,Player"
                        )
                    ) =>
            {
                let (by, other) = match rd.get("ValidSource")? {
                    "Card.YouCtrl,Emblem.YouCtrl" => (Who::You, false),
                    "Card.Other+YouCtrl,Emblem.YouCtrl" => (Who::You, true),
                    "Card.OppCtrl,Emblem.OppCtrl" => (Who::Opponent, false),
                    _ => (Who::Any, false),
                };
                let to = match rd.get("ValidTarget")? {
                    "You" => Some(Who::You),
                    "Opponent" | "Player.Opponent" => Some(Who::Opponent),
                    "Player" => Some(Who::Any),
                    _ => None,
                };
                let combat = match rd.get("CombatDamage") {
                    None => None,
                    Some("True") => Some(true),
                    Some("False") => Some(false),
                    Some(_) => {
                        self.block("param:trig DamageDone.CombatDamage value");
                        return None;
                    }
                };
                let amount = match rd.get("DamageAmount") {
                    Some(n) => Some(self.compare(n)?),
                    None => None,
                };
                // D-1868. "That player" identifies the opponent in
                // the event. "That source's controller" instead asks
                // on resolution (D-1337).
                if by == Who::Opponent
                    && to == Some(Who::You)
                    && combat.is_none()
                    && amount.is_none()
                    && self.oracle_says("deals damage to you, that player ")
                    && let Some(name) = rd.rec.get("Execute")
                    && self.records.iter().any(|(key, body)| {
                        key == name && body.get("Defined") == Some("TriggeredSourceController")
                    })
                {
                    return Some(Trigger::OpponentDealsDamageToYou);
                }
                // CR 603.2c. An unrestricted source filter can also
                // encode "an opponent is dealt noncombat damage".
                // Require both the card and the trigger to say so.
                if by == Who::Any
                    && to == Some(Who::Opponent)
                    && combat == Some(false)
                    && amount.is_none()
                    && self.oracle_says("an opponent is dealt noncombat damage")
                    && rd
                        .rec
                        .get("TriggerDescription")
                        .is_some_and(|s| s.contains("an opponent is dealt noncombat damage"))
                {
                    return Some(Trigger::Damage {
                        by: None,
                        to: DamageTo::Player(Who::Opponent),
                        combat,
                        per: DamagePer::Recipient,
                    });
                }
                Some(Trigger::SourceDamage {
                    by,
                    other,
                    to,
                    combat,
                    amount,
                })
            }
            // D-1086. One trigger across all qualifying recipients.
            // Forge distinguishes creature filters from permanents
            // with a subtype (which can include noncreature Kindred).
            "DamageAll" => {
                use card_model::{CreatureType, GroupDealer};
                let combat = match rd.get("CombatDamage") {
                    None => None,
                    Some("True") => Some(true),
                    Some("False") => Some(false),
                    Some(_) => {
                        self.block("trig:DamageAll combat flag");
                        return None;
                    }
                };
                let by = match rd.get("ValidSource") {
                    None => GroupDealer::Any,
                    Some("Creature.YouCtrl") => GroupDealer::YourCreatures(None),
                    Some("Creature.OppCtrl")
                        if combat == Some(true)
                            && rd.rec.get("ValidTarget") == Some("Opponent")
                            && !self.in_effect
                            && !self.in_delayed =>
                    {
                        GroupDealer::OpponentsCreatures
                    }
                    Some(f)
                        if let Some(kind) = f
                            .strip_prefix("Creature.")
                            .and_then(|s| s.strip_suffix("+YouCtrl"))
                            .and_then(CreatureType::named) =>
                    {
                        GroupDealer::YourCreatures(Some(kind))
                    }
                    Some(f)
                        if let Some(kind) =
                            f.strip_prefix("Creature.").and_then(CreatureType::named) =>
                    {
                        GroupDealer::CreaturesOfType(kind)
                    }
                    Some(f)
                        if let Some(kind) = f
                            .strip_suffix(".YouCtrl+inZoneBattlefield")
                            .and_then(CreatureType::named) =>
                    {
                        GroupDealer::YourPermanents(kind)
                    }
                    _ => {
                        self.block("trig:DamageAll source filter");
                        return None;
                    }
                };
                let opponents_only = match rd.get("ValidTarget") {
                    Some("Opponent" | "Player.Opponent") => true,
                    Some("Player") => false,
                    _ => {
                        self.block("trig:DamageAll player filter");
                        return None;
                    }
                };
                Some(Trigger::PlayersDamaged {
                    by,
                    opponents_only,
                    combat,
                })
            }
            // D-1634. Compare the total dealt to each recipient (CR 120.10).
            mode @ ("ExcessDamage" | "ExcessDamageAll") => {
                let together = mode == "ExcessDamageAll";
                let what = match rd.get("ValidTarget") {
                    Some("Creature.OppCtrl") => vec![CardType::Creature],
                    Some("Creature.OppCtrl,Planeswalker.OppCtrl") if !together => {
                        vec![CardType::Creature, CardType::Planeswalker]
                    }
                    _ => {
                        self.block("trig:unsupported excess damage recipient");
                        return None;
                    }
                };
                if rd.get("CombatDamage") != Some("False")
                    || self.granting != 0
                    || self.in_effect
                    || self.in_delayed
                    || !self.permanent()
                {
                    self.block("trig:expected excess noncombat damage");
                    return None;
                }
                Some(Trigger::Damage {
                    by: None,
                    to: DamageTo::Permanent(ObjFilter::Matching(Selector {
                        types: what,
                        controller: Who::Opponent,
                        ..Default::default()
                    })),
                    combat: Some(false),
                    per: DamagePer::Excess { together },
                })
            }
            // D-2806. A source can be a resolving spell, so a
            // permanent color selector would miss qualifying damage.
            "DamageDealtOnce"
                if matches!(
                    rd.rec.get("ValidTarget"),
                    Some("Player,Permanent" | "Permanent,Player")
                ) && let Some(c) = rd
                    .rec
                    .get("ValidSource")
                    .and_then(|s| s.strip_prefix("Card."))
                    .and_then(|s| s.strip_suffix("Source+YouCtrl"))
                    .and_then(super::color) =>
            {
                rd.get("ValidSource");
                rd.get("ValidTarget");
                Some(Trigger::ControlledSourceDamage(c))
            }
            // Damage being dealt (CR 120). `DamageDone`: once for each source and
            // recipient; `DamageDoneOnce`: once for each recipient ("is dealt damage",
            // "one or more creatures deal damage"); `DamageDealtOnce`: once for each
            // source ("deals damage").
            mode @ ("DamageDone" | "DamageDoneOnce" | "DamageDealtOnce") => {
                let by = match rd.get("ValidSource") {
                    None => Some(None),
                    Some("Creature.hadToAttackThisCombat")
                        if rd.rec.get("CombatDamage") == Some("True") =>
                    {
                        Some(Some(ObjFilter::Matching(Selector {
                            types: vec![CardType::Creature],
                            combat_relation: Some(card_model::CombatRelation::RequiredToAttack),
                            ..Default::default()
                        })))
                    }
                    Some("Card.Self,Creature.EquippedBy")
                        if mode == "DamageDone"
                            && self.equipment
                            && self.granting == 0
                            && !self.in_effect
                            && !self.in_delayed
                            && rd.rec.get("CombatDamage") == Some("True")
                            && rd.rec.get("ValidTarget") == Some("Player") =>
                    {
                        Some(Some(ObjFilter::this_or_equipped()))
                    }
                    Some(f)
                        if rd.rec.get("CombatDamage") == Some("True")
                            && f.starts_with("Card.Self+counters_") =>
                    {
                        self.damage_self_counters(f).map(Some)
                    }
                    // Damage triggers use object_hit for permanents. A spell
                    // on the stack is not one, even when a union is expressible.
                    Some(f)
                        if f.split(',').any(|a| {
                            matches!(a.trim().split('.').next(), Some("Instant" | "Sorcery"))
                        }) =>
                    {
                        self.block("trig:damage by a spell");
                        None
                    }
                    Some(f) => self.obj_filter(f).map(Some),
                };
                let to = match rd.get("ValidTarget") {
                    None => Some(DamageTo::Anything),
                    // D-1164. live_condition verifies the wording of
                    // both descriptions before admitting this case.
                    Some("Player")
                        if mode == "DamageDoneOnce"
                            && rd.rec.get("CombatDamage") == Some("True")
                            && rd.rec.get("ValidSource") == Some("Creature.YouCtrl")
                            && rd
                                .rec
                                .get("CheckSVar")
                                .and_then(|key| self.face.svars.get(key))
                                .map(String::as_str)
                                == Some("TriggeredTarget$LifeLostThisTurn") =>
                    {
                        Some(DamageTo::Player(Who::Opponent))
                    }
                    Some("Player") => Some(DamageTo::Player(Who::Any)),
                    Some("Player.EnchantedBy")
                        if (mode == "DamageDoneOnce"
                            || mode == "DamageDone"
                                && rd.rec.get("CombatDamage") == Some("True")
                                && rd.rec.get("ValidSource") == Some("Creature"))
                            && matches!(
                                self.enchant,
                                Some("Player" | "Opponent" | "Player.Opponent")
                            )
                            && rd.rec.get("TriggerZones") == Some("Battlefield")
                            && self.granting == 0
                            && !self.in_effect
                            && !self.in_delayed =>
                    {
                        Some(DamageTo::EnchantedPlayer)
                    }
                    Some("Player.withMoreLandsThanYou")
                        if mode == "DamageDone"
                            && rd.rec.get("CombatDamage") == Some("True")
                            && rd.rec.get("ValidSource") == Some("Card.Self") =>
                    {
                        Some(DamageTo::PlayerWithMoreLands)
                    }
                    Some("You") => Some(DamageTo::Player(Who::You)),
                    Some("Player.IsRemembered")
                        if mode == "DamageDone"
                            && self.in_effect
                            && self.granting == 1
                            && rd.rec.get("CombatDamage") == Some("True") =>
                    {
                        Some(DamageTo::RememberedPlayer)
                    }
                    // Some scripts use the narrower opponent filter
                    // even when their own description and the card both
                    // say a player. Require both, for this trigger alone.
                    Some("Player.Opponent")
                        if mode == "DamageDone"
                            && rd.rec.get("ValidSource") == Some("Card.Self")
                            && rd.rec.get("CombatDamage") == Some("True")
                            && rd.rec.get("TriggerDescription").is_some_and(|s| {
                                s.contains("deals combat damage to a player,")
                            })
                            && self.oracle_says("deals combat damage to a player,")
                            && !self.oracle_says("deals combat damage to an opponent") =>
                    {
                        Some(DamageTo::Player(Who::Any))
                    }
                    Some("Opponent" | "Player.Opponent") => Some(DamageTo::Player(Who::Opponent)),
                    // CR 120.3. A single damage trigger can cover
                    // a player or one of several permanent types.
                    // Keep both alternatives in one predicate. The
                    // trigger cannot assume a player for its recipient.
                    Some(
                        f @ ("Player,Planeswalker"
                        | "Planeswalker,Player"
                        | "Player,Battle"
                        | "Battle,Player"
                        | "Player,Creature"
                        | "Creature,Player"
                        | "Player,Permanent"
                        | "Permanent,Player"),
                    ) => self.damage_recipient(f),
                    Some(f) => self.obj_filter(f).map(DamageTo::Permanent),
                };
                let combat = match rd.get("CombatDamage") {
                    None => Some(None),
                    Some("True") => Some(Some(true)),
                    Some("False") => Some(Some(false)),
                    Some(_) => {
                        self.block("param:trig DamageDone.CombatDamage value");
                        None
                    }
                };
                let per = match mode {
                    "DamageDone" => DamagePer::Each,
                    "DamageDoneOnce"
                        if rd.rec.get("CombatDamage") == Some("True")
                            && rd.rec.get("ValidTarget") == Some("You")
                            && rd.rec.get("ValidSource") == Some("Creature.OppCtrl")
                            && rd.rec.get("Execute").is_some_and(|exec| {
                                self.records.iter().any(|(name, r)| {
                                    name == exec
                                        && r.get("Defined") == Some("TriggeredAttackingPlayer")
                                })
                            }) =>
                    {
                        DamagePer::SourceController
                    }
                    "DamageDoneOnce" => DamagePer::Recipient,
                    _ => DamagePer::Source,
                };
                Some(Trigger::Damage {
                    by: by?,
                    to: to?,
                    combat: combat?,
                    per,
                })
            }
            // "Whenever you attack [with N or more creatures]" (CR 508.1).
            // D-680. Count only the creatures actually declared
            // against this player, independent of later departures.
            "AttackersDeclaredOneTarget"
                if rd.rec.get("AttackedTarget") == Some("You")
                    && rd.rec.get("AttackingPlayer") == Some("Player")
                    && rd.rec.get("ValidAttackers").is_none() =>
            {
                rd.get("AttackedTarget");
                rd.get("AttackingPlayer");
                Some(Trigger::PlayerAttacksWhen {
                    by: Who::Any,
                    check: Box::new(card_model::AttackCheck::Against(
                        card_model::Attacked::Player(Who::You),
                    )),
                })
            }
            // D-1087. A player and each of their planeswalkers
            // represent distinct attack destinations.
            "AttackersDeclaredOneTarget"
                if rd.rec.get("AttackedTarget") == Some("Opponent,Planeswalker.OppCtrl") =>
            {
                rd.get("AttackedTarget");
                Some(Trigger::OpponentOrWalkerAttacked)
            }
            "AttackersDeclaredOneTarget"
                if rd.rec.get("AttackedTarget") == Some("Opponent")
                    && rd.rec.get("ValidAttackers") == Some("Creature") =>
            {
                rd.get("AttackedTarget");
                rd.get("ValidAttackers");
                Some(Trigger::OpponentAttacked(Who::Any))
            }
            // D-616. One group per attacked player. The player
            // attacking is fixed by control of the matching creatures.
            "AttackersDeclaredOneTarget"
                if matches!(
                    rd.rec.get("AttackedTarget"),
                    Some("Opponent" | "Opponent.lifeGTX")
                ) && rd.rec.get("ValidAttackers").is_none() =>
            {
                rd.get("AttackedTarget");
                let by = match rd.get("AttackingPlayer") {
                    None | Some("Player") => Who::Any,
                    Some("Player.Opponent" | "Opponent") => Who::Opponent,
                    Some("You") => Who::You,
                    _ => {
                        self.block("trig:attacking player restriction");
                        return None;
                    }
                };
                Some(Trigger::OpponentAttacked(by))
            }
            "AttackersDeclaredOneTarget" => {
                if !matches!(rd.get("AttackedTarget"), Some("Player" | "Opponent"))
                    || !matches!(rd.get("AttackingPlayer"), None | Some("You"))
                {
                    self.block("trig:AttackersDeclaredOneTarget direct player attack by you");
                    return None;
                }
                let Some(filter) = rd.get("ValidAttackers") else {
                    self.block("trig:AttackersDeclaredOneTarget needs creatures you control");
                    return None;
                };
                let with = if let Some(except) = filter.strip_prefix("Creature.YouCtrl+!")
                    && self.known.subtypes.contains(except)
                {
                    Selector {
                        types: vec![CardType::Creature],
                        controller: Who::You,
                        not_subtypes: vec![except.to_string()],
                        ..Selector::default()
                    }
                } else if let Some(subtype) = filter.strip_suffix(".YouCtrl")
                    && self.known.subtypes.contains(subtype)
                {
                    Selector {
                        types: vec![CardType::Creature],
                        controller: Who::You,
                        subtypes: vec![subtype.to_string()],
                        ..Selector::default()
                    }
                } else {
                    self.selector(filter)?
                };
                if with.controller != Who::You || with.types != [CardType::Creature] {
                    self.block("trig:AttackersDeclaredOneTarget needs creatures you control");
                    return None;
                }
                let at_least = match rd.get("ValidAttackersAmount") {
                    None => 1,
                    Some(c) => match self.compare(c)? {
                        (Cmp::AtLeast, n @ 1..) => n,
                        _ => {
                            self.block("trig:AttackersDeclaredOneTarget positive minimum");
                            return None;
                        }
                    },
                };
                Some(Trigger::AttackEachPlayer { with, at_least })
            }
            "AttackersDeclared" => {
                if matches!(self.enchant, Some("Opponent" | "Player.Opponent"))
                    && self.granting == 0
                    && !self.in_effect
                    && !self.in_delayed
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                {
                    let by = match (rd.rec.get("AttackingPlayer"), rd.rec.get("AttackedTarget")) {
                        (
                            Some("You"),
                            Some("Player.EnchantedBy,Planeswalker.EnchantedPlayerCtrl"),
                        ) => Some(Who::You),
                        (Some("Player.EnchantedBy"), Some("You,Planeswalker.YouCtrl")) => {
                            Some(Who::Opponent)
                        }
                        _ => None,
                    };
                    if let Some(by) = by {
                        rd.get("AttackingPlayer");
                        rd.get("AttackedTarget");
                        return Some(Trigger::PlayerAttacksWhen {
                            by,
                            check: Box::new(AttackCheck::BetweenAuraPlayers),
                        });
                    }
                }
                let by = match rd.get("AttackingPlayer") {
                    None | Some("Player") => Some(Who::Any),
                    Some("You") => Some(Who::You),
                    Some("Opponent" | "Player.Opponent" | "Player.Other") => Some(Who::Opponent),
                    Some(other) => {
                        self.block(format!("trig:AttackersDeclared player {other}"));
                        None
                    }
                };
                if let Some(first) = rd.get("FirstCombat") {
                    if first != "True" || by != Some(Who::You) {
                        self.block("trig:AttackersDeclared first combat");
                        return None;
                    }
                    return Some(Trigger::PlayerAttacksWhen {
                        by: Who::You,
                        check: Box::new(AttackCheck::FirstCombat { alone: false }),
                    });
                }
                if rd.rec.get("AttackedTarget") == Some("Player.IsPoisoned") && by == Some(Who::Any)
                {
                    rd.get("AttackedTarget");
                    return Some(Trigger::PlayerAttacks {
                        by: Who::Any,
                        with: None,
                        at_least: 1,
                    });
                }
                if rd.rec.get("AttackedTarget") == Some("Player.EnchantedBy")
                    && by == Some(Who::Any)
                    && matches!(
                        self.enchant,
                        Some("Player" | "Player.Opponent" | "Opponent")
                    )
                {
                    rd.get("AttackedTarget");
                    return Some(Trigger::PlayerAttacksWhen {
                        by: Who::Any,
                        check: Box::new(AttackCheck::AgainstEnchantedPlayer),
                    });
                }
                // D-441. The minimum applies only to creatures
                // declared against the controller as a player.
                if rd.rec.get("AttackedTarget") == Some("You")
                    && rd.rec.get("ValidAttackers") == Some("Creature.attackingYou")
                {
                    rd.get("AttackedTarget");
                    rd.get("ValidAttackers");
                    let count = match rd.get("ValidAttackersAmount") {
                        None => 1,
                        Some(c) => match self.compare(c)? {
                            (Cmp::AtLeast, n @ 1..) => n,
                            _ => {
                                self.block("trig:AttackersDeclared direct attack amount");
                                return None;
                            }
                        },
                    };
                    return Some(Trigger::PlayerAttacksWhen {
                        by: by?,
                        check: Box::new(AttackCheck::AgainstYouAtLeast(count)),
                    });
                }
                // A declaration at one or more matching defenders. Other
                // attacker restrictions would need a separate count.
                if let Some(target) = rd.get("AttackedTarget") {
                    return Some(Trigger::PlayerAttacksWhen {
                        by: by?,
                        check: Box::new(AttackCheck::Against(self.attacked(target)?)),
                    });
                }
                if rd.rec.get("ValidAttackers") == Some("Card.Self,Card.IsCommander+YouOwn")
                    && by == Some(Who::You)
                    && self.permanent()
                    && !self.in_effect
                    && !self.in_delayed
                {
                    rd.get("ValidAttackers");
                    return Some(Trigger::PlayerAttacksWhen {
                        by: Who::You,
                        check: Box::new(AttackCheck::SourceOrYourCommander),
                    });
                }
                // D-1683. Require the source in this declaration.
                // The matching companion count is checked below with
                // the other NoResolvingCheck declaration tests.
                if rd.rec.get("ValidAttackers") == Some("Card.Self")
                    && matches!(by, Some(Who::Any | Who::You))
                    && rd.rec.get("NoResolvingCheck") == Some("True")
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && self.permanent()
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                {
                    rd.get("ValidAttackers");
                    return Some(Trigger::PlayerAttacks {
                        by: Who::You,
                        with: None,
                        at_least: 1,
                    });
                }
                let with = match rd.get("ValidAttackers") {
                    None | Some("Creature") => Some(None),
                    Some("Creature.EnchantedBy Aura.YouCtrl") => {
                        Some(Some(enchanted_by_your_aura()))
                    }
                    Some(f) => self.selector(f).map(Some),
                };
                let at_least = match rd.get("ValidAttackersAmount") {
                    None => Some(1),
                    Some(c) => match self.compare(c) {
                        Some((Cmp::AtLeast, n)) => Some(n),
                        Some(_) => {
                            self.block("trig:AttackersDeclared amount");
                            None
                        }
                        None => None,
                    },
                };
                Some(Trigger::PlayerAttacks {
                    by: by?,
                    with: with?,
                    at_least: at_least?,
                })
            }
            "CounterPlayerAddedAll" => {
                if rd.get("ValidSource") != Some("You") {
                    self.block("trig:CounterPlayerAddedAll requires you as source");
                    return None;
                }
                let on = match rd.get("ValidObject")? {
                    "Permanent.inRealZoneBattlefield,Player" => None,
                    valid => {
                        let Some(filters) = valid
                            .split(',')
                            .map(|item| {
                                item.strip_suffix(".inRealZoneBattlefield")
                                    .or_else(|| item.strip_suffix("+inRealZoneBattlefield"))
                            })
                            .collect::<Option<Vec<_>>>()
                        else {
                            self.block("trig:CounterPlayerAddedAll recipient zone");
                            return None;
                        };
                        let filter = self.obj_filter_parts(&filters.join(","), true)?;
                        if !matches!(filter, ObjFilter::Matching(_) | ObjFilter::AnyOf(_)) {
                            self.block("trig:CounterPlayerAddedAll recipient");
                            return None;
                        }
                        Some(filter)
                    }
                };
                Some(Trigger::YouPutCounters { on })
            }
            // D-153: one event per counter, per recipient, or across a whole batch.
            "CounterAddedOnce" if rd.rec.get("ValidPlayer").is_some() => {
                let (Some("You"), Some(kind), turn @ (None | Some("True"))) = (
                    rd.get("ValidPlayer"),
                    player_counter_kind(rd.get("CounterType")),
                    rd.get("PlayerTurn"),
                ) else {
                    self.block("trig:CounterAddedOnce player, kind or turn");
                    return None;
                };
                Some(Trigger::PlayerCountersAdded {
                    kind,
                    own_turn: turn.is_some(),
                })
            }
            // D-994. FirstTime applies to this object across all
            // kinds, including placements before it had the ability.
            "CounterTypeAddedAll"
                if rd.get("ValidObject") == Some("Card.Self")
                    && rd.get("FirstTime") == Some("True") =>
            {
                Some(Trigger::CountersPlaced {
                    what: ObjFilter::This,
                    kind: None,
                    by_you: false,
                    how: card_model::CounterTrigger::First,
                })
            }
            mode @ ("CounterAdded" | "CounterAddedOnce" | "CounterAddedAll") => {
                use card_model::CounterTrigger;
                let key = if mode == "CounterAddedAll" {
                    "Valid"
                } else {
                    "ValidCard"
                };
                let Some(filter) = rd.get(key) else {
                    self.block(format!("trig:{mode} missing recipient"));
                    return None;
                };
                let what = self.obj_filter(&counter_recipient(filter))?;
                let kind = match rd.get("CounterType") {
                    None if mode == "CounterAdded" && rd.rec.get("CounterAmount").is_none() => None,
                    v => Some(self.counter_kind(v)?),
                };
                let by_you = match rd.get("ValidSource") {
                    None => false,
                    Some("You") => true,
                    _ => {
                        self.block(format!("trig:{mode} source"));
                        return None;
                    }
                };
                let how = match (mode, rd.get("CounterAmount"), rd.get("FirstTime")) {
                    ("CounterAdded", None, None) => CounterTrigger::Each,
                    ("CounterAdded", Some(amount), None) if !by_you => {
                        let Some(n) = amount
                            .strip_prefix("EQ")
                            .and_then(|s| s.parse::<u32>().ok())
                            .filter(|n| *n > 0)
                        else {
                            self.block("trig:CounterAdded threshold");
                            return None;
                        };
                        CounterTrigger::Reaches(n)
                    }
                    ("CounterAddedOnce", None, None) => CounterTrigger::OneOrMore,
                    ("CounterAddedOnce", None, Some("True")) if !by_you => CounterTrigger::First,
                    ("CounterAddedAll", None, None) if matches!(what, ObjFilter::Matching(_)) => {
                        CounterTrigger::Group
                    }
                    _ => {
                        self.block(format!("trig:{mode} count, recipient or first time"));
                        return None;
                    }
                };
                Some(Trigger::CountersPlaced {
                    what,
                    kind,
                    by_you,
                    how,
                })
            }
            // D-151: "for the first time" is part of the event. A player
            // can already have gained or lost life before the ability existed.
            mode @ ("LifeGained" | "LifeLost") if rd.rec.get("FirstTime").is_some() => {
                if rd.get("FirstTime") != Some("True") {
                    self.block(format!("param:trig {mode}.FirstTime"));
                    return None;
                }
                let (who, own_turn) = match (rd.get("ValidPlayer"), rd.get("PlayerTurn")) {
                    (Some("You"), None) => (Who::You, false),
                    (Some("You"), Some("True")) => (Who::You, true),
                    (Some("Opponent.Active"), None) => (Who::Opponent, true),
                    (Some("Opponent" | "Player.Opponent"), None) => (Who::Opponent, false),
                    (Some("Player"), None) | (None, None) => (Who::Any, false),
                    _ => {
                        self.block(format!("trig:{mode} FirstTime player or turn"));
                        return None;
                    }
                };
                Some(Trigger::FirstLife {
                    who,
                    gained: mode == "LifeGained",
                    own_turn,
                })
            }
            mode @ ("Milled" | "MilledAll" | "MilledOnce") => {
                use card_model::{MillFilter, MillGroup};
                let group = match mode {
                    "Milled" => MillGroup::Card,
                    "MilledOnce" => MillGroup::Player,
                    _ => MillGroup::Batch,
                };
                let who = match rd.get("ValidPlayer") {
                    Some("Player") => Who::Any,
                    Some("Opponent") if group != MillGroup::Batch => Who::Opponent,
                    Some("You") if group != MillGroup::Batch => Who::You,
                    _ => {
                        self.block("trig:Milled player");
                        return None;
                    }
                };
                let cards = match rd.get("ValidCard") {
                    Some("Card") => MillFilter::Any,
                    Some("Creature") => MillFilter::Creature,
                    Some("Card.nonLand") => MillFilter::Nonland,
                    _ => {
                        self.block("trig:Milled card");
                        return None;
                    }
                };
                Some(Trigger::Milled { who, cards, group })
            }
            // CR 701.9. A hand card's player can be on ValidPlayer or
            // in a ValidCard qualifier. A list of subtype alternatives
            // must use the same player throughout.
            // D-1743. This belongs to the discarded card in the
            // destination, independently of any battlefield watchers.
            "Discarded"
                if rd.rec.get("ValidCard") == Some("Card.Self")
                    && rd.rec.get("ValidCause") == Some("SpellAbility.OppCtrl")
                    && rd.rec.get("TriggerZones").is_none()
                    && self.granting == 0
                    && !self.in_effect
                    && !self.in_delayed =>
            {
                rd.get("ValidCard");
                rd.get("ValidCause");
                Some(Trigger::DiscardedByOpponent)
            }
            mode @ ("Discarded" | "DiscardedAll") => {
                let one_or_more = mode == "DiscardedAll";
                if one_or_more && self.oracle_says("one or more players discard") {
                    self.block("trig:DiscardedAll grouped across players");
                    return None;
                }
                let card = rd.get("ValidCard").unwrap_or("Card");
                let mut who = match rd.get("ValidPlayer") {
                    None | Some("Player") => Who::Any,
                    Some("You") => Who::You,
                    Some("Opponent" | "Player.Opponent") => Who::Opponent,
                    Some(p) => {
                        self.block(format!("trig:Discarded player {p}"));
                        return None;
                    }
                };
                let (head, qualifiers) = card.split_once('.').unwrap_or((card, ""));
                let first = match rd.get("FirstTime") {
                    None | Some("False") => false,
                    Some("True")
                        if one_or_more
                            && who == Who::You
                            && matches!(card, "Card" | "Card.nonLand") =>
                    {
                        true
                    }
                    _ => {
                        self.block("trig:first discard needs your whole group or nonlands");
                        return None;
                    }
                };
                if self.known.subtypes.contains(head) {
                    let qualifiers = qualifiers.split(',').next()?;
                    let mut subtypes = Vec::new();
                    for alternative in card.split(',') {
                        let (t, q) = alternative.split_once('.').unwrap_or((alternative, ""));
                        if q != qualifiers || !self.known.subtypes.contains(t) {
                            self.block(format!("trig:Discarded card {card}"));
                            return None;
                        }
                        subtypes.push(t.to_string());
                    }
                    match qualifiers {
                        "" => {}
                        "YouCtrl" | "YouOwn" if who == Who::Any => who = Who::You,
                        "OppCtrl" | "OppOwn" if who == Who::Any => who = Who::Opponent,
                        _ => {
                            self.block(format!("trig:Discarded card {card}"));
                            return None;
                        }
                    }
                    return Some(Trigger::DiscardsMatching {
                        one_or_more,
                        first,
                        who,
                        types: Vec::new(),
                        not_types: Vec::new(),
                        subtypes,
                        other: false,
                    });
                }
                let mut types = match head {
                    "Card" => Vec::new(),
                    "Permanent" if card == "Permanent.!token+OppCtrl" && !one_or_more => {
                        card_model::KeepByType::PERMANENT_TYPES.to_vec()
                    }
                    _ => match card_type(head) {
                        Some(t) => vec![t],
                        None => {
                            self.block(format!("trig:Discarded card {card}"));
                            return None;
                        }
                    },
                };
                let mut not_types = Vec::new();
                let mut other = false;
                if card != head {
                    for part in qualifiers.split('+') {
                        match part {
                            "Other" if !other => other = true,
                            // CR 111.1, 701.9. Only cards can be discarded.
                            "!token" if head == "Permanent" => {}
                            "YouCtrl" | "YouOwn" if who == Who::Any => who = Who::You,
                            t if types.is_empty() && card_type(t).is_some() => {
                                types.push(card_type(t)?)
                            }
                            "OppCtrl" | "OppOwn" if who == Who::Any => who = Who::Opponent,
                            _ => {
                                let Some(t) = part.strip_prefix("non").and_then(card_type) else {
                                    self.block(format!("trig:Discarded card {card}"));
                                    return None;
                                };
                                not_types.push(t);
                            }
                        }
                    }
                }
                if !one_or_more && types.is_empty() && not_types.is_empty() && !other {
                    Some(Trigger::Discards(who))
                } else {
                    Some(Trigger::DiscardsMatching {
                        one_or_more,
                        first,
                        who,
                        types,
                        not_types,
                        subtypes: Vec::new(),
                        other,
                    })
                }
            }
            // D-615. One event with one or more qualifying opponents.
            // No single player is the subject of this trigger.
            "LifeLostAll" => {
                if rd.rec.get("ValidAmountEach").is_none()
                    && matches!(rd.get("ValidPlayer"), Some("Opponent" | "Player.Opponent"))
                    && self.oracle_says("one or more opponents lose life,")
                {
                    return Some(Trigger::OpponentsLoseLife);
                }
                let n = rd
                    .get("ValidAmountEach")
                    .and_then(|s| s.strip_prefix("EQ"))
                    .and_then(|s| s.parse::<u32>().ok());
                if let Some(n @ 1..) = n
                    && matches!(rd.get("ValidPlayer"), Some("Opponent" | "Player.Opponent"))
                    && self.oracle_says(&format!(
                        "one or more opponents each lose exactly {n} life,"
                    ))
                {
                    Some(Trigger::OpponentsLoseExactly(n))
                } else {
                    self.block("trig:LifeLostAll unsupported loss condition");
                    None
                }
            }
            // D-842. The active opponent controls a permanent with
            // the specified type and literal name when the event occurs.
            mode @ ("LifeGained" | "Drawn")
                if rd
                    .rec
                    .get("ValidPlayer")
                    .is_some_and(|v| v.starts_with("Player.Opponent+Active+controls")) =>
            {
                let filter = rd
                    .get("ValidPlayer")?
                    .strip_prefix("Player.Opponent+Active+controls")?;
                if !matches!(
                    (mode, rd.get("ValidCard")),
                    ("Drawn", Some("Card.OppOwn") | None) | ("LifeGained", None)
                ) {
                    self.block("trig:active opponent event requires the same player");
                    return None;
                }
                let what = self.permanent_selector(filter)?;
                if what.names.len() != 1
                    || what.types.len() != 1
                    || what
                        != (Selector {
                            types: what.types.clone(),
                            names: what.names.clone(),
                            ..Default::default()
                        })
                {
                    self.block("trig:expected one named permanent type");
                    return None;
                }
                Some(if mode == "Drawn" {
                    Trigger::ActiveOpponentDraws(what)
                } else {
                    Trigger::ActiveOpponentGainsLife(what)
                })
            }
            "PayLife" => match rd.get("ValidPlayer") {
                Some("You") => Some(Trigger::PaysLife(Who::You)),
                Some("Opponent" | "Player.Opponent") => Some(Trigger::PaysLife(Who::Opponent)),
                Some("Player") | None => Some(Trigger::PaysLife(Who::Any)),
                _ => {
                    self.block("trig:PayLife player");
                    None
                }
            },
            // CR 121.1. The Aura follows the player drawing the card.
            "Drawn"
                if rd.rec.get("ValidCard") == Some("Card.OwnedBy Player.EnchantedBy")
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && matches!(
                        self.enchant,
                        Some("Player" | "Opponent" | "Player.Opponent")
                    )
                    && self.granting == 0
                    && !self.in_effect
                    && !self.in_delayed =>
            {
                rd.get("ValidCard");
                Some(Trigger::EnchantedPlayerDraws)
            }
            // Life gained or lost, cards drawn: by whom.
            mode @ ("LifeGained" | "LifeLost" | "Drawn") => {
                let who = match (rd.get("ValidPlayer"), rd.get("ValidCard")) {
                    (None, None | Some("Card")) => Some(Who::Any),
                    (Some("Player"), None | Some("Card")) => Some(Who::Any),
                    (Some("You"), None | Some("Card")) => Some(Who::You),
                    (Some("Opponent" | "Player.Opponent"), None | Some("Card")) => {
                        Some(Who::Opponent)
                    }
                    (Some("Player.Opponent+!Active"), None) if mode == "Drawn" => {
                        Some(Who::Opponent)
                    }
                    (None, Some("Card.OwnedBy Opponent.!Active")) if mode == "Drawn" => {
                        Some(Who::Opponent)
                    }
                    // A card in a library or hand is its owner's.
                    (None, Some("Card.YouCtrl" | "Card.YouOwn")) if mode != "LifeGained" => {
                        Some(Who::You)
                    }
                    (None, Some("Card.OppCtrl" | "Card.OppOwn")) if mode != "LifeGained" => {
                        Some(Who::Opponent)
                    }
                    (p, c) => {
                        self.block(format!(
                            "trig:{mode} who {} {}",
                            p.unwrap_or("-"),
                            c.unwrap_or("-")
                        ));
                        None
                    }
                };
                match mode {
                    "LifeGained" => who.map(Trigger::GainsLife),
                    "LifeLost" => who.map(Trigger::LosesLife),
                    "Drawn" if rd.rec.get("FirstCardInDrawStep").is_some() => {
                        let first = match rd.get("FirstCardInDrawStep") {
                            Some("True") => true,
                            Some("False") => false,
                            _ => {
                                self.block("param:trig Drawn.FirstCardInDrawStep value");
                                return None;
                            }
                        };
                        Some(Trigger::DrawStepCard { who: who?, first })
                    }
                    _ => {
                        // `Number$ 2`: "your second card each turn".
                        let nth = match rd.get("Number") {
                            None => Some(None),
                            Some(n) => match n.parse::<u32>() {
                                Ok(n) if n > 0 => Some(Some(n)),
                                _ => {
                                    self.block("param:trig Drawn.Number value");
                                    None
                                }
                            },
                        };
                        Some(Trigger::Draws {
                            who: who?,
                            nth: nth?,
                        })
                    }
                }
            }
            "Exploited" => {
                // TriggerExploited tests the ability's source separately
                // from the creature sacrificed on resolution.
                let your_creatures = match rd.get("ValidSource") {
                    Some("Card.Self") => false,
                    Some("Creature.YouCtrl") => true,
                    _ => {
                        self.block("trig:Exploited source");
                        return None;
                    }
                };
                let nontoken = match rd.get("ValidCard") {
                    Some("Creature") => false,
                    Some("Creature.!token") => true,
                    _ => {
                        self.block("trig:Exploited victim");
                        return None;
                    }
                };
                Some(Trigger::Exploited {
                    your_creatures,
                    nontoken,
                })
            }
            "SacrificedOnce"
                if rd.get("ValidPlayer") == Some("You") && rd.get("ValidCard") == Some("Food") =>
            {
                Some(Trigger::SacrificedFoodGroup)
            }
            "Forage" if rd.get("ValidPlayer") == Some("You") => Some(Trigger::Foraged),
            "Foretell" if rd.get("ValidPlayer") == Some("You") => Some(Trigger::Foretell),
            "Sacrificed" => {
                // TriggerSacrificed.performTest does not read zone-change keys, and
                // Trigger.looksBackInTime is always true here (CR 603.10a). Accept
                // only the reviewed redundant pair (D-122).
                if rd.rec.get("Origin") == Some("Any")
                    && rd.rec.get("Destination") == Some("Battlefield")
                {
                    rd.get("Origin");
                    rd.get("Destination");
                }
                let who = match rd.get("ValidPlayer") {
                    None | Some("Player") => Some(Who::Any),
                    Some("You") => Some(Who::You),
                    Some("Opponent" | "Player.Opponent") => Some(Who::Opponent),
                    Some(other) => {
                        self.block(format!("trig:Sacrificed player {other}"));
                        None
                    }
                };
                let what = match rd.get("ValidCard") {
                    None => Some(ObjFilter::Matching(Selector::default())),
                    Some(f) => self.obj_filter(f),
                };
                // CR 603.10a: even the sacrificed permanent's own trigger
                // sees what happened before its abilities disappeared.
                Some(Trigger::Sacrifices {
                    who: who?,
                    what: what?,
                })
            }
            "Exerted" if rd.get("ValidCard") == Some("Creature.YouCtrl") => Some(Trigger::Exerted),
            "Evolved"
                if rd.get("ValidCard") == Some("Card.Self")
                    && rd
                        .rec
                        .get("TriggerZones")
                        .is_none_or(|z| z == "Battlefield") =>
            {
                Some(Trigger::Evolves)
            }
            mode @ ("Explores" | "Connives") => {
                let who = match rd.get("ValidCard") {
                    Some("Creature.YouCtrl") => Who::You,
                    Some("Creature.OppCtrl") => Who::Opponent,
                    Some("Creature") => Who::Any,
                    _ => {
                        self.block(format!("trig:{mode} creature filter"));
                        return None;
                    }
                };
                if mode == "Connives" {
                    return Some(Trigger::Connives { who });
                }
                // CR 701.44b: only a revealed card can match ValidExplored.
                let land = match rd.get("ValidExplored") {
                    None => None,
                    Some("Land") => Some(true),
                    Some("Card.nonLand") => Some(false),
                    _ => {
                        self.block("trig:Explores revealed card filter");
                        return None;
                    }
                };
                Some(Trigger::Explores { who, land })
            }
            "AbilityResolves"
                if rd.get("ValidSource") == Some("Card.Self")
                    && rd.get("ValidSpellAbility") == Some("SpellAbility.ManaAbility")
                    && rd
                        .rec
                        .get("TriggerZones")
                        .is_none_or(|z| z == "Battlefield") =>
            {
                Some(Trigger::ManaAbilityResolves)
            }
            "AbilityTriggered"
                if rd.get("ValidMode") == Some("CounterAdded")
                    && rd.get("ValidSource") == Some("Saga.YouCtrl")
                    && rd.get("ValidSpellAbility") == Some("Triggered.LastChapter")
                    && rd.rec.get("TriggerZones") == Some("Battlefield") =>
            {
                Some(Trigger::FinalChapterTriggered)
            }
            "AbilityResolves"
                if rd.get("ValidSource") == Some("Saga.YouCtrl")
                    && matches!(
                        rd.get("ValidSpellAbility"),
                        Some("Triggered.LastChapter" | "Ability.LastChapter")
                    )
                    && rd.rec.get("TriggerZones") == Some("Battlefield") =>
            {
                Some(Trigger::FinalChapterResolves)
            }
            "BecomesCrewed"
                if rd.get("ValidCard") == Some("Card.Self")
                    && rd
                        .rec
                        .get("TriggerZones")
                        .is_none_or(|z| z == "Battlefield") =>
            {
                match (rd.get("FirstTimeCrewed"), rd.get("ValidCrewAmount")) {
                    (None, None) => Some(Trigger::BecomesCrewed),
                    (Some("True"), Some(n)) if let Some(count) = positive_keyword_number(n) => {
                        Some(Trigger::FirstCrewedBy(count))
                    }
                    _ => {
                        self.block("trig:BecomesCrewed expected a first resolution with an exact crew count");
                        None
                    }
                }
            }
            "Mutates"
                if rd.get("ValidCard") == Some("Card.Self")
                    && rd
                        .rec
                        .get("TriggerZones")
                        .is_none_or(|z| z == "Battlefield") =>
            {
                Some(Trigger::Mutates)
            }
            "BecomeRenowned"
                if rd.rec.get("TriggerZones") == Some("Battlefield")
                    && let Some(filter @ ("Card.Self" | "Creature.YouCtrl")) =
                        rd.get("ValidCard") =>
            {
                self.obj_filter(filter).map(Trigger::BecomesRenowned)
            }
            "BecomeMonstrous"
                if rd.get("ValidCard") == Some("Card.Self")
                    && rd.rec.get("TriggerZones") == Some("Battlefield") =>
            {
                Some(Trigger::BecomesMonstrous)
            }
            "UnlockDoor"
                if !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && self.face.types.iter().any(|t| t == "Room")
                    && rd.get("ValidCard") == Some("Card.Self")
                    && rd.get("ValidPlayer") == Some("You")
                    && rd.get("ThisDoor") == Some("True") =>
            {
                Some(Trigger::UnlockThisDoor)
            }
            "FullyUnlock"
                if rd.get("ValidCard") == Some("Card.Room")
                    && rd.get("ValidPlayer") == Some("You")
                    && rd.rec.get("TriggerZones") == Some("Battlefield") =>
            {
                Some(Trigger::FullyUnlockRoom)
            }
            "CounterRemoved"
                if !self.in_delayed
                    && !self.in_effect
                    && self.granting == 0
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && rd.get("ValidCard") == Some("Card.Self")
                    && rd.rec.get("NewCounterAmount").is_none() =>
            {
                self.counter_kind(rd.get("CounterType"))
                    .map(Trigger::CounterRemovedFromThis)
            }
            "CounterRemoved"
                if !self.in_delayed
                    && !self.in_effect
                    && self.granting == 0
                    && rd.get("ValidCard") == Some("Card.Self")
                    && rd.get("CounterType") == Some("TIME")
                    && rd.rec.get("TriggerZones") == Some("Exile") =>
            {
                let last = match rd.get("NewCounterAmount") {
                    Some("0") => true,
                    None => false,
                    _ => {
                        self.block("CounterRemoved:unsupported remaining count");
                        return None;
                    }
                };
                Some(Trigger::TimeRemovedInExile { last })
            }
            "BecomesPlotted"
                if rd.get("ValidCard") == Some("Card.Self")
                    && rd.get("TriggerZones") == Some("Exile") =>
            {
                Some(Trigger::BecomesPlotted)
            }
            "DayTimeChanges"
                if self.permanent()
                    && !self.in_delayed
                    && !self.in_effect
                    && self.granting == 0
                    && matches!(
                        rd.rec.get("TriggerZones"),
                        Some("Battlefield" | "Graveyard")
                    )
                    && self.oracle_says("whenever day becomes night or night becomes day,") =>
            {
                Some(Trigger::DayNightSwitch)
            }
            "Transformed" if self.permanent() && !self.in_delayed && !self.in_effect => {
                let valid = rd.get("ValidCard")?;
                let permanent = valid.strip_suffix("+inZoneBattlefield").unwrap_or(valid);
                self.obj_filter(permanent).map(Trigger::Transformed)
            }
            // CR 708.8. ValidCause is intentionally left unread.
            "TurnFaceUp" => rd
                .get("ValidCard")
                .and_then(|f| self.obj_filter_parts(f, true))
                .map(Trigger::TurnedFaceUp),
            // CR 608.2c. ValidPlayer is the player who performed the tap.
            "Taps"
                if rd.rec.get("ValidPlayer") == Some("You")
                    && rd.rec.get("ValidCard") == Some("Creature.OppCtrl")
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && self.permanent()
                    && !self.in_delayed
                    && !self.in_effect
                    && self.granting == 0 =>
            {
                rd.get("ValidPlayer");
                rd.get("ValidCard");
                Some(Trigger::YouTapOpponentCreature {
                    one_or_more: self.oracle_says(
                        "you tap one or more untapped creatures your opponents control",
                    ),
                })
            }
            // D-1151. Attacker$ False excludes the declaration tap,
            // not subsequent taps of an attacking creature.
            "Taps" => {
                // D-1332. Only the matching, controller-qualified
                // command-zone trigger uses this redundant parameter.
                if self.granting > 0
                    && rd.rec.get("TriggerZones") == Some("Command")
                    && rd.rec.get("ValidCard") == Some("Artifact.YouCtrl")
                    && rd.rec.get("ValidActivatingPlayer") == Some("You")
                {
                    rd.get("ValidActivatingPlayer");
                }
                let what = self.obj_filter_parts(rd.get("ValidCard")?, true)?;
                // D-1473. The common turn wrapper checks the trigger
                // controller. FirstTime is per permanent, even on grants.
                if rd.rec.get("FirstTime") == Some("True")
                    && rd.rec.get("PlayerTurn") == Some("True")
                    && rd.rec.get("Attacker").is_none()
                    && matches!(
                        rd.rec.get("ValidCard"),
                        Some("Creature.YouCtrl" | "Card.Self")
                    )
                    && !self.in_delayed
                    && !self.in_effect
                {
                    rd.get("FirstTime");
                    return Some(Trigger::FirstTapThisTurn(what));
                }
                match rd.get("Attacker") {
                    None => Some(Trigger::BecomesTapped(what)),
                    Some("False") => Some(Trigger::TappedOutsideDeclaration(what)),
                    Some(_) => {
                        self.block("trig:Taps attacker condition");
                        None
                    }
                }
            }
            "ElementalBend"
                if !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && self.permanent()
                    && rd.get("ValidPlayer") == Some("You")
                    && rd.rec.get("TriggerZones") == Some("Battlefield") =>
            {
                Some(Trigger::YouBend)
            }
            "Clashed"
                if !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && self.permanent()
                    && rd.get("ValidPlayer") == Some("You")
                    && rd.get("Won") == Some("True")
                    && rd.rec.get("TriggerZones") == Some("Battlefield") =>
            {
                Some(Trigger::WinsClash)
            }
            // D-1167. Leave FirstTime and ToBottom unread.
            mode @ ("Scry" | "Surveil")
                if !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && self.permanent()
                    && rd.get("ValidPlayer") == Some("You")
                    && rd.rec.get("TriggerZones") == Some("Battlefield") =>
            {
                Some(if mode == "Scry" {
                    Trigger::Scry
                } else {
                    Trigger::Surveil
                })
            }
            // CR 700.14. This trigger follows actual spell payments.
            "ManaExpend"
                if !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && self.permanent()
                    && rd.get("Player") == Some("You")
                    && rd.rec.get("TriggerZones") == Some("Battlefield") =>
            {
                match rd.get("Amount").and_then(|n| n.parse::<u32>().ok()) {
                    Some(n @ 1..) => Some(Trigger::Expend(n)),
                    _ => {
                        self.block("trig:expend needs a positive threshold");
                        None
                    }
                }
            }
            // D-1162. A set of tapped cards binds no single subject.
            "TapAll"
                if !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && self.permanent()
                    && rd.rec.get("TriggerZones") == Some("Battlefield") =>
            {
                self.selector(rd.get("ValidCards")?)
                    .map(Trigger::TappedGroup)
            }
            // D-1131. CR 502.3, 603.2c. One count for the
            // active player's actual untaps during their own step.
            "UntapAll"
                if !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && self.permanent()
                    && rd.get("ValidCards") == Some("Permanent")
                    && rd.get("ValidPlayer") == Some("You")
                    && rd.get("Phase") == Some("Untap")
                    && rd.rec.get("PlayerTurn") == Some("True")
                    && rd.rec.get("TriggerZones") == Some("Battlefield") =>
            {
                Some(Trigger::YourUntapGroup)
            }
            // D-2279. A single untap of this permanent, restricted
            // both to the untap step and to the active controller.
            "Untaps"
                if !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && self.permanent()
                    && rd.rec.get("TriggerZones") == Some("Battlefield")
                    && rd.rec.get("ValidCard") == Some("Card.Self+ActivePlayerCtrl")
                    && rd.rec.get("Phase") == Some("Untap") =>
            {
                rd.get("ValidCard");
                rd.get("Phase");
                Some(Trigger::UntapsDuringYourUntap)
            }
            // CR 701.26b. Only individual events. Leave Phase,
            // ValidCause and any other qualifications unread.
            "Untaps" => rd
                .get("ValidCard")
                .and_then(|f| self.obj_filter_parts(f, true))
                .map(Trigger::BecomesUntapped),
            // D-580. These triggers go on the stack normally.
            // A trigger that could itself make mana needs CR 605.
            "TapsForMana"
                if rd.get("ValidCard") == Some("Card.Self")
                    && rd.get("Activator") == Some("You") =>
            {
                let body = rd.rec.get("Execute").and_then(|name| self.sub(name))?;
                if !matches!(body.head(), Some(("DB", "Token" | "DealDamage")))
                    || body.get("SubAbility").is_some()
                {
                    self.block("trig:TapsForMana ordinary trigger action");
                    return None;
                }
                Some(Trigger::TapThisForMana)
            }
            // D-581. No Produced, attachment or mana-ability
            // requirements can be inferred from the activator.
            "TapsForMana" => {
                use card_model::ManaProducer;
                let what = match rd.get("ValidCard") {
                    Some("Land") => ManaProducer::Land,
                    Some("Land.nonBasic") => ManaProducer::NonbasicLand,
                    Some("Artifact") => ManaProducer::Artifact,
                    Some("Island") => ManaProducer::LandType(BasicLandType::Island),
                    Some("Forest") => ManaProducer::LandType(BasicLandType::Forest),
                    Some("Mountain") => ManaProducer::LandType(BasicLandType::Mountain),
                    Some("Plains") => ManaProducer::LandType(BasicLandType::Plains),
                    Some("Swamp") => ManaProducer::LandType(BasicLandType::Swamp),
                    _ => {
                        self.block("trig:TapsForMana ordinary source");
                        return None;
                    }
                };
                let (by, off_turn) = match rd.get("Activator") {
                    None | Some("Player") => (Who::Any, false),
                    Some("Player.!Active") => (Who::Any, true),
                    Some("You") => (Who::You, false),
                    Some("Opponent") => (Who::Opponent, false),
                    _ => {
                        self.block("trig:TapsForMana ordinary activator");
                        return None;
                    }
                };
                let body = rd.rec.get("Execute").and_then(|n| self.sub(n))?;
                if !matches!(
                    body.head(),
                    Some((
                        "DB",
                        "DealDamage"
                            | "GainLife"
                            | "ChangeZone"
                            | "RemoveCounter"
                            | "Destroy"
                            | "Pump"
                            | "GainControl"
                            | "TapAll"
                    ))
                ) || body.get("SubAbility").is_some()
                {
                    self.block("trig:TapsForMana ordinary trigger action");
                    return None;
                }
                Some(Trigger::TappedForMana { what, by, off_turn })
            }
            // Blockers being declared (CR 509.1h).
            "Blocks" => {
                let blocker = rd.get("ValidCard").and_then(|f| self.combatant_filter(f));
                match rd.get("ValidBlocked") {
                    None => blocker.map(Trigger::Blocks),
                    Some(f) => {
                        let attacker = self.combatant_filter(f);
                        Some(Trigger::BlockedBy {
                            attacker: attacker?,
                            blocker: blocker?,
                        })
                    }
                }
            }
            "FightOnce" | "AttackerBlockedOnce"
                if rd.get("ValidCard") == Some("Creature.YouCtrl") =>
            {
                Some(if rd.rec.get("Mode") == Some("FightOnce") {
                    Trigger::YourCreaturesFight
                } else {
                    Trigger::YourCreaturesBecomeBlocked
                })
            }
            "AttackerBlocked" => {
                // CR 509.3b (D-134): "whenever this creature blocks a creature".
                // With no ValidCard, any attacker this creature blocks qualifies.
                let attacker = match rd.get("ValidCard") {
                    None if rd.rec.get("ValidBlocker") == Some("Card.Self") => {
                        self.combatant_filter("Creature")
                    }
                    filter => filter.and_then(|f| self.combatant_filter(f)),
                };
                match rd.get("ValidBlocker") {
                    None => attacker.map(Trigger::BecomesBlocked),
                    // Once however many of those blockers there are: the same as once
                    // for each only where the blocker is this one creature.
                    Some("Card.Self") => Some(Trigger::BlockedBy {
                        attacker: attacker?,
                        blocker: ObjFilter::This,
                    }),
                    Some(_) => {
                        self.block("trig:AttackerBlocked by several");
                        None
                    }
                }
            }
            "AttackerBlockedByCreature" => {
                let attacker = rd.get("ValidCard").and_then(|f| self.combatant_filter(f));
                let blocker = rd
                    .get("ValidBlocker")
                    .and_then(|f| self.combatant_filter(f));
                Some(Trigger::BlockedBy {
                    attacker: attacker?,
                    blocker: blocker?,
                })
            }
            "AttackerUnblockedOnce"
                if rd.get("ValidAttackingPlayer") == Some("Player.Opponent")
                    && rd.get("ValidDefenders") == Some("You") =>
            {
                Some(Trigger::UnblockedAttackOnYou)
            }
            "AttackerUnblocked" if rd.rec.get("ValidDefender") == Some("Player") => {
                rd.get("ValidDefender");
                rd.get("ValidCard")
                    .and_then(|f| self.combatant_filter(f))
                    .map(Trigger::UnblockedAgainstPlayer)
            }
            "AttackerUnblocked" => rd
                .get("ValidCard")
                .and_then(|f| self.combatant_filter(f))
                .map(Trigger::Unblocked),
            // CR 702.29c: "when you cycle this card"; "whenever [a player] cycles a card",
            // which a permanent watches for (the cycled card is never that permanent, so
            // "another card" says nothing more).
            "Cycled" => {
                let player = rd.get("ValidPlayer");
                match (rd.get("ValidCard"), player) {
                    (Some("Card.Self"), None) => Some(Trigger::Cycles {
                        by: Who::You,
                        this: true,
                    }),
                    (Some("Card" | "Card.Other"), None) => Some(Trigger::Cycles {
                        by: Who::Any,
                        this: false,
                    }),
                    (Some("Card.YouOwn" | "Card.YouCtrl" | "Card.Other+YouOwn"), None)
                    | (Some("Card" | "Card.Other"), Some("You")) => Some(Trigger::Cycles {
                        by: Who::You,
                        this: false,
                    }),
                    (card, _) => {
                        self.block(format!("trig:Cycled card {}", card.unwrap_or("?")));
                        None
                    }
                }
            }
            other => {
                self.block(format!("trig:{other}"));
                None
            }
        }
    }
}

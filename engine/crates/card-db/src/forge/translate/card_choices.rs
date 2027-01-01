//! Translate card selections, destinations and the effects applied to
//! selected cards, including recovery from among milled cards.

use super::{
    Chain, Given, Rd, Record, Tx, another_player_chooses, card_type, hidden_dest, keyword_blocker,
    keywords, notes_one, require_fields, shape,
};
use card_model::{
    AbilityDef, Amount, CardDest, CardType, CardZone, Cmp, Condition, ContinuousEffect,
    CounterKind, Effect, HandShown, Mode, ObjRef, Picker, PlayerRef, Selector, TargetFilter, Who,
};

impl<'a> Tx<'a> {
    /// D-2810. The comparison is with the chain's one legal target.
    /// This choice, and any prior effects on that target, happen on resolution.
    pub(super) fn choose_weaker_attacker(
        &mut self,
        rec: &'a Record,
        chain: &Chain,
    ) -> Option<Effect> {
        if chain.targets
            != [TargetFilter::Permanent(
                vec![Selector::attacking_creature()],
            )]
            || !chain.groups.is_empty()
            || chain.noted_at.is_some()
        {
            return None;
        }
        let rd = Rd::new(rec, "ChooseCard");
        rd.get("DB");
        rd.get("ChoiceTitle");
        if rd.get("Defined") != Some("You") || rd.get("Mandatory") != Some("True") {
            return None;
        }
        let power = rd
            .get("Choices")?
            .strip_prefix("Creature.attacking+NotDefinedTargeted+powerLT")?;
        if self.svar(power) != Some("Targeted$CardPower") {
            return None;
        }
        let grant = self.sub(rd.get("SubAbility")?)?;
        let kw = grant.get("KW")?;
        let clear = grant.get("SubAbility")?;
        require_fields(
            grant,
            &[
                ("DB", "Pump"),
                ("KW", kw),
                ("Defined", "ChosenCard"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearChosenCard", "True")],
        )?;
        rd.finish(&mut self.blockers);
        Some(Effect::ChooseWeakerAttackerForKeywords(keywords(kw)?))
    }

    /// D-2306. Check the original chain before the two announcement
    /// paths remove the gift condition. The optional cast applies to
    /// the resulting object and never makes the hand choice optional.
    fn mandatory_exile_before_gift_cast(&self) -> Option<()> {
        let [spell] = self.face.abilities.as_slice() else {
            return None;
        };
        if self.face.keywords != ["Gift"]
            || !self.oracle_says("target opponent reveals their hand")
            || !self.oracle_says("you choose a nonland card from it")
            || self.oracle_says("may choose")
            || !self.oracle_says("if the gift was promised, you may cast that card")
            || !self.oracle_says("for as long as it remains exiled")
            || !self.oracle_says("mana of any type")
        {
            return None;
        }
        let grant = spell.get("SubAbility")?;
        require_fields(
            spell,
            &[
                ("SP", "ChangeZone"),
                ("Origin", "Hand"),
                ("Destination", "Exile"),
                ("ValidTgts", "Opponent"),
                ("DefinedPlayer", "Targeted"),
                ("Chooser", "You"),
                ("ChangeType", "Card.nonLand"),
                ("ChangeNum", "1"),
                ("Mandatory", "True"),
                ("RememberChanged", "True"),
                ("SubAbility", grant),
            ],
        )?;
        let effect = Record::parse(self.face.svars.get(grant)?);
        let permission = effect.get("StaticAbilities")?;
        let cleanup = effect.get("SubAbility")?;
        require_fields(
            &effect,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", permission),
                ("RememberObjects", "Remembered"),
                ("Duration", "Permanent"),
                ("ForgetOnMoved", "Exile"),
                ("ConditionZone", "Stack"),
                ("ConditionPresent", "Card.Self+PromisedGift"),
                ("ConditionCompare", "EQ1"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            &Record::parse(self.face.svars.get(permission)?),
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("MayPlayIgnoreType", "True"),
                ("Affected", "Card.IsRemembered+nonLand"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        require_fields(
            &Record::parse(self.face.svars.get(cleanup)?),
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )
    }

    /// D-1000. Forgetting the returning card before the delayed
    /// ability checks for a remaining card makes the two exclusive.
    pub(super) fn optional_return(
        &mut self,
        rec: &'a Record,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let rd = Rd::new(rec, "ChangeZone");
        if !self.memory
            || !chain.changed_to_exile
            || chain.noted_at != Some("Exile")
            || !matches!(chain.effects.as_slice(), [Effect::Note(exile)]
                if matches!(**exile, Effect::Exile { what: ObjRef::Target(_) }))
            || !notes_one(chain)
            || rd.get("Defined") != Some("Remembered")
            || !matches!(rd.get("Origin"), Some("Exile" | "All"))
            || rd.get("Destination") != Some("Battlefield")
            || rd.get("Optional") != Some("True")
            || rd.get("ForgetChanged") != Some("True")
        {
            return None;
        }
        let now = self.move_noted(&rd, chain, Some("Battlefield"), None, Vec::new(), false)?;
        let next = self.sub(rd.get("SubAbility")?)?;
        rd.finish(&mut self.blockers);
        if next.head() != Some(("DB", "DelayedTrigger"))
            || next.get("ConditionDefined") != Some("Remembered")
            || next.get("ConditionPresent") != Some("Card")
            || next.get("RememberObjects") != Some("Remembered")
        {
            return None;
        }
        let cleanup = self.sub(next.get("SubAbility")?)?;
        if cleanup.head() != Some(("DB", "Cleanup"))
            || cleanup.get("ClearRemembered") != Some("True")
            || cleanup.get("SubAbility").is_some()
        {
            return None;
        }
        let Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Noted(cards),
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
            then,
        } = self.effect(next, chain, triggered, "DB", false, false)?
        else {
            return None;
        };
        if !cards.is_empty()
            || !matches!(
                *then,
                Effect::DelayedTrigger {
                    objects: Some(ObjRef::Noted),
                    one: true,
                    ..
                }
            )
            || !matches!(self.effect(cleanup,chain,triggered,"DB",false,false)?,
            Effect::Seq(v) if v.is_empty())
        {
            return None;
        }
        // CR 111.8. A token can't make a second move, even before SBAs.
        Some(Effect::If {
            test: Condition::Compare {
                amount: Amount::Noted(vec![Selector {
                    token: Some(false),
                    ..Selector::default()
                }]),
                cmp: Cmp::AtLeast,
                n: 1,
            },
            then: Box::new(Effect::ChooseOne {
                who: PlayerRef::You,
                options: vec![now, *then],
            }),
        })
    }

    /// "Return those cards to the battlefield", "… to their owners' hands": a move of the
    /// cards the chain noted (D-069), from where they are.
    pub(super) fn move_noted(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        dest: Option<&str>,
        controller: Option<PlayerRef>,
        counters: Vec<(CounterKind, u32)>,
        transformed: bool,
    ) -> Option<Effect> {
        let at = chain.noted_at;
        // Forge's `Origin$`: where the cards must be (`All`, or none: wherever they are).
        match rd.rec.get("Origin") {
            None | Some("All") => {}
            Some(o) if Some(o) == at => {}
            // D-1450. A later commander move changes the object's
            // identity. Only the original exiled card is remembered.
            Some("Exile,Command")
                if self.in_delayed
                    && at == Some("Exile")
                    && dest == Some("Battlefield")
                    && rd.rec.get("Defined") == Some("DelayTriggerRememberedLKI") => {}
            Some(_) => {
                self.block("ChangeZone:those cards are elsewhere");
                return None;
            }
        }
        // A card put into a hand can't be found again (CR 400.7j); cards a search found
        // are moved by Forge's searching form (shuffling), not this one.
        if matches!(at, Some("Hand" | "Library")) {
            self.block("ChangeZone:those cards in a hidden zone");
            return None;
        }
        let what = ObjRef::Noted;
        let no_shuffle = |tx: &mut Self| match rd.get("Shuffle") {
            None => Some(false),
            Some("True") => Some(true),
            Some(_) => {
                tx.block("param:ChangeZone.Shuffle");
                None
            }
        };
        Some(match dest {
            Some("Battlefield") => {
                let tapped = match rd.get("Tapped") {
                    None => false,
                    Some("True") => true,
                    Some(_) => {
                        self.block("param:ChangeZone.Tapped");
                        return None;
                    }
                };
                Effect::PutInto {
                    what,
                    to: CardDest::Battlefield { tapped },
                    shuffle: false,
                    controller,
                    counters,
                    transformed,
                    // D-1345. Apply a delayed graveyard return's
                    // characteristics as the remembered card enters.
                    entering: if self.in_delayed
                        && at == Some("Graveyard")
                        && !transformed
                        && rd.rec.get("Defined") == Some("DelayTriggerRememberedLKI")
                    {
                        match rd.get("StaticEffect") {
                            Some(name) => self.entry_effect(name)?,
                            None => Vec::new(),
                        }
                    } else {
                        Vec::new()
                    },
                    below: 0,
                }
            }
            Some("Command")
                if self.in_delayed
                    && at == Some("Battlefield")
                    && rd.rec.get("Defined") == Some("DelayTriggerRememberedLKI")
                    && rd.rec.get("Origin") == Some("Battlefield") =>
            {
                Effect::ReturnToCommand { what }
            }
            Some("Hand") => Effect::ReturnToHand { what },
            Some("Exile") => Effect::Exile { what },
            Some("Graveyard") => Effect::PutInto {
                what,
                to: CardDest::Graveyard,
                shuffle: false,
                controller: None,
                counters: Vec::new(),
                transformed: false,
                entering: Vec::new(),
                below: 0,
            },
            Some("Library") => {
                let (to, below) = self.library_depth(rd)?;
                let shuffle = no_shuffle(self)?;
                Effect::PutInto {
                    what,
                    to,
                    shuffle,
                    controller: None,
                    counters: Vec::new(),
                    transformed: false,
                    entering: Vec::new(),
                    below,
                }
            }
            other => {
                self.block(format!("ChangeZone:those cards->{}", other.unwrap_or("?")));
                return None;
            }
        })
    }

    /// D-158. A ChangeZone creating a continuous effect as the
    /// returned card enters (CR 611.2e). This is a fixed set of
    /// characteristics, not a new static ability on that object.
    pub(super) fn entry_effect(&mut self, name: &str) -> Option<Vec<ContinuousEffect>> {
        use ContinuousEffect::*;
        let rec = self.sub(name)?;
        let rd = Rd::new(rec, "ChangeZone.StaticEffect");
        if rd.get("Mode") != Some("Continuous")
            || rd.get("Affected") != Some("Card.IsRemembered")
            || rec
                .params
                .iter()
                .any(|(key, _)| matches!(key.as_str(), "SP" | "AB" | "DB" | "ST" | "Event"))
        {
            self.block("ChangeZone:StaticEffect scope");
            return None;
        }
        let mut parts = self.type_changes(&rd, true)?;
        for e in &parts {
            let ok = match e {
                AddTypes {
                    card_types,
                    land_types,
                    subtypes,
                } => {
                    card_types.is_empty()
                        && land_types.is_empty()
                        && !subtypes.is_empty()
                        && subtypes.iter().all(|t| card_model::is_creature_type(t))
                }
                SetTypes {
                    card_types,
                    subtypes,
                } => {
                    // CR 205.1a. Setting artifact subtypes as a card
                    // enters also replaces its existing artifact subtypes.
                    match card_types.as_slice() {
                        [CardType::Artifact] => subtypes
                            .iter()
                            .all(|s| card_model::supports_subtype(card_types, s)),
                        [CardType::Enchantment] => subtypes.is_empty(),
                        _ => false,
                    }
                }
                LoseCreatureTypes => matches!(parts.as_slice(), [
                    LoseCreatureTypes, AddTypes { card_types, land_types, subtypes }
                ] if card_types.is_empty() && land_types.is_empty()
                    && !subtypes.is_empty() && subtypes.iter().all(|s| card_model::is_creature_type(s))),
                _ => false,
            };
            if !ok {
                self.block("ChangeZone:StaticEffect types");
                return None;
            }
        }
        self.static_colors(&rd, &mut parts)?;
        if let Some(flag) = rd.get("RemoveAllAbilities") {
            // "Loses all abilities and gains haste" instead applies
            // after entry. Do not fold that sequence into the move.
            if flag != "True"
                || rd.rec.get("AddKeyword").is_some()
                || rd.rec.get("AddAbility").is_some()
            {
                self.block("ChangeZone:StaticEffect ability loss");
                return None;
            }
            parts.push(LoseAllAbilities);
        }
        if let Some(text) = rd.get("AddKeyword") {
            let mut added = Vec::new();
            for kw in text.split('&').map(str::trim) {
                let Some(ks) = keywords(kw) else {
                    self.block(keyword_blocker(kw));
                    return None;
                };
                added.extend(ks);
            }
            parts.push(AddKeywords(added));
        }
        if let Some(names) = rd.get("AddAbility") {
            let ids = self.grant(Given::Activated, names, '&')?;
            if !ids
                .iter()
                .all(|&i| matches!(self.granted[i as usize], AbilityDef::Mana { .. }))
            {
                self.block("ChangeZone:StaticEffect activation other than mana");
                return None;
            }
            parts.push(GrantAbilities(ids));
        }
        match (rd.get("SetPower"), rd.get("SetToughness")) {
            (None, None) => {}
            (Some(p), Some(t)) if let (Ok(p), Ok(t)) = (p.parse(), t.parse()) => {
                parts.push(SetPT(p, t))
            }
            _ => {
                self.block("ChangeZone:StaticEffect power and toughness");
                return None;
            }
        }
        rd.finish(&mut self.blockers);
        if parts.is_empty() {
            self.block("ChangeZone:empty StaticEffect");
            return None;
        }
        Some(parts)
    }

    /// `WithCountersType$` (and `WithCountersAmount$`) on a move or
    /// token entry (CR 122.6), or an explicit exile instruction.
    /// D-1040, D-2812. The immediate and delayed records describe
    /// the same one-move replacement with different optional metadata.
    pub(super) fn return_entry_counter(
        &mut self,
        replacement: &str,
        delayed: bool,
    ) -> Option<(CardType, CounterKind)> {
        let event = self.sub(replacement)?;
        let filter = event.get("ValidCard")?;
        let add = event.get("ReplaceWith")?;
        let mut fields = vec![
            ("Event", "Moved"),
            ("ValidCard", filter),
            ("Destination", "Battlefield"),
            ("ReplaceWith", add),
            ("ReplacementResult", "Updated"),
        ];
        if delayed {
            fields.push(("Secondary", "True"));
        }
        require_fields(event, &fields)?;
        let as_type = super::card_type(filter.strip_suffix(".IsRemembered")?)?;
        if !card_model::KeepByType::PERMANENT_TYPES.contains(&as_type) {
            return None;
        }
        let counter = self.sub(add)?;
        let name = counter.get("CounterType")?;
        let mut fields = vec![
            ("DB", "PutCounter"),
            ("Defined", "ReplacedCard"),
            ("CounterType", name),
            ("ETB", "True"),
        ];
        if !delayed {
            fields.push(("CounterNum", "1"));
        }
        require_fields(counter, &fields)?;
        Some((as_type, self.counter_kind(Some(name))?))
    }

    pub(super) fn targeted_return_with_type(&mut self, r: &'a Record) -> Option<Mode> {
        let replacement = r.get("ReplacementEffects")?;
        let back = r.get("SubAbility")?;
        require_fields(
            r,
            &[
                ("SP", "Effect"),
                ("RememberObjects", "Targeted & Self"),
                ("ReplacementEffects", replacement),
                ("ExileOnMoved", "Graveyard,Stack"),
                ("SubAbility", back),
            ],
        )?;
        let change = self.sub(back)?;
        let valid = change.get("ValidTgts")?;
        require_fields(
            change,
            &[
                ("DB", "ChangeZone"),
                ("ValidTgts", valid),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
            ],
        )?;
        let mut cards = self.graveyard_target_selector(valid)?;
        let whose = std::mem::take(&mut cards.controller);
        let (as_type, kind) = self.return_entry_counter(replacement, false)?;
        Some(Mode {
            targets: vec![TargetFilter::CardInGraveyard { cards, whose }],
            groups: Vec::new(),
            effect: Effect::ReturnTargetWithCounterIf { as_type, kind },
        })
    }

    /// One fixed positive number per kind.
    pub(super) fn move_with_counters(
        &mut self,
        rd: &Rd<'a>,
        supported: bool,
    ) -> Option<Vec<(CounterKind, u32)>> {
        let Some(kind) = rd.get("WithCountersType") else {
            if rd.rec.get("WithCountersAmount").is_some() {
                self.block(format!("param:{}.WithCountersAmount", rd.what));
                return None;
            }
            return Some(Vec::new());
        };
        if !supported {
            self.block(format!("param:{}.WithCountersType", rd.what));
            return None;
        }
        let n = match rd.get("WithCountersAmount") {
            None => 1,
            Some(a) => match a.parse::<u32>() {
                Ok(n) if n > 0 => n,
                _ => {
                    self.block(format!("param:{}.WithCountersAmount", rd.what));
                    return None;
                }
            },
        };
        let mut counters = Vec::new();
        for name in kind.split(',').map(str::trim) {
            let kind = self.counter_kind(Some(name))?;
            if counters.contains(&(kind, n)) {
                self.block(format!("{}:duplicate entry counter kind", rd.what));
                return None;
            }
            counters.push((kind, n));
        }
        Some(counters)
    }

    /// `LibraryPosition$` of a move to a library: `0` (the default) is the top, `-1` the
    /// bottom.
    /// The same, with "second from the top" and the like (`LibraryPosition$ 1`: zero indexed):
    /// the top, and how many cards go above the card (CR 401.7). A number only.
    pub(super) fn library_depth(&mut self, rd: &Rd<'a>) -> Option<(CardDest, u32)> {
        match rd.get("LibraryPosition") {
            None | Some("0") => Some((CardDest::LibraryTop, 0)),
            Some("-1") => Some((CardDest::LibraryBottom, 0)),
            Some(n) => match n.parse::<u32>() {
                Ok(n) if n > 0 => Some((CardDest::LibraryTop, n)),
                _ => {
                    self.block("param:ChangeZone.LibraryPosition");
                    None
                }
            },
        }
    }

    pub(super) fn library_position(&mut self, rd: &Rd<'a>) -> Option<CardDest> {
        match rd.get("LibraryPosition") {
            None | Some("0") => Some(CardDest::LibraryTop),
            Some("-1") => Some(CardDest::LibraryBottom),
            Some(_) => {
                self.block("param:ChangeZone.LibraryPosition");
                None
            }
        }
    }

    /// "Sacrifice any number": Forge uses the count of the exact
    /// candidate pool as its upper bound. The player can only sacrifice
    /// permanents they control (CR 701.21a).
    pub(super) fn counts_all_choices(&mut self, name: &str, choices: &[Selector]) -> bool {
        let direct = name.starts_with("Count$Valid ");
        let value = if direct {
            name
        } else if let Some(value) = self.face.svars.get(name) {
            value
        } else {
            return false;
        };
        let Some(filter) = value.strip_prefix("Count$Valid ") else {
            return false;
        };
        if filter.contains(['$', '/']) || choices.is_empty() {
            return false;
        }
        let Some(counted) = self.card_alts(filter, false) else {
            return false;
        };
        let same = choices.len() == counted.len()
            && choices.iter().zip(&counted).all(|(s, c)| {
                matches!(s.controller, Who::Any | Who::You)
                    && *c
                        == Selector {
                            controller: Who::You,
                            ..s.clone()
                        }
            });
        if same && !direct {
            self.used_svars.insert(name.to_string());
        }
        same
    }

    /// CR 701.17c. A complete mill, choose and clear sequence keeps its
    /// candidates local to this resolution, including on repeated chapters.
    pub(super) fn imprinted_mill_recovery(&mut self, first: &'a Record) -> Option<Mode> {
        let n = first.get("NumCards")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Mill"),
                ("NumCards", n),
                ("Defined", "You"),
                ("Imprint", "True"),
                ("SubAbility", next),
            ],
        )?;
        let amount = n.parse::<u32>().ok().filter(|&n| n > 0)?;
        let take = self.sub(next)?;
        let filter = take.get("ChangeType")?;
        let after = take.get("SubAbility")?;
        require_fields(
            take,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard,Exile"),
                ("Destination", "Hand"),
                ("ChangeType", filter),
                ("Hidden", "True"),
                ("Optional", "True"),
                ("SubAbility", after),
            ],
        )?;
        require_fields(
            self.sub(after)?,
            &[("DB", "Cleanup"), ("ClearImprinted", "True")],
        )?;
        // A single restricted alternative. No unmarked branch can pull
        // another card out of a player's graveyard or the shared exile zone.
        let unmarked = filter.strip_suffix("+IsImprinted")?;
        if unmarked.contains(',') {
            return None;
        }
        let cards = self.card_alts(unmarked, true)?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::Mill {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(amount),
                })),
                Effect::RecoverMilled {
                    cards,
                    must: false,
                    up_to: None,
                },
            ]),
        })
    }

    // D-1825. Only the direct transition from the mill results
    // to the card(s) put into hand may replace this remembered set.
    pub(super) fn test_mill_recovery(&mut self, first: &'a Record, root: &str) -> Option<Mode> {
        let n = first.get("NumCards")?;
        let next = first.get("SubAbility")?;
        let mut fields = vec![
            (root, "Mill"),
            ("NumCards", n),
            ("RememberMilled", "True"),
            ("SubAbility", next),
        ];
        if first.get("Defined").is_some() {
            fields.push(("Defined", "You"));
        }
        require_fields(first, &fields)?;
        let amount = match n.parse::<u32>() {
            Ok(num @ 1..) => Amount::Fixed(num),
            Err(_)
                if self.in_trigger
                    && self.trig.amount == Some("TriggerCount$DamageAmount")
                    && self.svar(n) == self.trig.amount =>
            {
                Amount::TriggeringAmount
            }
            _ => return None,
        };
        let take = self.sub(next)?;
        let filter = take.get("ChangeType")?;
        let after = take.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChangeZone"),
            ("Origin", "Graveyard,Exile"),
            ("Destination", "Hand"),
            ("Hidden", "True"),
            ("ChangeType", filter),
            ("RememberChanged", "True"),
            ("ForgetOtherRemembered", "True"),
            ("SubAbility", after),
        ];
        let any = match take.get("ChangeNum") {
            None => false,
            Some("1") => {
                fields.push(("ChangeNum", "1"));
                false
            }
            Some(s)
                if s == n
                    && amount == Amount::TriggeringAmount
                    && self.oracle_says("any number") =>
            {
                fields.push(("ChangeNum", s));
                true
            }
            _ => return None,
        };
        require_fields(take, &fields)?;
        let cards = self.milled_filters(filter)?;
        let take = if any {
            Effect::RecoverAnyMilled(cards)
        } else {
            Effect::RecoverMilled {
                cards,
                must: false,
                up_to: None,
            }
        };
        let follow = self.sub(after)?;
        let end = follow.get("SubAbility")?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let returned = |card: Selector, reward: Effect| Effect::If {
            test: Condition::Compare {
                amount: Amount::Noted(vec![card]),
                cmp: Cmp::AtLeast,
                n: 1,
            },
            then: Box::new(reward),
        };
        let result = match follow.head()? {
            ("DB", "PutCounter") if root == "DB" && self.permanent() => {
                let mut fields = vec![
                    ("DB", "PutCounter"),
                    ("ConditionDefined", "Remembered"),
                    ("ConditionPresent", "Card"),
                    ("ConditionCompare", "EQ0"),
                    ("CounterType", "P1P1"),
                    ("SubAbility", end),
                ];
                if follow.get("Defined").is_some() {
                    fields.push(("Defined", "Self"));
                }
                if follow.get("CounterNum").is_some() {
                    fields.push(("CounterNum", "1"));
                }
                require_fields(follow, &fields)?;
                Effect::If {
                    test: Condition::Compare {
                        amount: Amount::Noted(Vec::new()),
                        cmp: Cmp::Exactly,
                        n: 0,
                    },
                    then: Box::new(Effect::PutCounters {
                        what: ObjRef::This,
                        kind: CounterKind::PlusOne,
                        count: Amount::Fixed(1),
                    }),
                }
            }
            ("DB", "GainLife") if !any => {
                let life = follow.get("LifeAmount")?;
                let test = follow.get("ConditionPresent")?;
                require_fields(
                    follow,
                    &[
                        ("DB", "GainLife"),
                        ("LifeAmount", life),
                        ("ConditionDefined", "Remembered"),
                        ("ConditionPresent", test),
                        ("SubAbility", end),
                    ],
                )?;
                let kind = test.strip_prefix("Card.")?;
                if !self.known.subtypes.contains(kind) {
                    return None;
                }
                returned(
                    Selector {
                        subtypes: vec![kind.into()],
                        ..Selector::default()
                    },
                    Effect::GainLife {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(life.parse().ok()?),
                    },
                )
            }
            ("DB", "Token") if !any => {
                let token = follow.get("TokenScript")?;
                let check = follow.get("ConditionCheckSVar")?;
                require_fields(
                    follow,
                    &[
                        ("DB", "Token"),
                        ("TokenScript", token),
                        ("TokenOwner", "You"),
                        ("ConditionCheckSVar", check),
                        ("ConditionSVarCompare", "GT0"),
                        ("SubAbility", end),
                    ],
                )?;
                let (kind, second) = self
                    .svar(check)?
                    .strip_prefix("Count$Valid ")?
                    .split_once(".YouCtrl/Plus.")?;
                if !self.known.subtypes.contains(kind)
                    || self.svar(second)?.strip_prefix("Remembered$Valid ")? != kind
                    || token.is_empty()
                    || token.contains(',')
                    || token == "Chosen"
                {
                    return None;
                }
                self.ordinary_token(token);
                let reward = Effect::CreateToken {
                    token: token.into(),
                    who: PlayerRef::You,
                    count: Amount::Fixed(1),
                };
                let card = Selector {
                    subtypes: vec![kind.into()],
                    ..Selector::default()
                };
                // A positive sum is a disjunction. If both tests
                // succeed the instruction still happens only once.
                Effect::IfElse {
                    test: Condition::Control {
                        what: Selector {
                            controller: Who::You,
                            ..card.clone()
                        },
                        at_least: 1,
                    },
                    then: Box::new(reward.clone()),
                    otherwise: Box::new(returned(card, reward)),
                }
            }
            _ => return None,
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::Mill {
                    who: PlayerRef::You,
                    amount,
                })),
                Effect::Note(Box::new(take)),
                result,
            ]),
        })
    }

    pub(super) fn milled_filters(&mut self, filter: &str) -> Option<Vec<Selector>> {
        let mut cards = self.resolving_filter(|tx| tx.card_alts(filter, true))?;
        if cards.is_empty() || !cards.iter().all(|s| s.noted == Some(true)) {
            self.block("ChangeZone:all alternatives must refer to milled cards");
            return None;
        }
        // The candidate list already narrows the choice to these cards.
        for card in &mut cards {
            card.noted = None;
        }
        // An unrestricted alternative already covers every candidate.
        if cards.contains(&Selector::default()) {
            cards.clear();
        }
        Some(cards)
    }

    /// D-375. Select only among the cards tracked by the preceding mill.
    pub(super) fn recover_milled(&mut self, rd: &Rd<'a>, chain: &Chain) -> Option<Effect> {
        rd.get("Origin");
        rd.get("Destination");
        let previous = match chain.effects.last() {
            Some(Effect::May(inner)) => Some(inner.as_ref()),
            other => other,
        };
        let paid = rd.rec.get("UnlessCost").is_some();
        let optional = rd.get("Optional");
        let required = rd.get("Mandatory");
        // D-1753. The maximum counts all remembered cards, so it
        // cannot cap the legal subset of public mill results.
        let any_tapped = rd.rec.get("Destination") == Some("Battlefield")
            && rd.rec.get("AnyNumber") == Some("True")
            && rd.rec.get("Tapped") == Some("True")
            && optional.is_none()
            && required.is_none()
            && !paid
            && rd.rec.get("ChangeNum").and_then(|s| self.svar(s)) == Some("Count$RememberedSize");
        let up_to = match rd.get("ChangeNum") {
            Some(_) if any_tapped => {
                rd.get("AnyNumber");
                rd.get("Tapped");
                None
            }
            None | Some("1") => None,
            Some(n)
                if optional.is_none()
                    && required.is_none()
                    && !paid
                    && let Ok(n @ 2..) = n.parse::<u8>() =>
            {
                Some(n)
            }
            _ => {
                self.block("ChangeZone:unsupported count or obligation after mill");
                return None;
            }
        };
        // D-1238. A combined mill needs a controller for the card
        // selected from the public destinations, possibly an opponent's.
        let collective = matches!(previous, Some(Effect::Note(inner))
            if matches!(inner.as_ref(), Effect::Mill { who: PlayerRef::Each, .. }))
            && rd.rec.get("Destination") == Some("Battlefield")
            && rd.get("GainControl") == Some("True");
        if !self.memory
            || self.in_effect
            || chain.noted_at != Some("Graveyard")
            || (!collective
                && !matches!(previous, Some(Effect::Note(inner)) if matches!(inner.as_ref(), Effect::Mill { who: PlayerRef::You, .. })))
            || rd.get("Hidden") != Some("True")
            || !matches!(optional, None | Some("True"))
            || !matches!(required, None | Some("True"))
            || optional.is_some() && (required.is_some() || paid)
            || paid
                && (rd.rec.get("UnlessSwitched") != Some("True")
                    || rd.rec.get("UnlessPayer") != Some("You"))
        {
            self.block("ChangeZone:expected cards from your preceding mill");
            return None;
        }
        let cards = self.milled_filters(rd.get("ChangeType")?)?;
        if rd.rec.get("Destination") == Some("Battlefield") {
            if paid
                || required.is_none() && up_to.is_none() && !any_tapped
                || any_tapped && collective
                || up_to.is_some() && !self.oracle_says("up to")
                || cards.is_empty()
                || cards.iter().any(|s| {
                    s.types.is_empty()
                        || s.types.iter().any(|kind| {
                            matches!(
                                kind,
                                CardType::Instant | CardType::Sorcery | CardType::Kindred
                            )
                        })
                })
            {
                self.block(
                    "ChangeZone:expected one mandatory or a bounded group of milled permanents",
                );
                return None;
            }
            return Some(match up_to {
                Some(up_to) => Effect::PutMilledPermanents { cards, up_to },
                None if any_tapped => Effect::PutAnyMilledTapped(cards),
                None => Effect::PutMilledPermanent(cards),
            });
        }
        Some(Effect::RecoverMilled {
            cards,
            must: paid || required.is_some(),
            up_to,
        })
    }

    /// A ChangeZone that chooses cards on resolution (Forge's
    /// "hidden-origin mode", docs/forge/effects.md §1): a library
    /// search, hand choices, or selected cards from public zones.
    pub(super) fn choose_cards(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        // D-1555. ChangeZoneEffect takes its hidden origin
        // and maximum from Origin and ChangeNum. Accept these
        // redundant annotations only when both agree.
        if triggered
            && self.in_trigger
            && rd.rec.get("Origin") == Some("Hand")
            && rd.rec.get("Destination") == Some("Battlefield")
            && rd.rec.get("ChangeNum") == Some("1")
            && rd.rec.get("ChangeType").is_some()
            && rd.rec.get("ChoiceZone") == Some("Hand")
            && rd.rec.get("Amount") == Some("1")
        {
            rd.get("ChoiceZone");
            rd.get("Amount");
        }
        let combined_entry = matches!(
            rd.rec.get("Origin"),
            Some("Hand,Graveyard" | "Graveyard,Hand")
        );
        if combined_entry
            && (rd.rec.get("Destination") != Some("Battlefield")
                || !matches!(rd.rec.get("Hidden"), None | Some("True"))
                || !matches!(rd.rec.get("Optional"), None | Some("True" | "You"))
                || !matches!(rd.rec.get("Tapped"), None | Some("True"))
                || !rd
                    .rec
                    .get("ChangeNum")
                    .is_none_or(|s| s == "X" || s.parse::<u32>().is_ok_and(|n| n > 0))
                || rd.rec.get("ChangeType").is_none()
                || [
                    "ValidTgts",
                    "Chooser",
                    "DefinedPlayer",
                    "AtRandom",
                    "Reveal",
                    "Mandatory",
                    "NoReveal",
                    "OriginAlternative",
                    "ShareLandType",
                    "GainControl",
                    "Shuffle",
                    "NoShuffle",
                    "ShuffleNonMandatory",
                    "Attacking",
                ]
                .iter()
                .any(|key| rd.rec.get(key).is_some()))
        {
            self.block("ChangeZone:unsupported hand and graveyard entry");
            return None;
        }
        let from = match rd.get("Origin") {
            Some("Library") => CardZone::Library,
            Some("Graveyard") => CardZone::Graveyard,
            Some("Battlefield") => CardZone::Battlefield,
            Some("Command") => CardZone::Command,
            _ => CardZone::Hand,
        };
        rd.get("Hidden");
        let public = matches!(
            from,
            CardZone::Graveyard | CardZone::Battlefield | CardZone::Command
        );
        // CR 115.1, 608.2d. One existing player target supplies
        // the whole graveyard. The controller, not the target, picks.
        if from == CardZone::Graveyard
            && rd.rec.head() == Some(("DB", "ChangeZone"))
            && let Some(kind) = rd
                .rec
                .get("ChangeType")
                .and_then(|f| f.strip_suffix(".TargetedPlayerCtrl"))
                .and_then(card_type)
            && card_model::KeepByType::PERMANENT_TYPES.contains(&kind)
            && matches!(
                chain.targets.as_slice(),
                [TargetFilter::Opponent | TargetFilter::Player]
            )
            && chain.groups.is_empty()
            && rd.rec.get("Hidden") == Some("True")
            && rd.rec.get("GainControl") == Some("True")
            && rd.rec.get("Destination") == Some("Battlefield")
            && matches!(rd.rec.get("Tapped"), None | Some("True"))
            && matches!(rd.rec.get("ChangeNum"), None | Some("1"))
            && matches!(rd.rec.get("Mandatory"), None | Some("True"))
        {
            rd.get("ChangeType");
            rd.get("ChangeNum");
            rd.get("Mandatory");
            rd.get("GainControl");
            rd.get("Destination");
            return Some(Effect::ChooseCards {
                who: PlayerRef::Target(0),
                from,
                cards: vec![Selector {
                    types: vec![kind],
                    ..Selector::default()
                }],
                count: Amount::Fixed(1),
                must: true,
                to: CardDest::Battlefield {
                    tapped: rd.get("Tapped").is_some(),
                },
                reveal: false,
                shuffle: false,
                optional: false,
                share_land_type: false,
                selection: None,
                by: Picker::Player(PlayerRef::You),
                shown: HandShown::No,
                search_also: Vec::new(),
                from_all: false,
                gain_control: true,
            });
        }
        // "Target opponent exiles a card from their hand": the targeted player's zone, and
        // the targeted player chooses (Forge's `Chooser$ Targeted`, docs/forge/effects.md §1).
        let targeted = rd.rec.get("ValidTgts").is_some();
        // D-117: "you choose a card from it", "search target player's library": the
        // activator picks in the target's zone (Forge's `Chooser$ You`, or no chooser and no
        // `DefinedPlayer$`, whose decider is the activator).
        let mut others = targeted && another_player_chooses(rd.rec);
        let target_slot = if targeted {
            rd.get("Chooser");
            if matches!(
                rd.rec.get("DefinedPlayer"),
                Some("Targeted" | "TargetedPlayer")
            ) {
                rd.get("DefinedPlayer");
            }
            Some(self.target(rd, chain, false)?)
        } else {
            None
        };
        // Whose zone: the activator's unless `DefinedPlayer$` says otherwise.
        let who = match rd.get("DefinedPlayer") {
            _ if target_slot.is_some() => PlayerRef::Target(target_slot?),
            None => PlayerRef::You,
            Some("Player") => PlayerRef::Each,
            Some("Opponent" | "Player.Opponent" | "Player.Other") => PlayerRef::EachOpponent,
            Some("ParentTarget") => self.parent_player(chain)?,
            Some("CardOwner")
                if !triggered
                    && self.permanent()
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && from == CardZone::Hand =>
            {
                PlayerRef::SourceOwner
            }
            // "Its controller searches their library": of the target, of the event's object.
            Some(name) => self.one_player(name, chain, triggered, "defined:player ")?,
        };
        // CR 608.2h. After returning the target, its owner picks
        // from their own hand. A token can no longer change zones.
        if !targeted
            && who == PlayerRef::OwnerOf(0)
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && from == CardZone::Hand
            && rd.rec.get("Destination") == Some("Exile")
            && rd.rec.get("DefinedPlayer") == Some("TargetedOwner")
            && rd.rec.get("Chooser") == Some("TargetedOwner")
            && rd.rec.get("Mandatory") == Some("True")
            && matches!(
                chain.effects.as_slice(),
                [Effect::ReturnToHand {
                    what: ObjRef::Target(0)
                }]
            )
        {
            rd.get("Chooser");
        }
        // D-1465. The damage recipient owns the library, while the
        // trigger controller searches it. This is not a targeted search.
        if triggered
            && !targeted
            && from == CardZone::Library
            && who == PlayerRef::TriggeringPlayer
            && rd.rec.get("Destination") == Some("Exile")
            && rd.rec.get("ChangeNum") == Some("1")
            && rd.rec.get("Chooser") == Some("You")
            && rd.rec.get("DefinedPlayer") == Some("TriggeredTarget")
        {
            rd.get("Chooser");
            others = true;
        }
        // D-1090. The specified host is part of entry. The Equipment
        // still enters if unable to attach, unlike an Aura (CR 303.4i).
        let attach = combined_entry && rd.rec.get("AttachedTo").is_some();
        // D-1127. The search compares the entering object and
        // current Auras. Its prescribed host is the trigger source.
        let attached_aura = from == CardZone::Library && rd.rec.get("AttachedTo").is_some();
        let filter = if attached_aura {
            if !triggered
                || !self.in_trigger
                || self.in_effect
                || self.in_delayed
                || self.granting != 0
                || !self.trig.entered
                || self.trig.it_is_this
                || !self.permanent()
                || require_fields(
                    rd.rec,
                    &[
                        ("DB", "ChangeZone"),
                        ("Origin", "Library"),
                        ("Destination", "Battlefield"),
                        (
                            "ChangeType",
                            "Aura.CanEnchantSource+cmcLEX+doesNotShareNameWith Aura.YouCtrl",
                        ),
                        ("ChangeNum", "1"),
                        ("ShuffleNonMandatory", "True"),
                        ("AttachedTo", "Self"),
                    ],
                )
                .is_none()
                || self.amount("X", chain) != Some(Amount::EnteringManaValue)
            {
                self.block("ChangeZone:unsupported attached Aura search");
                return None;
            }
            rd.get("AttachedTo");
            rd.get("ChangeType");
            Some("Aura")
        } else if attach {
            if !triggered
                || !self.in_trigger
                || self.in_effect
                || self.in_delayed
                || self.granting != 0
                || !self.trig.entered
                || !self.trig.it_is_this
                || rd.get("AttachedTo") != Some("Self")
                || rd.rec.get("ChangeNum") != Some("1")
                || rd.rec.get("SubAbility").is_some()
                || !self.permanent()
            {
                self.block("ChangeZone:unsupported entry host");
                return None;
            }
            Some(match rd.get("ChangeType")? {
                "Aura.CanEnchantSource,Equipment.CanEnchantSource"
                | "Equipment.CanEnchantSource,Aura.CanEnchantSource" => "Aura,Equipment",
                "Aura.CanEnchantSource" => "Aura",
                "Equipment.CanEnchantSource" => "Equipment",
                _ => {
                    self.block("ChangeZone:unsupported attached card filter");
                    return None;
                }
            })
        } else {
            rd.get("ChangeType")
        };
        // D-747. This is a single search with a slot for each
        // quality. Each slot has an independent hidden-zone miss.
        let each = filter.and_then(|f| f.strip_prefix("EACH "));
        // D-1091. The valid permanent is evaluated on the battlefield
        // when the search happens. It may just have become legendary.
        let colors = filter.and_then(|f| f.strip_prefix("Card.SharesColorWith Valid "));
        // D-1670. The type comparison and the mana value, when
        // present, are conjunctive restrictions on the same card.
        let related = match filter {
            Some("Creature.cmcEQX+sharesCreatureTypeWith Sacrificed") => Some("Creature.cmcEQX"),
            Some("Creature.sharesCreatureTypeWith Sacrificed") => Some("Creature"),
            _ => None,
        };
        let cards = if let Some(base) = related {
            if from != CardZone::Library
                || targeted
                || who != PlayerRef::You
                || rd.rec.get("Destination") != Some("Battlefield")
                || !matches!(rd.rec.get("ChangeNum"), None | Some("1"))
                || [
                    "DifferentNames",
                    "WithTotalCMC",
                    "OriginAlternative",
                    "ShareLandType",
                    "Mandatory",
                    "AtRandom",
                    "NoShuffle",
                    "AttachAfter",
                    "DestinationAlternative",
                ]
                .iter()
                .any(|key| rd.rec.get(key).is_some())
            {
                self.block("ChangeZone:unsupported shared creature type search");
                return None;
            }
            Some(self.resolving_filter(|tx| tx.card_alts(base, true))?)
        } else if let Some(permanent) = colors {
            if from != CardZone::Library
                || who != PlayerRef::You
                || targeted
                || rd.rec.get("Destination") != Some("Hand")
                || !matches!(permanent.split_once('.'),Some((kind,"Legendary+YouCtrl"|"YouCtrl+Legendary"|"YouCtrl")) if card_type(kind).is_some_and(|t|card_model::KeepByType::PERMANENT_TYPES.contains(&t)))
                || [
                    "DifferentNames",
                    "WithTotalCMC",
                    "OriginAlternative",
                    "ShareLandType",
                    "Mandatory",
                    "AtRandom",
                    "NoReveal",
                    "NoShuffle",
                ]
                .iter()
                .any(|k| rd.rec.get(k).is_some())
            {
                self.block("ChangeZone:unsupported shared color search");
                return None;
            }
            Some(vec![self.selector(permanent)?])
        } else if let Some(list) = each {
            let kinds = list.split('&').map(str::trim).collect::<Vec<_>>();
            if from != CardZone::Library
                || targeted
                || who != PlayerRef::You
                || !(2..=5).contains(&kinds.len())
                || !matches!(rd.rec.get("ChangeNum"), None | Some("1"))
                || kinds
                    .iter()
                    .any(|kind| kind.is_empty() || kind.contains(','))
                || [
                    "ShareLandType",
                    "DifferentNames",
                    "Mandatory",
                    "AtRandom",
                    "NoShuffle",
                    "NoReveal",
                    "OriginAlternative",
                ]
                .iter()
                .any(|key| rd.rec.get(key).is_some())
            {
                self.block("ChangeZone:incompatible EACH search");
                return None;
            }
            let cards = self.resolving_filter(|tx| tx.card_alts(&kinds.join(","), true))?;
            if cards.len() != kinds.len()
                || cards
                    .iter()
                    .any(|s| s == &Selector::default() || s.noted.is_some())
            {
                self.block("ChangeZone:EACH needs specified qualities");
                return None;
            }
            Some(cards)
        } else {
            match filter {
                None => Some(Vec::new()),
                Some(f)
                    if from == CardZone::Library
                        && let Some(pair) = Self::paired_subtypes(f) =>
                {
                    Some(vec![pair])
                }
                Some(f)
                    if from == CardZone::Library
                        && f.split(',').any(|s| s.trim().ends_with(".hasManaAbility")) =>
                {
                    // D-520. Only the actual card as it exists in
                    // the library, never a look-back or layer filter.
                    let mut choices = Vec::new();
                    for text in f.split(',').map(str::trim) {
                        if let Some(base) = text.strip_suffix(".hasManaAbility") {
                            if base != "Card" && card_type(base).is_none() {
                                self.block("ChangeZone:mana ability filter");
                                return None;
                            }
                            let mut sel = self.card_selector(base)?;
                            sel.mana_test = Some(card_model::ManaTest::HasManaAbility);
                            choices.push(sel);
                        } else {
                            let other = self.card_alts(text, true)?;
                            if other.is_empty() {
                                self.block("ChangeZone:unrestricted alternative");
                                return None;
                            }
                            choices.extend(other);
                        }
                    }
                    Some(choices)
                }
                Some(f) => {
                    self.resolving_filter(|tx| tx.card_alts(f, from != CardZone::Battlefield))
                }
            }
        };
        // Choosing among "those cards" (D-069) looks at nothing new.
        if cards
            .as_ref()
            .is_some_and(|c| !c.is_empty() && c.iter().all(|s| s.noted == Some(true)))
        {
            rd.get("NoLooking");
        }
        // D-169. In a public zone, DefinedPlayer limits each choice
        // to that player's cards. Without it one player chooses from
        // a shared pool (equivalent to their own for a YouCtrl filter).
        let defined = rd.rec.get("DefinedPlayer");
        let from_all = public
            && defined.is_none()
            && !targeted
            && !cards
                .as_ref()
                .is_some_and(|c| !c.is_empty() && c.iter().all(|s| s.controller == Who::You));
        let public_picker = if public && !targeted {
            match rd.get("Chooser") {
                None => None,
                Some(c)
                    if Some(c) == defined
                        && !matches!(who, PlayerRef::Each | PlayerRef::EachOpponent) =>
                {
                    None
                }
                Some("DefendingPlayer") if defined == Some("TriggeredDefendingPlayer") => None,
                Some("You") if who == PlayerRef::You => None,
                Some("You") => Some(Picker::Player(PlayerRef::You)),
                Some(other) => {
                    self.block(format!("ChangeZone:public chooser {}", shape(other)));
                    return None;
                }
            }
        } else {
            None
        };
        if public
            && (rd.rec.get("Hidden") != Some("True")
                || targeted && defined.is_none()
                || !matches!(rd.rec.get("Mandatory"), None | Some("True"))
                || !matches!(rd.rec.get("Tapped"), None | Some("True"))
                || !matches!(rd.rec.get("Optional"), None | Some("True")))
        {
            self.block("ChangeZone:public choice flags or target");
            return None;
        }
        // D-682. NumCards$ 1 on a single library search restates
        // the usual ChangeNum default. Reject contradictory counts.
        if from == CardZone::Library
            && rd.rec.get("Destination") == Some("Hand")
            && rd.rec.get("ChangeNum").is_none()
            && rd.rec.get("NumCards") == Some("1")
        {
            rd.get("NumCards");
        }
        let number = rd.get("ChangeNum").unwrap_or("1");
        // D-801. WithTotalCMC limits the entire group. A
        // matching count of all candidates denotes any number.
        let total = match rd.get("WithTotalCMC") {
            Some(text) => match text.parse::<u32>() {
                Ok(n) => Some(n),
                Err(_) => {
                    self.block("ChangeZone:variable total mana value");
                    return None;
                }
            },
            None => None,
        };
        let count = if total.is_some() && number.parse::<u32>().is_err() {
            let base = match from {
                CardZone::Library => "Count$ValidLibrary ",
                CardZone::Graveyard => "Count$ValidGraveyard ",
                _ => {
                    self.block("ChangeZone:total mana value zone");
                    return None;
                }
            };
            if !matches!(rd.get("AnyNumber"), None | Some("True"))
                || filter.is_none()
                || self.svar(number)?.strip_prefix(base) != filter
            {
                self.block("ChangeZone:total mana value needs the same counting filter");
                return None;
            }
            // A private search must not expose the number of
            // matching cards by skipping the final choice.
            Some(if from == CardZone::Library {
                Amount::LibraryOf(PlayerRef::You)
            } else {
                Amount::CardsIn {
                    zone: from,
                    cards: cards.clone()?,
                }
            })
        } else if each.is_some() {
            Some(Amount::Fixed(cards.as_ref()?.len() as u32))
        } else {
            self.amount(number, chain)
        };
        // Without `Mandatory$` every pick may be declined (CR 701.23b).
        let must = rd.get("Mandatory").is_some();
        let mut depth = None;
        let to = match rd.get("Destination") {
            Some("Battlefield") => Some(CardDest::Battlefield {
                tapped: rd.get("Tapped").is_some(),
            }),
            Some("Hand") => Some(CardDest::Hand),
            Some("Graveyard") => Some(CardDest::Graveyard),
            Some("Exile") => Some(CardDest::Exile),
            Some("Library") if from == CardZone::Library => {
                let (dest, below) = self.library_depth(rd)?;
                depth = (below > 0).then_some(below);
                Some(dest)
            }
            Some("Library") => self.library_position(rd),
            other => {
                self.block(format!("ChangeZone:->{}", other.unwrap_or("?")));
                None
            }
        };
        let to = to?;
        if rd
            .rec
            .get("Tapped")
            .is_some_and(|value| value != "True" || !matches!(to, CardDest::Battlefield { .. }))
        {
            self.block("param:ChangeZone.Tapped");
            return None;
        }
        // `Reorder$`: the player who chose the cards puts them on their library "in any
        // order" (Brainstorm). The engine always has them ordered by that player — the
        // owner, CR 401.4 — so it only needs to be where they go to a library.
        if rd.get("Reorder").is_some()
            && !matches!(to, CardDest::LibraryTop | CardDest::LibraryBottom)
        {
            self.block("param:ChangeZone.Reorder not to a library");
            return None;
        }
        // Forge reveals what was found when a quality was asked for and the cards don't
        // go to the battlefield ("search for a creature card, reveal it, …"). Revealing is
        // an action of its own (CR 701.20): only on the way to a hidden zone (a card put
        // into a graveyard or exile becomes public by arriving there), and only where the
        // card says so.
        let restricted = filter.is_some_and(|f| f.trim() != "Card");
        let forge_reveals = rd.get("NoReveal").is_none()
            && (rd.get("Reveal").is_some()
                || (restricted && !matches!(to, CardDest::Battlefield { .. })));
        let reveal = !public && forge_reveals && hidden_dest(to) && self.oracle_reveals();
        // A library that was searched is shuffled (CR 701.23, the effects all say so)
        // unless the script says not to. `ShuffleNonMandatory$` only matters when a player
        // can't search at all, which nothing in this engine causes.
        rd.get("ShuffleNonMandatory");
        let no_shuffle = rd.get("NoShuffle").is_some() || rd.get("Shuffle") == Some("False");
        // An owner's hand to their library. CR 701.24c–d:
        // one shuffle of the receiving library even for no cards.
        let shuffle_hand = from == CardZone::Hand
            && to == CardDest::LibraryTop
            && rd.rec.get("Shuffle") == Some("True")
            && rd.rec.get("NoShuffle").is_none()
            && rd.rec.get("Reorder").is_none()
            && rd.rec.get("LibraryPosition").is_none()
            && !targeted
            && who == PlayerRef::You
            && !reveal
            && rd.rec.get("AtRandom").is_none();
        if let Some(v) = rd.rec.get("Shuffle")
            && !shuffle_hand
            && (from != CardZone::Library || !matches!(v, "True" | "False"))
        {
            self.block("param:ChangeZone.Shuffle");
            return None;
        }
        let shuffle = shuffle_hand || (from == CardZone::Library && !no_shuffle);
        // "… that share a land type" (CR 205.3i).
        let share_land_type = rd.get("ShareLandType").is_some();
        let selection = match rd.get("DifferentNames") {
            // D-1452. Only a mandatory private one-card search
            // followed by its own shuffle has this placement.
            _ if let Some(below) = depth => {
                let pos = rd.get("LibraryPosition")?;
                require_fields(
                    rd.rec,
                    &[
                        ("SP", "ChangeZone"),
                        ("Origin", "Library"),
                        ("Destination", "Library"),
                        ("LibraryPosition", pos),
                        ("ChangeType", "Card"),
                        ("ChangeNum", "1"),
                        ("Mandatory", "True"),
                    ],
                )
                .or_else(|| {
                    self.block("ChangeZone:expected an unrestricted search at depth");
                    None
                })?;
                if below == u32::MAX {
                    self.block("ChangeZone:unsupported search depth");
                    return None;
                }
                Some(card_model::CardSelectionRule::LibraryBelow(below))
            }
            None if let Some(limit) = total
                && each.is_none()
                && !share_land_type
                && !targeted
                && !must
                && !from_all
                && public_picker.is_none()
                && who == PlayerRef::You
                && matches!(from, CardZone::Library | CardZone::Graveyard)
                && matches!(to, CardDest::Battlefield { .. })
                && (from != CardZone::Library || shuffle)
                && cards.as_ref().is_some_and(|v| !v.is_empty())
                && rd.rec.get("AtRandom").is_none()
                && rd.rec.get("OriginAlternative").is_none() =>
            {
                Some(card_model::CardSelectionRule::TotalManaValue(limit))
            }
            _ if total.is_some() => {
                self.block("ChangeZone:incompatible total mana value choice");
                return None;
            }
            None if each.is_some()
                && shuffle
                && (matches!(to, CardDest::Battlefield { .. } | CardDest::Graveyard)
                    || to == CardDest::Hand && reveal) =>
            {
                Some(card_model::CardSelectionRule::OnePerFilter)
            }
            None if each.is_some() => {
                self.block("ChangeZone:EACH destination or reveal");
                return None;
            }
            None if related.is_some() => {
                Some(card_model::CardSelectionRule::SharesCreatureTypeWithSacrifice)
            }
            None if colors.is_some() => {
                Some(card_model::CardSelectionRule::SharesColorWithPermanent)
            }
            None if rd.rec.get("DestinationAlternative") == Some("Graveyard") => {
                if from != CardZone::Library
                    || targeted
                    || who != PlayerRef::You
                    || to != CardDest::Hand
                    || !shuffle
                    || count != Some(Amount::Fixed(1))
                    || from_all
                    || share_land_type
                    || self.memory
                    || (if restricted { !reveal || must } else { !must })
                    || [
                        "AtRandom",
                        "OriginAlternative",
                        "Optional",
                        "GainControl",
                        "DestAltSVar",
                        "AlternativeDecider",
                        "AttachAfter",
                    ]
                    .iter()
                    .any(|key| rd.rec.get(key).is_some())
                {
                    self.block("ChangeZone:expected one library card to hand or graveyard");
                    return None;
                }
                rd.get("DestinationAlternative");
                Some(card_model::CardSelectionRule::HandOrGraveyard)
            }
            None if rd.rec.get("AttachAfter").is_some() => {
                if rd.get("AttachAfter") != Some("Creature.YouCtrl")
                    || from != CardZone::Library
                    || targeted
                    || who != PlayerRef::You
                    || to != (CardDest::Battlefield { tapped: false })
                    || !shuffle
                    || must
                    || from_all
                    || share_land_type
                    || count != Some(Amount::Fixed(1))
                    || !matches!(
                        filter,
                        Some("Card.Equipment+YouOwn" | "Equipment.YouOwn" | "Equipment")
                    )
                    || [
                        "AtRandom",
                        "OriginAlternative",
                        "SubAbility",
                        "Optional",
                        "GainControl",
                    ]
                    .iter()
                    .any(|key| rd.rec.get(key).is_some())
                {
                    self.block("ChangeZone:unsupported attachment after search");
                    return None;
                }
                Some(card_model::CardSelectionRule::AttachEquipmentAfterEntry)
            }
            None if attached_aura => {
                Some(card_model::CardSelectionRule::DistinctAuraWithinEnteringManaValue)
            }
            None if attach => Some(card_model::CardSelectionRule::AttachToSource),
            None => None,
            Some("True")
                if !share_land_type
                    && !must
                    && !targeted
                    && who == PlayerRef::You
                    && matches!(from, CardZone::Library | CardZone::Graveyard)
                    && rd.rec.get("AtRandom").is_none()
                    && !from_all
                    && cards.as_ref().is_some_and(|v| !v.is_empty()) =>
            {
                Some(card_model::CardSelectionRule::DifferentNames)
            }
            _ => {
                self.block("ChangeZone:incompatible different names");
                return None;
            }
        };
        // "May search": Forge asks each searching player (docs/forge/effects.md §1), before
        // anything is looked at.
        // D-1049. Choosing zero cards already declines a combined entry.
        let optional = rd.get("Optional").is_some() && !combined_entry;
        // D-117: who picks, and how another player's hand is shown to them.
        let random = match rd.get("AtRandom") {
            None => false,
            Some("True") if from != CardZone::Library && !share_land_type => true,
            Some(_) => {
                self.block("param:ChangeZone.AtRandom");
                return None;
            }
        };
        let (by, shown, must) = if random {
            if !self.oracle_says("at random") {
                self.block("ChangeZone:at random differs from the card");
                return None;
            }
            (Picker::Random, HandShown::No, must)
        } else if others {
            // "You may choose a card from it" (`Optional$` from a hand) is a choice of none
            // or one, not a question asked before looking.
            if share_land_type || (optional && from != CardZone::Hand) {
                self.block("ChangeZone:another player's cards, optional");
                return None;
            }
            match from {
                CardZone::Hand => {
                    let Some(shown) = self.hand_shown_by_oracle() else {
                        self.block(
                            "ChangeZone:another player's hand neither revealed nor looked at",
                        );
                        return None;
                    };
                    // Choosing from a hand shown is no search (CR 701.23b doesn't apply):
                    // a card that qualifies is chosen unless the card says "may".
                    let may = self.oracle_says("you may")
                        && !(must
                            && !triggered
                            && self.in_spell
                            && self.mandatory_exile_before_gift_cast().is_some());
                    if (may && must) || (optional && !may) {
                        self.block("ChangeZone:may differs from the card");
                        return None;
                    }
                    (Picker::Player(PlayerRef::You), shown, !may)
                }
                // "Search target player's library for a card / three cards": a plain
                // quantity must be found (CR 701.23d), "up to" or a stated quality needn't
                // be (701.23b).
                _ => {
                    let plain = cards.as_ref().is_some_and(Vec::is_empty);
                    let must = must || (plain && !self.oracle_says("up to"));
                    (Picker::Player(PlayerRef::You), HandShown::No, must)
                }
            }
        } else {
            (Picker::Owner, HandShown::No, must)
        };
        if (from_all || public_picker.is_some())
            && (random
                || share_land_type
                || matches!(to, CardDest::LibraryTop | CardDest::LibraryBottom)
                || (public_picker.is_some() && optional))
        {
            self.block("ChangeZone:public choice combination");
            return None;
        }
        let by = public_picker.unwrap_or(by);
        let gain_control = if from == CardZone::Library
            && matches!(to, CardDest::Battlefield { .. })
            && by == Picker::Player(PlayerRef::You)
            && matches!(who, PlayerRef::Target(_))
            && rd.rec.get("GainControl").is_some()
        {
            // D-1100. The searcher puts the card onto the
            // battlefield under their control. Ownership is unchanged.
            if rd.get("GainControl") != Some("True")
                || count != Some(Amount::Fixed(1))
                || must
                || !shuffle
                || !matches!(rd.rec.get("Tapped"), None | Some("True"))
                || !cards.as_ref().is_some_and(|list| {
                    !list.is_empty()
                        && list.iter().all(|s| {
                            !s.types.is_empty()
                                && s.types
                                    .iter()
                                    .all(|t| card_model::KeepByType::PERMANENT_TYPES.contains(t))
                                && s.noted.is_none()
                        })
                })
            {
                self.block("ChangeZone:foreign library entry");
                return None;
            }
            true
        } else if from == CardZone::Graveyard && matches!(to, CardDest::Battlefield { .. }) {
            match rd.get("GainControl") {
                None if from_all || public_picker.is_some() => {
                    self.block("ChangeZone:foreign return controller");
                    return None;
                }
                // D-618. CR 400.3, 110.2a. A creature card chosen
                // in your graveyard belongs to you. Preserve the
                // explicit controller in both text and entry.
                None if who==PlayerRef::You && by==Picker::Owner && must && !optional
                    && to==(CardDest::Battlefield{tapped:false})
                    && count==Some(Amount::Fixed(1))
                    && chain.noted_at==Some("Graveyard")
                    && filter==Some("Creature.!token+IsRemembered+YouOwn")
                    && self.oracle_says("return a creature card put into your graveyard this way to the battlefield under your control")
                    => true,
                None => false,
                Some("True") if who == PlayerRef::You || by == Picker::Player(PlayerRef::You) => {
                    true
                }
                _ => {
                    self.block("param:ChangeZone.GainControl");
                    return None;
                }
            }
        } else {
            false
        };
        // D-190. The counters belong to the card's entry, before any
        // choices or triggers that look at it as a permanent (CR 122.6).
        let to = if let CardDest::Battlefield { tapped } = to
            && by.is_owner()
            && count == Some(Amount::Fixed(1))
            && (from == CardZone::Library
                && matches!(who, PlayerRef::You | PlayerRef::ControllerOf(_))
                || from == CardZone::Graveyard && who == PlayerRef::You && !from_all
                || combined_entry)
        {
            match self.move_with_counters(rd, true)?.as_slice() {
                [] => to,
                [(kind, number)] => CardDest::BattlefieldWithCounters {
                    tapped,
                    kind: *kind,
                    number: *number,
                },
                _ => {
                    self.block("ChangeZone:zone choice requires one kind of entry counter");
                    return None;
                }
            }
        } else {
            to
        };
        let search_also = match rd.get("OriginAlternative") {
            None if combined_entry => vec![CardZone::Graveyard],
            None => Vec::new(),
            Some(zones) => {
                // CR 701.23. Only a single, restricted search of
                // the player's own zones. The shuffle is conditional.
                let alternatives = match zones {
                    "Graveyard" => vec![CardZone::Graveyard],
                    "Hand" => vec![CardZone::Hand],
                    "Graveyard,Hand" => vec![CardZone::Graveyard, CardZone::Hand],
                    _ => {
                        self.block("ChangeZone:unsupported alternative search zones");
                        return None;
                    }
                };
                if from != CardZone::Library
                    || who != PlayerRef::You
                    || !by.is_owner()
                    || !matches!(to, CardDest::Hand | CardDest::Battlefield { .. })
                    || to == CardDest::Hand && alternatives.contains(&CardZone::Hand)
                    || count != Some(Amount::Fixed(1))
                    || !restricted
                    || !shuffle
                    || share_land_type
                    || must
                    || targeted
                    || !matches!(rd.rec.get("Optional"), None | Some("True"))
                    || !matches!(rd.rec.get("ShuffleNonMandatory"), None | Some("True"))
                    || optional && !self.oracle_says("may search")
                    || self.oracle_says("search your library for up to")
                {
                    self.block("ChangeZone:unsupported alternative search");
                    return None;
                }
                alternatives
            }
        };
        // CR 508.4. A direct attack against an opponent can specify
        // that opponent. Otherwise choose a defender on entry.
        let to = if let Some(attack) = rd.get("Attacking") {
            // D-2253. This limit is computed by the hand choice on
            // resolution. Preserve the destination when the sentence
            // continues with a definition of X.
            let counted = attack == "True"
                && !self.optional_trigger
                && rd.rec.get("Optional") == Some("True")
                && rd.rec.get("AtEOT").is_none()
                && self.oracle_says("from your hand onto the battlefield tapped and attacking, where x is the number of attacking creatures you control.")
                && cards.as_deref() == Some(&[Selector {
                    types: vec![CardType::Creature],
                    mana_value_at_most: Some(Box::new(Amount::Count(Selector {
                        types: vec![CardType::Creature],
                        controller: Who::You,
                        attacking: Some(true),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }][..]);
            // D-2296. The draw is mandatory. Only the subsequent
            // hand choice is optional and uses the source's power.
            let after_draw = attack == "True"
                && !self.optional_trigger
                && rd.rec.get("Optional").is_none()
                && rd.rec.get("AtEOT").is_none()
                && matches!(chain.effects.as_slice(), [Effect::Draw {
                    who: PlayerRef::You, amount: Amount::Fixed(1)
                }])
                && cards.as_deref() == Some(&[Selector {
                    types: vec![CardType::Creature],
                    controller: Who::You,
                    mana_value_at_most: Some(Box::new(Amount::SourcePower)),
                    ..Default::default()
                }])
                && self.oracle_says("draw a card, then you may put ")
                && self.oracle_says(&format!(
                    "from your hand onto the battlefield tapped and attacking, where x is {}'s power.",
                    self.face.name.to_lowercase().replace('’', "'")
                ));
            if !triggered
                || !self.in_trigger
                || self.in_delayed
                || self.in_effect
                || self.granting != 0
                || !self.trig.it_is_this
                || !self.trig.it.contains(&"TriggeredAttacker")
                || !chain.effects.is_empty() && !after_draw
                || !chain.targets.is_empty()
                || rd.rec.get("SubAbility").is_some()
                || rd.rec.get("DefinedPlayer").is_some()
                || from != CardZone::Hand
                || who != PlayerRef::You
                || by != Picker::Owner
                || count != Some(Amount::Fixed(1))
                || must
                || optional && !counted
                || reveal
                || shuffle
                || share_land_type
                || selection.is_some()
                || to != (CardDest::Battlefield { tapped: true })
                || rd.rec.get("Tapped") != Some("True")
                || !cards.as_ref().is_some_and(|alts| {
                    !alts.is_empty() && alts.iter().all(|s| s.types.contains(&CardType::Creature))
                })
                || !self.oracle_says("you may put ")
            {
                self.block("ChangeZone:expected one creature from hand on attack");
                return None;
            }
            let fixed_defender = match attack {
                "True" if counted || after_draw => false,
                "True"
                    if self.oracle_says(
                        "from your hand onto the battlefield tapped and attacking.",
                    ) && matches!(rd.rec.get("AtEOT"), None | Some("Hand")) =>
                {
                    false
                }
                "TriggeredDefender"
                    if self.oracle_says(
                        "from your hand onto the battlefield tapped and attacking that opponent.",
                    ) && rd.rec.get("AtEOT").is_none() =>
                {
                    true
                }
                _ => {
                    self.block("ChangeZone:unknown attack destination");
                    return None;
                }
            };
            CardDest::BattlefieldAttacking { fixed_defender }
        } else {
            to
        };
        // CR 603.5. A zero-card hand choice already declines the
        // entry. Avoid prompting for the same decision twice.
        let optional = optional && !matches!(to, CardDest::BattlefieldAttacking { .. });
        // CR 607.2a. A single card from the controller's hand.
        // The optional trigger already offers the decision to decline.
        let link = self.face.abilities.iter().any(Self::return_link);
        let imprint = match rd.get("Imprint") {
            None if link
                && self.optional_trigger
                && self.in_trigger
                && self.trig.entered
                && self.trig.it_is_this
                && from == CardZone::Hand
                && to == CardDest::Exile
                && !must
                && count == Some(Amount::Fixed(1))
                && by == Picker::Owner
                && who == PlayerRef::You
                && !optional
                && !targeted =>
            {
                true
            }
            None => false,
            Some("True")
                if self.in_trigger
                    && self.optional_trigger
                    && !must
                    && Self::reads_imprint(self.face)
                    && from == CardZone::Hand
                    && to == CardDest::Exile
                    && count == Some(Amount::Fixed(1))
                    && by == Picker::Owner
                    && who == PlayerRef::You
                    && !optional
                    && !targeted =>
            {
                true
            }
            _ => {
                self.block("ChangeZone:imprint");
                return None;
            }
        };
        let effect = Effect::ChooseCards {
            from_all,
            gain_control,
            search_also,
            who,
            from,
            cards: cards?,
            count: count?,
            must: imprint || must,
            to,
            reveal,
            shuffle,
            optional: optional && who != PlayerRef::You && by.is_owner(),
            share_land_type,
            selection,
            by,
            shown,
        };
        if imprint {
            return Some(Effect::Imprint(Box::new(effect)));
        }
        // "You may search…": one yes/no of the controller's.
        if optional && by.is_owner() {
            return Some(if who == PlayerRef::You {
                Effect::May(Box::new(effect))
            } else {
                effect
            });
        }
        // The card says "you may search" where the script has a plain search: Forge lets
        // the search find nothing and always shuffles, the card lets the player leave the
        // library alone. If each instruction is optional, each searcher
        // decides separately. Do not guess which one in a mixed pair.
        let oracle = self.face.oracle.as_deref().unwrap_or("").to_lowercase();
        let says_may = oracle.matches("may search").count();
        if from != CardZone::Library || self.optional_trigger || says_may == 0 {
            return Some(effect);
        }
        let searches = self
            .face
            .abilities
            .iter()
            .chain(self.records.iter().map(|(_, r)| r))
            .filter(|r| {
                r.head().is_some_and(|h| h.1 == "ChangeZone") && r.get("Origin") == Some("Library")
            })
            .count();
        if (says_may == 1 && searches == 1)
            || (says_may == 2 && searches == 2 && oracle.matches("search ").count() == 2)
        {
            // "You may search", or "that player may search": the searcher decides.
            Some(match effect {
                Effect::ChooseCards {
                    who: PlayerRef::You,
                    ..
                } => Effect::May(Box::new(effect)),
                Effect::ChooseCards {
                    who,
                    from,
                    cards,
                    count,
                    must,
                    to,
                    reveal,
                    shuffle,
                    share_land_type,
                    selection,
                    by,
                    shown,
                    ..
                } if by.is_owner() => Effect::ChooseCards {
                    who,
                    from,
                    cards,
                    count,
                    must,
                    to,
                    reveal,
                    shuffle,
                    optional: true,
                    share_land_type,
                    selection,
                    by,
                    shown,
                    search_also: Vec::new(),
                    from_all: false,
                    gain_control: false,
                },
                Effect::ChooseCards { .. } => {
                    self.block("ChangeZone:optional search differs from the card");
                    return None;
                }
                other => other,
            })
        } else {
            self.block("ChangeZone:optional search differs from the card");
            None
        }
    }
}

//! Read costs, timing limits, cost substitutions and optional payments.
//! The spell and ability readers use these same checks.

use super::{
    Alt, Rd, Record, Tx, compound_symbol, cost_tokens, mana_cost, player_word,
    printed_keyword_cost, require_fields,
};
use card_model::{
    AbilityDef, ActivationZone, AltCost, AltKind, Amount, Body, Cmp, Condition, CopyWhat, Cost,
    CostChoice, CounterKind, DamageBy, Effect, GraveyardExile, ManaCost, Mode, PlayerRef, Selector,
    TargetFilter, TargetRef, Timing, Who,
};

impl<'a> Tx<'a> {
    /// CR 702.167. The minimum belongs to the group of materials,
    /// independently of the mana price verified against printed text.
    pub(super) fn craft(&mut self, raw: &str) -> Option<AbilityDef> {
        use super::{card_type, positive_keyword_number};

        let (price, materials) = raw.split_once(" ExileCtrlOrGrave<")?;
        let (price, minimum) = match price.rsplit_once(" XMin") {
            Some((price, n)) => (price, Some(positive_keyword_number(n)?)),
            None => (price, None),
        };
        let mana = mana_cost(price).ok()??;
        if mana.has_x() || mana.symbols.is_empty() {
            return None;
        }
        let oracle = self.face.oracle.as_deref();
        if let Some(count) = minimum {
            if self.svar("X") != Some("Count$xPaid") {
                return None;
            }
            let what = match materials {
                "X/Permanent.Other+nonLand+hasAbility Activated/nonlands with activated abilities>" => {
                    Selector::nonland_with_activation()
                }
                typed => Selector {
                    types: vec![card_type(
                        typed.strip_prefix("X/")?.strip_suffix(".Other>")?,
                    )?],
                    other: true,
                    ..Selector::default()
                },
            };
            let choice = CostChoice {
                count,
                what: vec![what],
            };
            let label = card_model::describe::craft_minimum_keyword(&choice)?;
            return (printed_keyword_cost(oracle, &label).as_ref() == Some(&mana))
                .then(|| AbilityDef::craft_at_least(mana, choice));
        }
        let (n, material) = materials.strip_suffix(".Other>")?.split_once('/')?;
        let count = positive_keyword_number(n)?;
        let what = if let Some(t) = card_type(material) {
            Selector {
                types: vec![t],
                other: true,
                ..Selector::default()
            }
        } else if card_model::LAND_TYPES.contains(&material) {
            Selector {
                subtypes: vec![material.to_string()],
                other: true,
                ..Selector::default()
            }
        } else {
            return None;
        };
        let choice = CostChoice {
            count,
            what: vec![what],
        };

        let label = card_model::describe::craft_keyword(&choice)?;
        (printed_keyword_cost(oracle, &label).as_ref() == Some(&mana))
            .then(|| AbilityDef::craft(mana, choice))
    }

    /// CR 400.7e, 603.6c: a death trigger can still find the card in its
    /// owner's graveyard. This form names the object, irrespective of payer.
    pub(super) fn resolution_cost(&mut self, text: &str) -> Option<Cost> {
        if text == "Forage" && self.in_trigger {
            return Some(Cost {
                forage: true,
                ..Cost::default()
            });
        }
        // D-1122. Hand is a pseudo-type. Both spellings require
        // the entire current hand, even when it is empty.
        if matches!(text, "Discard<0/Hand>" | "Discard<1/Hand>") {
            return Some(Cost {
                discard_hand: true,
                ..Cost::default()
            });
        }
        if let Some(cost) = Self::waterbend(text) {
            return Some(cost);
        }
        if self.in_trigger
            && self.trig.died_self
            && text == "ExileAnyGrave<1/Card.TriggeredNewCard>"
        {
            return Some(Cost {
                exile_from_graveyard: Some(GraveyardExile::DyingSource),
                ..Cost::default()
            });
        }
        self.cost(text)
    }

    pub(super) fn cost(&mut self, text: &str) -> Option<Cost> {
        self.parse_cost(text, false)
    }

    // CR 107.3a, 602.2b. X is announced for a spell or nonmana
    // activation. Other payments (including resolution costs and
    // mana abilities) need their own definition and payment timing.
    pub(super) fn parse_cost(&mut self, text: &str, announce_x: bool) -> Option<Cost> {
        let mut cost = Cost::default();
        let mut mana = String::new();
        for tok in cost_tokens(text) {
            let kind = tok.split('<').next().unwrap_or(tok);
            // `Name<Amount/Type/Description>`: the description is text only.
            let args: Vec<&str> = tok
                .strip_prefix(kind)
                .and_then(|r| r.strip_prefix('<'))
                .and_then(|r| r.strip_suffix('>'))
                .map(|r| r.splitn(3, '/').collect())
                .unwrap_or_default();
            let count = args.first().and_then(|n| n.parse::<u32>().ok());
            match (kind, tok.contains('<')) {
                ("T", false) => cost.tap = true,
                ("Blight", true)
                    if args.len() == 1 && cost.blight.is_none() && matches!(count, Some(1..)) =>
                {
                    cost.blight = count;
                }
                // CR 201.5c. Both cost spellings identify this permanent.
                ("Sac", true)
                    if matches!(args.get(1), Some(&"CARDNAME" | &"NICKNAME"))
                        && count == Some(1) =>
                {
                    if cost.sacrifice_self {
                        self.block("cost:Sac-this-twice");
                        return None;
                    }
                    cost.sacrifice_self = true;
                }
                // "Discard this card" (from the hand), "exile this card from your
                // graveyard": costs of abilities that work from those zones.
                ("Discard", true)
                    if matches!(args.get(1), Some(&"CARDNAME" | &"NICKNAME"))
                        && count == Some(1) =>
                {
                    cost.discard_self = true
                }
                ("PutCardToLibFromBattlefield", true)
                    if matches!(args.as_slice(), ["1", "-1", "CARDNAME" | "NICKNAME"])
                        && !cost.bottom_this_permanent =>
                {
                    cost.bottom_this_permanent = true;
                }
                ("ExileFromGrave" | "Exile" | "Return", true)
                    if matches!(args.get(1), Some(&"CARDNAME" | &"NICKNAME"))
                        && count == Some(1) =>
                {
                    let slot = match kind {
                        "Exile" => &mut cost.exile_this_permanent,
                        "Return" => &mut cost.return_this_permanent,
                        _ => &mut cost.exile_self,
                    };
                    if *slot {
                        self.block(format!("cost:{kind}-this-twice"));
                        return None;
                    }
                    *slot = true;
                }
                // A loyalty ability's "[0]" (CR 606.4: put zero counters on it; some
                // scripts write it as removing zero).
                ("AddCounter" | "SubCounter", true)
                    if count == Some(0)
                        && args.len() == 2
                        && args.get(1) == Some(&"LOYALTY")
                        && cost.add_counters.is_none() =>
                {
                    cost.add_counters = Some((CounterKind::LOYALTY, 0));
                }
                // "Remove X [kind] counters from this" (a planeswalker's "−X"), X announced
                // as it is activated (`SVar:X:Count$xPaid`).
                ("SubCounter", true)
                    if args.first() == Some(&"X")
                        && (args.len() == 2
                            || matches!(args.get(2), Some(&"NICKNAME" | &"CARDNAME")))
                        && cost.remove_x_counters.is_none() =>
                {
                    if self.face.svars.get("X").map(String::as_str) != Some("Count$xPaid") {
                        self.block("cost:SubCounter X defined by the script");
                        return None;
                    }
                    cost.remove_x_counters = Some(self.counter_kind(args.get(1).copied())?);
                }
                // D-233. The optional fourth part names the permanents
                // in the prompt. The third supplies the actual filter.
                ("RemoveAnyCounter", true)
                    if count.is_some_and(|n| n > 0)
                        && cost.remove_any.is_none()
                        && args.len() == 3 =>
                {
                    let kind = match args[1] {
                        "Any" => None,
                        name => Some(self.counter_kind(Some(name))?),
                    };
                    let mut from = args[2].split('/');
                    let valid = from.next().unwrap_or_default();
                    if valid.is_empty() || from.count() > 1 {
                        self.block("cost:RemoveAnyCounter-source");
                        return None;
                    }
                    let permanents = if matches!(valid, "CARDNAME" | "NICKNAME") {
                        None
                    } else {
                        let mut filters = Vec::new();
                        for part in valid.split(';') {
                            match self.alt(part.trim())? {
                                Alt::Sel(s) if s.exile_cost_filter() => filters.push(s),
                                _ => {
                                    self.block("cost:RemoveAnyCounter-filter");
                                    return None;
                                }
                            }
                        }
                        Some(filters)
                    };
                    cost.remove_any = Some(Box::new(card_model::CounterCost {
                        count: count.expect("positive"),
                        kind,
                        permanents,
                    }));
                }
                // "Remove N [kind] counters from this" / "put N [kind] counters on this"
                // (`SubCounter<N/TYPE>`, `AddCounter<N/TYPE>`; on this card only — a third
                // argument names something else).
                ("SubCounter" | "AddCounter", true)
                    if count.is_some_and(|n| n > 0)
                        && (args.len() == 2
                            || matches!(args.get(2), Some(&"CARDNAME" | &"NICKNAME"))) =>
                {
                    let n = count.expect("checked");
                    let k = self.counter_kind(args.get(1).copied())?;
                    let slot = if kind == "SubCounter" {
                        &mut cost.remove_counters
                    } else {
                        &mut cost.add_counters
                    };
                    if slot.is_some() {
                        self.block(format!("cost:{kind} twice"));
                        return None;
                    }
                    *slot = Some((k, n));
                }
                ("Sac" | "Discard", true) => {
                    // D-1593. The label can describe a choice between two
                    // sacrifices even when Forge supplies just one filter.
                    // Characteristics alone cannot identify the cost chosen.
                    if kind == "Sac"
                        && args
                            .get(2)
                            .is_some_and(|label| label.contains(" or sacrifice "))
                    {
                        self.block("cost:sacrifice alternatives need separate payment choices");
                        return None;
                    }
                    let (Some(count), Some(types)) = (count.filter(|n| *n > 0), args.get(1)) else {
                        self.block(format!("cost:{kind}-amount"));
                        return None;
                    };
                    if kind == "Discard"
                        && *types == "Card.Other"
                        && count == 1
                        && !cost.discard_another
                        && !cost.discard_random
                        && cost.discard.as_ref().is_some_and(|d| d.count == 1)
                    {
                        cost.discard_another = true;
                        continue;
                    }
                    if kind == "Discard" && *types == "Random" {
                        if args.len() != 2 || cost.discard.is_some() {
                            self.block("cost:Discard-random");
                            return None;
                        }
                        cost.discard = Some(CostChoice {
                            count,
                            what: vec![Selector::default()],
                        });
                        cost.discard_random = true;
                        continue;
                    }
                    // CR 201.2b. Different names constrain the whole
                    // group. They are never a single-object filter.
                    let types = if kind == "Sac"
                        && let Some(filter) = types.strip_suffix("+WithDifferentNames")
                    {
                        if !(2..=3).contains(&count) || filter.contains(';') {
                            self.block("cost:unsupported different names sacrifice");
                            return None;
                        }
                        cost.distinct_sacrifice_names = true;
                        filter
                    } else {
                        *types
                    };
                    // Alternatives are separated by `;` here ("an artifact or creature").
                    let mut what = Vec::new();
                    for alt in types.split(';') {
                        let alt = if kind == "Sac" {
                            self.attachment_alt(alt.trim())?
                        } else {
                            self.alt(alt.trim())?
                        };
                        match alt {
                            Alt::Sel(s) => what.push(s),
                            Alt::This | Alt::ThisWith(_) => {
                                self.block(format!("cost:{kind}-this"));
                                return None;
                            }
                        }
                    }
                    let slot = if kind == "Sac" {
                        &mut cost.sacrifice
                    } else {
                        // A card in a hand has types and subtypes; nothing else is asked.
                        let plain = what.iter().all(|s| {
                            *s == Selector {
                                types: s.types.clone(),
                                not_types: s.not_types.clone(),
                                subtypes: s.subtypes.clone(),
                                not_subtypes: s.not_subtypes.clone(),
                                ..Selector::default()
                            }
                        });
                        if !plain {
                            self.block("cost:Discard-filter");
                            return None;
                        }
                        &mut cost.discard
                    };
                    if slot.is_some() {
                        self.block(format!("cost:{kind}-twice"));
                        return None;
                    }
                    *slot = Some(CostChoice { count, what });
                }
                // CR 601.2h, 701.13a: exile from the specified zone, or return
                // permanents you control to their owners' hands. Forge's "Exile"
                // defaults to the battlefield (CostExile).
                ("ExileFromHand" | "ExileFromGrave" | "Exile" | "Return", true) => {
                    let Some(types) = args.get(1) else {
                        self.block(format!("cost:{kind}-filter"));
                        return None;
                    };
                    let graveyard = kind == "ExileFromGrave";
                    if graveyard && cost.exile_from_graveyard.is_some() {
                        self.block("cost:ExileFromGrave-twice");
                        return None;
                    }
                    if graveyard && *types == "All" && count == Some(1) {
                        cost.exile_from_graveyard = Some(GraveyardExile::All);
                        continue;
                    }
                    let variable = graveyard
                        && self.spell_cost
                        && args.first() == Some(&"X")
                        && self.face.svars.get("X").is_some_and(|v| v == "Count$xPaid");
                    let mut what = Vec::new();
                    for alt in types.split(';') {
                        // Forge Card.isValid accepts both names for any card.
                        let alt = if alt.trim() == "card" {
                            "Card"
                        } else {
                            alt.trim()
                        };
                        match self.alt(alt)? {
                            Alt::Sel(s) => what.push(s),
                            Alt::This | Alt::ThisWith(_) => {
                                self.block(format!("cost:{kind}-this"));
                                return None;
                            }
                        }
                    }
                    if matches!(kind, "ExileFromHand" | "ExileFromGrave")
                        && !what.iter().all(|s| {
                            s.exile_cost_filter()
                                || graveyard && !variable && s.sole_supertype().is_some()
                        })
                    {
                        self.block(format!("cost:{kind}-filter"));
                        return None;
                    }
                    if variable {
                        cost.exile_from_graveyard = Some(GraveyardExile::X(what));
                        continue;
                    }
                    let Some(count) = count.filter(|n| *n > 0) else {
                        self.block(format!("cost:{kind}-amount"));
                        return None;
                    };
                    if graveyard {
                        cost.exile_from_graveyard =
                            Some(GraveyardExile::Cards(CostChoice { count, what }));
                        continue;
                    }
                    let slot = if matches!(kind, "Return" | "Exile") {
                        // Permanents they control: whose they are is the cost's own rule.
                        if what
                            .iter()
                            .any(|s| s.controller != Who::Any || s.owner != Who::Any)
                        {
                            self.block(format!("cost:{kind}-whose"));
                            return None;
                        }
                        if kind == "Return" {
                            &mut cost.return_to_hand
                        } else {
                            &mut cost.exile_permanents
                        }
                    } else {
                        &mut cost.exile_from_hand
                    };
                    if slot.is_some() {
                        self.block(format!("cost:{kind}-twice"));
                        return None;
                    }
                    *slot = Some(CostChoice { count, what });
                }
                // "Tap N untapped [permanents] you control" (`tapXType<N/Type>`; Forge's
                // CostTapType: untapped permanents the activator controls matching the
                // type, the ability's source included unless the type says `Other`).
                ("tapXType", true) => {
                    let (Some(count), Some(types)) = (count.filter(|n| *n > 0), args.get(1)) else {
                        self.block("cost:tapXType-amount");
                        return None;
                    };
                    let mut what = Vec::new();
                    for alt in types.split(';') {
                        match self.alt(alt.trim())? {
                            Alt::Sel(s) if s.controller == Who::Any && s.owner == Who::Any => {
                                what.push(s)
                            }
                            _ => {
                                self.block("cost:tapXType-filter");
                                return None;
                            }
                        }
                    }
                    if cost.tap_others.is_some() {
                        self.block("cost:tapXType-twice");
                        return None;
                    }
                    cost.tap_others = Some(CostChoice { count, what });
                }
                ("PayLife", true) => match count {
                    Some(n) if cost.life == 0 && n > 0 => cost.life = n,
                    // "As an additional cost to cast this spell, pay X life" (CR 107.3a):
                    // X is announced, when the script says X is what was paid.
                    None if args.first() == Some(&"X")
                        && self.spell_cost
                        && !cost.life_x
                        && self.face.svars.get("X").is_some_and(|v| v == "Count$xPaid") =>
                    {
                        cost.life_x = true
                    }
                    _ => {
                        self.block("cost:PayLife-amount");
                        return None;
                    }
                },
                // CR 107.14: "Pay {E}{E}" — remove that many energy counters from yourself.
                ("PayEnergy", true) => match count {
                    Some(n) if cost.energy == 0 && n > 0 => cost.energy = n,
                    _ => {
                        self.block("cost:PayEnergy-amount");
                        return None;
                    }
                },
                ("X", false) if announce_x => {
                    if self.face.svars.get("X").is_some_and(|v| v != "Count$xPaid") {
                        self.block("cost:X defined by the script");
                        return None;
                    }
                    mana.push_str("{X}");
                }
                (_, false)
                    if tok.parse::<u32>().is_ok()
                        || matches!(tok, "W" | "U" | "B" | "R" | "G" | "C") =>
                {
                    mana.push_str(&format!("{{{tok}}}"))
                }
                (_, false) if let Some(symbol) = compound_symbol(tok) => mana.push_str(symbol),
                _ => {
                    self.block(format!("cost:{kind}"));
                    return None;
                }
            }
        }
        if !mana.is_empty() {
            cost.mana = Some(ManaCost::parse(&mana).ok().or_else(|| {
                self.block("cost:invalid mana");
                None
            })?);
        }
        Some(cost)
    }

    // ------------------------------------------------------------------ line kinds

    /// CR 601.2f: a spell's Cost restates the printed mana cost, possibly
    /// with additional payments. Both explicit permanent spells and spells
    /// with instructions use this path.
    pub(super) fn additional_cost(&mut self, text: &str) -> Option<Cost> {
        self.spell_cost = true;
        let cost = if !self.permanent() && cost_tokens(text).iter().any(|s| s.starts_with("Sac<X/"))
        {
            self.activation_cost(text)
        } else {
            self.parse_cost(text, true)
        };
        self.spell_cost = false;
        let mut cost = cost?;
        let printed = mana_cost(self.face.mana_cost.as_deref().unwrap_or("no cost"))
            .ok()
            .flatten();
        if cost.mana.take() != printed
            || cost.tap
            || cost.sacrifice_self
            || cost.exiles_or_returns_source()
        {
            self.block("spell:other-cost");
            return None;
        }
        if cost.life_x || cost.exile_x() || cost.choice_x.is_some() {
            self.has_x_cost = true;
        }
        Some(cost)
    }

    /// CR 602.2b. PayLife<X> on a nonmana ability can be a price
    /// determined by the game state, independent of any X announced.
    /// CR 701.67a-b. Only the standalone, fixed generic form
    /// here. In a mixed cost the amount payable by tapping would
    /// have a separate limit independent of the total cost.
    pub(super) fn waterbend(text: &str) -> Option<Cost> {
        let value = text.strip_prefix("Waterbend<")?.strip_suffix('>')?;
        let amount = value.parse::<u32>().ok()?;
        if amount == 0 || !value.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        Some(Cost {
            waterbend: true,
            mana: Some(ManaCost {
                symbols: vec![card_model::ManaSymbol::Generic(amount)],
            }),
            ..Cost::default()
        })
    }

    /// CR 700.2, 601.2b. A paid branch choosing every mode and a
    /// normal branch choosing one. Resolve the condition at announcement.
    pub(super) fn blight_all_modes(&self, rec: &Record) -> bool {
        let Some(choices) = rec.get("Choices") else {
            return false;
        };
        if choices.split(',').any(|n| n.trim().is_empty()) {
            return false;
        }
        let count = choices.split(',').count();
        rec.head() == Some(("SP", "Charm"))
            && rec.get("MinCharmNum").is_none()
            && (2..=255).contains(&count)
            && rec
                .get("CharmNum")
                .and_then(|n| self.face.svars.get(n))
                .is_some_and(|v| *v == format!("Count$OptionalGenericCostPaid.{count}.1"))
            && self.face.statics.iter().any(|s| {
                s.get("Mode") == Some("OptionalCost")
                    && matches!(
                        s.get("Cost").and_then(Self::printed_optional_cost),
                        Some((card_model::OptionalCostKind::Blight, _))
                    )
            })
    }

    /// CR 118.8, 701.68. The additional payment must stand alone.
    pub(super) fn printed_optional_cost(
        text: &str,
    ) -> Option<(card_model::OptionalCostKind, Cost)> {
        if let Some(kind) = text
            .strip_prefix("RevealOrChoose<1/")
            .and_then(|s| s.strip_suffix('>'))
        {
            return Some((
                card_model::OptionalCostKind::RevealOrChoose,
                Cost {
                    choose_permanent: Some(card_model::CreatureType::named(kind)?),
                    ..Cost::default()
                },
            ));
        }
        use card_model::OptionalCostKind::{Blight, CollectEvidence, Waterbend};
        if let Some(n) = text.strip_prefix("CollectEvidence<") {
            let n = super::positive_keyword_number(n.strip_suffix('>')?)?;
            return Some((CollectEvidence, Cost::collect_evidence(n)));
        }
        if let Some(cost) = Self::waterbend(text) {
            return Some((Waterbend, cost));
        }
        let count = text.strip_prefix("Blight<")?.strip_suffix('>')?;
        let n = count.parse::<u32>().ok()?;
        (n > 0 && count.bytes().all(|b| b.is_ascii_digit())).then_some((
            Blight,
            Cost {
                blight: Some(n),
                ..Cost::default()
            },
        ))
    }

    pub(super) fn activation_cost(&mut self, text: &str) -> Option<Cost> {
        use card_model::{ActivationChoice, LifePrice, UntapCost};
        if let Some(cost) = Self::waterbend(text) {
            return Some(cost);
        }
        // D-2801. All counters, not an announced X or a choice of
        // permanents. A different host needs its own payment link.
        if !self.spell_cost
            && !self.in_spell
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.permanent()
            && let Some((price, kind)) = text.split_once("SubCounter<All/")
        {
            let kind = kind.strip_suffix('>')?;
            let kind = kind
                .strip_suffix("/NICKNAME")
                .or_else(|| kind.strip_suffix("/CARDNAME"))
                .unwrap_or(kind);
            let kind = self.counter_kind(Some(kind))?;
            let mut cost = if price.is_empty() {
                Cost::default()
            } else {
                self.cost(price.strip_suffix(' ')?)?
            };
            if cost
                != (Cost {
                    mana: cost.mana.clone(),
                    tap: cost.tap,
                    ..Cost::default()
                })
                || cost.mana.as_ref().is_some_and(ManaCost::has_x)
                || kind == CounterKind::LOYALTY
            {
                self.block("cost:all counters with an unsupported price");
                return None;
            }
            cost.remove_all_counters = Some(kind);
            return Some(cost);
        }
        // CR 602.2b, 700.6. One group whose mana value is a minimum,
        // with an optional fixed mana component before the exile cost.
        if !self.spell_cost
            && !self.in_spell
            && !self.in_effect
            && self.granting == 0
            && self.permanent()
            && let Some((price, rest)) =
                text.split_once("ExileFromGrave<1+/Card.Historic+withTotalCMCGE")
        {
            let minimum = super::positive_keyword_number(rest.strip_suffix('>')?)?;
            let mana = if price.is_empty() {
                None
            } else {
                Some(mana_cost(price.strip_suffix(' ')?).ok()??)
            };
            return Some(Cost {
                mana,
                exile_from_graveyard: Some(GraveyardExile::Historic(minimum)),
                ..Cost::default()
            });
        }
        // CR 302.6, 602.2b. The Aura taps its host as a cost.
        // A creature that just entered can also pay this way.
        if self.enchant == Some("Creature.YouCtrl")
            && !self.spell_cost
            && !self.in_spell
            && !self.in_effect
            && self.granting == 0
            && let Some(filter) = text
                .strip_prefix("tapXType<1/")
                .and_then(|v| v.strip_suffix('>'))
            && (filter.contains("AttachedBy") || filter.contains("EnchantedBy"))
        {
            if let Alt::Sel(selector) = self.attachment_alt(filter)? {
                let choice = CostChoice {
                    count: 1,
                    what: vec![selector],
                };
                if choice.enchanted_creature_color().is_some() {
                    return Some(Cost {
                        tap_others: Some(choice),
                        ..Cost::default()
                    });
                }
            }
            self.block("cost:unsupported enchanted creature payment");
            return None;
        }
        let mut tokens = cost_tokens(text);
        if !self.spell_cost
            && !self.in_spell
            && self.granting == 0
            && self.permanent()
            && let Some(i) = tokens
                .iter()
                .position(|&token| token == "ExiledMoveToGrave<1/Creature.ExiledWithSource>")
        {
            tokens.remove(i);
            let mut cost = self.cost(&tokens.join(" "))?;
            if cost.mana.as_ref().is_some_and(ManaCost::has_x)
                || cost
                    != (Cost {
                        mana: cost.mana.clone(),
                        ..Cost::default()
                    })
            {
                self.block("cost:linked creature requires only fixed mana alongside it");
                return None;
            }
            cost.process_linked_creature = true;
            return Some(cost);
        }
        // D-1236. Both pseudo-types mean every card, even if
        // the hand is empty. Do not parse Hand as a card type.
        if let Some(i) = tokens
            .iter()
            .position(|t| matches!(*t, "Discard<0/Hand>" | "Discard<1/Hand>"))
        {
            tokens.remove(i);
            let mut cost = self.cost(&tokens.join(" "))?;
            if !cost.tap
                || cost.mana.as_ref().is_some_and(ManaCost::has_x)
                || cost
                    != (Cost {
                        tap: true,
                        mana: cost.mana.clone(),
                        ..Cost::default()
                    })
            {
                self.block("cost:discard hand needs a tap activation with optional fixed mana");
                return None;
            }
            cost.discard_hand = true;
            return Some(cost);
        }
        if let Some(i) = tokens
            .iter()
            .position(|s| *s == "Q" || s.starts_with("untapYType<"))
        {
            let token = tokens.remove(i);
            let payment = if token == "Q" {
                UntapCost::Symbol
            } else {
                let count = token
                    .strip_prefix("untapYType<")
                    .and_then(|t| t.strip_suffix('>'))
                    .and_then(|s| s.split_once('/'))
                    .filter(|(_, rest)| {
                        matches!(
                            *rest,
                            "Creature.YouCtrl"
                                | "Creature.YouCtrl/creature"
                                | "Creature.YouCtrl/creatures"
                        )
                    })
                    .and_then(|(n, _)| n.parse::<u32>().ok());
                let Some(n @ 1..) = count else {
                    self.block("cost:untapYType filter");
                    return None;
                };
                UntapCost::Creatures(n)
            };
            let mut cost = if tokens.is_empty() {
                Cost::default()
            } else {
                self.cost(&tokens.join(" "))?
            };
            if cost
                != (Cost {
                    tap: cost.tap,
                    mana: cost.mana.clone(),
                    ..Default::default()
                })
                || cost.tap && payment == UntapCost::Symbol
                || cost.mana.as_ref().is_some_and(ManaCost::has_x)
            {
                self.block("cost:untap combination");
                return None;
            }
            cost.untap = Some(payment);
            return Some(cost);
        }
        // D-952. Keep the rest of the payment on the ordinary cost
        // path, including reserving a source that must return to hand.
        if let Some(i) = tokens.iter().position(|t| *t == "PayEnergy<X>") {
            if self.svar("X") != Some("Count$xPaid") {
                self.block("cost:energy needs an announced amount");
                return None;
            }
            tokens.remove(i);
            let mut cost = if tokens.is_empty() {
                Cost::default()
            } else {
                self.cost(&tokens.join(" "))?
            };
            cost.choice_x = Some(Box::new(ActivationChoice::Energy));
            return Some(cost);
        }
        // CR 602.2b. Keep separate filters and require an
        // independently selected permanent for each one.
        let tap = tokens.first() == Some(&"T");
        if let [first, second] = &tokens[usize::from(tap)..]
            && [first, second]
                .iter()
                .all(|s| s.starts_with("Sac<1/") && !s.contains("CARDNAME"))
        {
            let a = self.cost(first)?.sacrifice?;
            let b = self.cost(second)?.sacrifice?;
            return Some(Cost {
                tap,
                sacrifice: Some(b),
                paired_sacrifice: Some(Box::new(a)),
                ..Default::default()
            });
        }
        if let Some(i) = tokens.iter().position(|t| {
            [
                "Sac<X/",
                "Discard<X/",
                "tapXType<X/",
                "SubCounter<X/Any/",
                "RemoveAnyCounter<X/",
            ]
            .iter()
            .any(|prefix| t.starts_with(prefix))
        }) {
            // Parse a single matching object through the same strict
            // filters as a fixed payment. No actual quantity is fixed.
            let variable = tokens.remove(i);
            if self.face.svars.get("X").is_none_or(|v| v != "Count$xPaid") {
                self.block("cost:X choice needs an announced amount");
                return None;
            }
            let kind = if let Some(rest) = variable
                .strip_prefix("SubCounter<X/Any/")
                .and_then(|v| v.strip_suffix('>'))
            {
                // D-1676. SubCounter takes a single permanent, while
                // RemoveAnyCounter can draw on all matching permanents.
                let mut fields = rest.split('/');
                let mut what = Vec::new();
                for part in fields.next().unwrap_or_default().split(';') {
                    let Alt::Sel(mut s) = self.alt(part.trim())? else {
                        self.block("cost:SubCounter permanent");
                        return None;
                    };
                    if s.controller != Who::You {
                        self.block("cost:SubCounter needs a permanent you control");
                        return None;
                    }
                    s.controller = Who::Any;
                    if !s.exile_cost_filter() {
                        self.block("cost:SubCounter filter");
                        return None;
                    }
                    what.push(s);
                }
                if fields.count() > 1 {
                    self.block("cost:SubCounter extra fields");
                    return None;
                }
                ActivationChoice::RemoveFromOne(what)
            } else {
                let one = self.cost(&variable.replacen("<X/", "<1/", 1))?;
                match (one.sacrifice, one.discard, one.tap_others, one.remove_any) {
                    (None, None, None, Some(pay)) => {
                        ActivationChoice::RemoveAmong(pay.kind?, pay.permanents?)
                    }
                    (Some(ch), None, None, None) => ActivationChoice::Sacrifice(ch.what),
                    (None, Some(ch), None, None) if !one.discard_random => {
                        ActivationChoice::Discard(ch.what)
                    }
                    (None, None, Some(ch), None) => ActivationChoice::Tap(ch.what),
                    _ => {
                        self.block("cost:X requires a chosen set");
                        return None;
                    }
                }
            };
            let mut cost = self.cost(&tokens.join(" "))?;
            if cost
                != (Cost {
                    tap: cost.tap,
                    mana: cost.mana.clone(),
                    ..Default::default()
                })
                || cost.mana.as_ref().is_some_and(ManaCost::has_x)
            {
                self.block("cost:X choice with another payment");
                return None;
            }
            cost.choice_x = Some(Box::new(kind));
            return Some(cost);
        }
        if let Some(i) = tokens.iter().position(|t| t.starts_with("Mill<")) {
            let n = tokens
                .remove(i)
                .strip_prefix("Mill<")
                .and_then(|s| s.strip_suffix('>'))
                .and_then(|s| s.parse::<u32>().ok());
            if tokens == ["T"]
                && let Some(mill @ 1..) = n
            {
                return Some(Cost {
                    tap: true,
                    mill,
                    ..Default::default()
                });
            }
            self.block("cost:Mill needs a tap and a positive count");
            return None;
        }
        let Some(i) = tokens.iter().position(|&t| t == "PayLife<X>") else {
            return self.parse_cost(text, true);
        };
        tokens.remove(i);
        let mut cost = self.cost(&tokens.join(" "))?;
        let price = match self.svar("X")? {
            "Count$ColorsColorIdentity" => Some(LifePrice::CommanderColors),
            "Count$YourLifeTotal/HalfUp" => Some(LifePrice::HalfRoundedUp),
            expr => expr
                .strip_prefix("Count$CardCounters.")
                .and_then(|r| r.split_once("/Times."))
                .and_then(|(name, n)| {
                    Some(LifePrice::PerCounter {
                        kind: self.counter_kind(Some(name))?,
                        each: n.parse().ok()?,
                    })
                }),
        };
        cost.life_by = price;
        if cost.life_by.is_none() {
            self.block("cost:PayLife-amount");
            return None;
        }
        Some(cost)
    }

    // D-173. The bare turn flags restrict activating or triggering.
    // They are distinct from the resolution-time Condition… fields.
    pub(super) fn turn_limit(&mut self, rd: &Rd<'a>) -> Option<Option<bool>> {
        match (rd.get("PlayerTurn"), rd.get("OpponentTurn")) {
            (None, None) => Some(None),
            (Some("True"), None) => Some(Some(true)),
            (None, Some("True")) => Some(Some(false)),
            _ => {
                self.block(format!("param:{}.turn limit", rd.what));
                None
            }
        }
    }

    /// CR 506.8, 601.3, 602.5. A timing restriction checked before a
    /// spell is cast or an ability activated, never on its resolution.
    pub(super) fn timing_limit(&mut self, rd: &Rd<'a>) -> Option<Option<Timing>> {
        use card_model::PhaseWindow as W;
        let yours = self.turn_limit(rd)?;
        let phase = match (rd.get("ActivationPhases"), rd.get("ActivationFirstCombat")) {
            (None, None) => return Some(yours.map(|yours| Timing::DuringTurn { yours })),
            (Some("Upkeep"), None) => W::Upkeep,
            (Some("End of Turn"), None) => W::EndStep,
            (Some("BeginCombat->EndCombat"), None) => W::Combat,
            (Some("BeginCombat->Declare Attackers"), None) => W::CombatBeforeBlockers,
            (Some("Declare Attackers"), None) => W::DeclareAttackers,
            (Some("Declare Blockers"), None) => W::DeclareBlockers,
            (Some("EndCombat"), None) => W::EndCombat,
            (Some("Upkeep->BeginCombat"), Some("True")) => W::BeforeAttackers,
            // CR 506.8c–d. Without the first-combat flag require
            // the explicit second window in any combat.
            (Some("Upkeep->Declare Attackers"), first) => {
                let each_combat = self.oracle_says(
                    "only before combat or during combat before blockers are declared",
                );
                match (first, each_combat) {
                    (None, true) => W::BeforeCombatOrBeforeBlockers,
                    (Some("True"), false) => W::BeforeBlockers,
                    _ => {
                        self.block(format!("param:{}.ActivationPhases", rd.what));
                        return None;
                    }
                }
            }
            (Some("Upkeep->Declare Blockers"), Some("True")) => W::BeforeCombatDamage,
            _ => {
                self.block(format!("param:{}.ActivationPhases", rd.what));
                return None;
            }
        };
        // D-992. Reject a narrower activation window when the
        // printed restriction explicitly applies to every upkeep.
        if phase == W::Upkeep && yours.is_some() && self.oracle_says("during any upkeep") {
            self.block("activated:conflicting upkeep restrictions");
            return None;
        }
        Some(Some(Timing::DuringPhase { phase, yours }))
    }

    /// D-586. Forge represents a named cast by a permanent
    /// bookkeeping marker. Require the complete linked guard and
    /// both branches. Nothing here adds an ability to the stack.
    pub(super) fn named_cast_branch(&mut self) -> Option<AbilityDef> {
        let ([watch], [branch]) = (
            self.face.triggers.as_slice(),
            self.face.abilities.as_slice(),
        ) else {
            return None;
        };
        if self.permanent()
            || watch.get("Mode") != Some("SpellCast")
            || watch.get("Static") != Some("True")
            || watch
                .get("ValidCard")?
                .strip_prefix("Card.Self+named")?
                .replace('_', " ")
                .replace(';', ",")
                != self.face.name
            || watch.params.len() != 4
            || branch.head() != Some(("SP", "Branch"))
            || branch.get("BranchConditionSVarCompare") != Some("EQ3")
            || branch.params.len() != 5 + usize::from(branch.get("SpellDescription").is_some())
        {
            return None;
        }
        let marker = self.sub(watch.get("Execute")?)?;
        let marker_name = marker.get("Name")?;
        if marker.head() != Some(("DB", "Effect"))
            || marker.get("Duration") != Some("Permanent")
            || marker.params.len() != 3
            || marker_name.is_empty()
        {
            return None;
        }
        let (history, hand) = self
            .svar(branch.get("BranchConditionSVar")?)?
            .strip_prefix("SVar$")?
            .split_once("/Plus.")?;
        if self.svar(history)?
            != format!("Count$ValidCommand Effect.YouCtrl+named{marker_name}/LimitMax.2")
            || self.svar(hand)? != "Count$ValidStack Card.wasCastFromYourHand+Self/LimitMax.1"
        {
            return None;
        }
        let win = self.sub(branch.get("TrueSubAbility")?)?;
        let gain = self.sub(branch.get("FalseSubAbility")?)?;
        let put = self.sub(gain.get("SubAbility")?)?;
        if win.head() != Some(("DB", "WinsGame"))
            || win.get("Defined") != Some("You")
            || win.params.len() != 2
            || gain.head() != Some(("DB", "GainLife"))
            || gain.get("Defined") != Some("You")
            || gain.params.len() != 4
            || put.head() != Some(("DB", "ChangeZone"))
            || put.get("Origin") != Some("Stack")
            || put.get("Destination") != Some("Library")
            || put.get("Defined") != Some("Parent")
            || put.params.len() != 5
            || !self.oracle_says("was cast from your hand")
            || !self.oracle_says(&format!(
                "another spell named {} this game",
                self.face.name.to_lowercase().replace('’', "'")
            ))
            || !self.oracle_says("from the top and you gain")
        {
            return None;
        }
        let amount = gain.get("LifeAmount")?.parse().ok()?;
        let below = put.get("LibraryPosition")?.parse().ok()?;
        // CR 608.2c. Use the printed order, even though Forge puts
        // the movement after the gain in its instruction chain.
        Some(AbilityDef::Spell(Body::Effect(Mode {
            effect: Effect::IfElse {
                test: Condition::FromHandAndAnotherNamed(self.face.name.clone()),
                then: Box::new(Effect::WinGame {
                    who: PlayerRef::You,
                }),
                otherwise: Box::new(Effect::Seq(vec![
                    Effect::ThisSpellToLibrary { below },
                    Effect::GainLife {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(amount),
                    },
                ])),
            },
            targets: Vec::new(),
            groups: Vec::new(),
        })))
    }

    /// D-538. The only available source of the compared value
    /// must be one card revealed as this spell's additional cost.
    pub(super) fn reveal_price(&mut self, rec: &'a Record) -> Option<AbilityDef> {
        use card_model::RevealComparison::*;
        let (price, restriction) = rec.get("Cost")?.split_once(" Reveal<1/")?;
        if !price
            .split_whitespace()
            .eq(self.face.mana_cost.as_deref()?.split_whitespace())
            || !matches!(
                restriction,
                "Creature.Colorless>" | "Creature.Colorless/colorless creature>"
            )
            || rec.get("Origin") != Some("Battlefield")
            || rec.get("Destination") != Some("Exile")
            || rec.get("SpellDescription").is_none()
        {
            return None;
        }
        let (comparison, targets) = match rec.head()? {
            ("SP", "ChangeZone")
                if rec.params.len() == 8
                    && rec.get("ValidTgts") == Some("Creature")
                    && self.svar(rec.get("ConditionCheckSVar")?) == Some("Targeted$CardPower")
                    && self.svar(rec.get("ConditionSVarCompare")?.strip_prefix("LE")?)
                        == Some("Revealed$CardPower") =>
            {
                (TargetPowerAtMost, vec![TargetFilter::Creature])
            }
            ("SP", "ChangeZoneAll")
                if rec.params.len() == 6
                    && rec.get("ChangeType") == Some("Creature.cmcLTX,Planeswalker.cmcLTX")
                    && self.svar("X") == Some("Revealed$CardManaCost") =>
            {
                (CreatureOrPlaneswalkerManaValueLess, vec![])
            }
            _ => return None,
        };
        let creature = self.selector("Creature.Colorless")?;
        self.additional.push(AbilityDef::AdditionalCost(Cost {
            reveal_from_hand: Some(Box::new(CostChoice {
                count: 1,
                what: vec![creature],
            })),
            ..Default::default()
        }));
        Some(AbilityDef::Spell(Body::Effect(Mode {
            effect: Effect::ExileByReveal(comparison),
            targets,
            groups: vec![],
        })))
    }

    /// D-1876. The target and the payment are bound to the
    /// same X. Announce it before choosing either object.
    pub(super) fn sacrifice_mana_value(&mut self, rec: &Record) -> Option<AbilityDef> {
        let price = rec.get("Cost")?;
        let tokens = cost_tokens(price);
        let ["T", sacrifice] = tokens.as_slice() else {
            return None;
        };
        let payment = sacrifice.strip_prefix("Sac<")?.strip_suffix('>')?;
        if payment
            .split('/')
            .take(2)
            .ne(["1", "Creature.Other+cmcEQX"])
            || self.svar("X")? != "Targeted$CardManaCost/Minus.1"
            || !self.permanent()
            || self.in_effect
            || self.granting != 0
            || self.in_delayed
        {
            return None;
        }
        require_fields(
            rec,
            &[
                ("AB", "ChangeZone"),
                ("Cost", price),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("ValidTgts", "Creature.YouOwn"),
                ("SorcerySpeed", "True"),
            ],
        )?;
        Some(AbilityDef::sacrifice_for_larger_creature())
    }

    /// D-806. CR 601.2b–c, 602.2b. Forge can derive the
    /// variable from a target or the mana payment. In both
    /// cases the discarded card's mana value must be X.
    pub(super) fn discard_mana_value(&mut self, rec: &Record) -> Option<AbilityDef> {
        let price = rec.get("Cost")?;
        let tokens = cost_tokens(price);
        let discard = tokens.last()?.strip_prefix("Discard<")?.strip_suffix('>')?;
        let mut fields = discard.splitn(3, '/');
        if fields.next()? != "1" || fields.next()? != "Card.cmcEQX" {
            return None;
        }
        let (mana, target, effect) = match (tokens.as_slice(), self.svar("X")?) {
            ([_], "Targeted$CardManaCost") => {
                require_fields(
                    rec,
                    &[
                        ("AB", "Counter"),
                        ("Cost", price),
                        ("TargetType", "Spell"),
                        ("ValidTgts", "Card"),
                    ],
                )?;
                let target = TargetFilter::SpellMatching(Selector {
                    mana_value_test: Some(Box::new(card_model::ManaValueTest::Exactly(Amount::X))),
                    ..Default::default()
                });
                (
                    None,
                    target,
                    Effect::Counter {
                        what: TargetRef::Target(0),
                    },
                )
            }
            (["X", _], "Count$xPaid") => {
                require_fields(
                    rec,
                    &[
                        ("AB", "DealDamage"),
                        ("Cost", price),
                        ("ValidTgts", "Any"),
                        ("NumDmg", "X"),
                    ],
                )?;
                (
                    Some(ManaCost {
                        symbols: vec![card_model::ManaSymbol::X],
                    }),
                    TargetFilter::AnyTarget,
                    Effect::DealDamage {
                        amount: Amount::X,
                        by: DamageBy::This,
                        to: TargetRef::Target(0),
                    },
                )
            }
            _ => return None,
        };
        Some(AbilityDef::Activated {
            cost: Cost {
                mana,
                choice_x: Some(Box::new(card_model::ActivationChoice::DiscardManaValue)),
                ..Default::default()
            },
            body: Body::Effect(Mode {
                targets: vec![target],
                groups: Vec::new(),
                effect,
            }),
            timing: Timing::Instant,
            from: ActivationZone::Battlefield,
            only_if: None,
            cycling: false,
            equip: false,
            reduce: None,
            limit: None,
        })
    }

    /// CR 702.148. Forge supplies the changed instructions directly.
    /// Use the same reader as for the original spell, after checking
    /// the alternative price and the relationship between the records.
    pub(super) fn cleave(&mut self, rec: &'a Record) -> Option<AbilityDef> {
        let [base, changed] = self.face.abilities.as_slice() else {
            return None;
        };
        let mana = mana_cost(rec.get("Cost")?).ok()??;
        if self.permanent()
            || changed != rec
            || base.head() != changed.head()
            || base.get("Cost").is_some()
            || base.get("NonBasicSpell").is_some()
            || base.get("PrecostDesc").is_some()
            || rec.get("NonBasicSpell") != Some("True")
            || self.has_x_cost
            || printed_keyword_cost(self.face.oracle.as_deref(), "Cleave").as_ref() != Some(&mana)
            || ManaCost::parse(rec.get("CostDesc")?).ok().as_ref() != Some(&mana)
            || self.timing_limit(&Rd::new(rec, "cleave"))?.is_some()
            || self.timing_limit(&Rd::new(base, "spell"))?.is_some()
        {
            return None;
        }
        self.in_spell = true;
        self.has_x_cost = mana.has_x();
        let body = self.body(rec, false, "SP");
        self.has_x_cost = false;
        self.in_spell = false;
        if !self.additional.is_empty() {
            return None;
        }
        Some(AbilityDef::AlternativeCost(AltCost {
            kind: AltKind::Cleave(body?),
            cost: Cost {
                mana: Some(mana),
                ..Cost::default()
            },
            own_mana: false,
            only_if: None,
        }))
    }

    /// CR 702.138a. Printed escape has a fixed mana price.
    /// A grant keeps the receiving card's own mana cost, including X.
    pub(super) fn escape(&mut self, text: &str, grant: bool) -> Option<AbilityDef> {
        let (cost, others) = self.graveyard_exile_price(text, grant)?;
        Some(AbilityDef::AlternativeCost(AltCost {
            kind: AltKind::Escape { others },
            cost,
            only_if: None,
            own_mana: grant,
        }))
    }

    fn graveyard_exile_price(&mut self, text: &str, grant: bool) -> Option<(Cost, u32)> {
        let (price, exile) = text.split_once(" ExileFromGrave<")?;
        let mut args = exile.strip_suffix('>')?.split('/');
        let others = args.next()?.parse::<u32>().ok().filter(|&n| n > 0)?;
        if args.next()? != "Card.Other"
            || !matches!(
                args.next(),
                None | Some("other" | "other card" | "other cards")
            )
            || args.next().is_some()
        {
            return None;
        }
        let cost = if grant {
            (price == "CardManaCost").then(Cost::default)?
        } else {
            let c = self.cost(price)?;
            if !c.only_mana() || c.mana.as_ref().is_some_and(|m| m.has_x()) {
                return None;
            }
            c
        };
        Some((cost, others))
    }

    /// A cost paid rather than a spell's mana cost (CR 118.9): `0` is "without paying its
    /// mana cost" (no mana at all).
    pub(super) fn alt_cost_of(&mut self, text: &str) -> Option<Cost> {
        let mut cost = self.cost(text)?;
        if cost
            .mana
            .as_ref()
            .is_some_and(|m| m.mana_value() == 0 && !m.has_x())
        {
            cost.mana = None;
        }
        if cost.tap
            || cost.sacrifice_self
            || cost.exiles_or_returns_source()
            || cost.discard_self
            || cost.exile_self
        {
            self.block("altcost:names its own card");
            return None;
        }
        Some(cost)
    }

    /// CR 702.96a–c: the spell's text with every "target" changed to "each". Forge's reading
    /// (`CardFactoryUtil`, `Overload`): the spell ability without target restrictions, its
    /// objects `Defined$ Valid <ValidTgts>` — every object its target filter allows. Here:
    /// the spell's one instruction in its mass form (`Destroy` → `DestroyAll` of
    /// `ValidCards$ <ValidTgts>`, `ChangeZone` → `ChangeZoneAll`, …), compiled as any such
    /// line. D-480 also recognizes the complete graveyard exile and copy chain.
    /// D-649 keeps the land search after a batch of creature exiles.
    /// Other multi-instruction spells and player targets remain unsupported.
    pub(super) fn overloaded(&mut self) -> Option<Body> {
        let [rec] = self.face.abilities.as_slice() else {
            self.block("kw:Overload-shape");
            return None;
        };
        let (kind, api) = rec.head()?;
        if api == "ChangeZone"
            && rec.get("RememberLKI") == Some("True")
            && let Some(mode) = self.lands_after_exile(rec, true)
        {
            return Some(Body::Effect(mode));
        }
        if kind == "SP" && api == "Animate" && rec.get("RememberAnimated").is_some() {
            let mode = self.animate_and_grow(rec, true);
            if mode.is_none() {
                self.block("kw:Overload unsupported animation follow-up");
            }
            return mode.map(Body::Effect);
        }
        if kind == "SP" && api == "PutCounter" && rec.get("RememberPut").is_some() {
            let mode = self.counter_recipients(rec, true);
            if mode.is_none() {
                self.block("kw:Overload unsupported counter recipients");
            }
            return mode.map(Body::Effect);
        }
        if self.copies_exiled_targets(rec) {
            let mode = self.graveyard_copies(rec, true);
            if mode.is_none() {
                self.block("kw:Overload unsupported copied graveyard cards");
            }
            return mode.map(Body::Effect);
        }
        if kind != "SP" || rec.get("SubAbility").is_some() {
            self.block("kw:Overload of more than one instruction");
            return None;
        }
        // CR 702.96. Remove targeting but keep the control
        // restriction, applying it to spells alone.
        if api == "Counter"
            && let Some(filter @ ("Card.YouDontCtrl" | "Card.OppCtrl")) = rec.get("ValidTgts")
            && require_fields(
                rec,
                &[
                    ("SP", "Counter"),
                    ("TargetType", "Spell"),
                    ("ValidTgts", filter),
                ],
            )
            .is_some()
        {
            return Some(Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::CounterStack {
                    group: card_model::CounterGroup::OpposingSpells,
                    count: false,
                },
            }));
        }
        // D-1710. Only a single target and no copy exceptions or follow-up.
        // Select the full set once as this resolves, before creating any tokens.
        if api == "CopyPermanent" {
            let Some(valid) = rec.get("ValidTgts").filter(|v| {
                require_fields(rec, &[("SP", "CopyPermanent"), ("ValidTgts", v)]).is_some()
            }) else {
                self.block("kw:Overload permanent copy shape");
                return None;
            };
            return Some(Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::CopyPermanent {
                    what: CopyWhat::Each(self.permanent_selector(valid)?),
                    count: Amount::Fixed(1),
                    except: Vec::new(),
                    gains: Vec::new(),
                    tapped: false,
                    attacking: false,
                },
            }));
        }
        let from_battlefield = matches!(rec.get("Origin"), Some("Battlefield"));
        let (all, key) = match api {
            "Destroy" => ("DestroyAll", "ValidCards"),
            "ChangeZone" if from_battlefield => ("ChangeZoneAll", "ChangeType"),
            "DealDamage" => ("DamageAll", "ValidCards"),
            "Tap" => ("TapAll", "ValidCards"),
            "Untap" => ("UntapAll", "ValidCards"),
            "Pump" => ("PumpAll", "ValidCards"),
            // CR 702.96, 611.2c. Retain the ordinary animation's
            // layer order. No extra target words or granted triggers.
            "Animate"
                if rec.get("Power").is_some_and(|n| n.parse::<i32>().is_ok())
                    && rec
                        .get("Toughness")
                        .is_some_and(|n| n.parse::<i32>().is_ok())
                    && rec.params.iter().all(|(key, _)| {
                        super::TEXT_ONLY.contains(&key.as_str())
                            || matches!(
                                key.as_str(),
                                "SP" | "ValidTgts"
                                    | "Power"
                                    | "Toughness"
                                    | "Colors"
                                    | "OverwriteColors"
                                    | "Types"
                                    | "RemoveCreatureTypes"
                                    | "RemoveAllAbilities"
                                    | "Keywords"
                            )
                    }) =>
            {
                ("AnimateAll", "ValidCards")
            }
            "PutCounter" => ("PutCounterAll", "ValidCards"),
            other => {
                self.block(format!("kw:Overload of {other}"));
                return None;
            }
        };
        let Some(valid) = rec.get("ValidTgts") else {
            self.block("kw:Overload without a target");
            return None;
        };
        let objects_only = valid.split(',').all(|v| {
            let head = v.trim().split('.').next().unwrap_or("");
            !player_word(head) && head != "Any"
        });
        if !objects_only || rec.get("TargetType").is_some() {
            self.block("kw:Overload of a target that may be a player or spell");
            return None;
        }
        let mut params = Vec::new();
        for (k, v) in &rec.params {
            match k.as_str() {
                "SP" => params.push(("SP".to_string(), all.to_string())),
                "ValidTgts" => params.push((key.to_string(), v.clone())),
                // How many targets: every one of them, overloaded.
                "TgtPrompt" | "TargetMin" | "TargetMax" | "AITgts" | "AITgtsStrict" => {}
                _ => params.push((k.clone(), v.clone())),
            }
        }
        // Compiled like the card's own lines; it lives as long as the compiler's borrows.
        let rec: &'a Record = Box::leak(Box::new(Record { params }));
        self.in_spell = true;
        let body = self.body(rec, false, "SP");
        self.in_spell = false;
        body
    }

    /// `S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ …`: "you may
    /// [cost] rather than pay this spell's mana cost", "if …, you may cast this spell without
    /// paying its mana cost" (CR 118.9). Forge offers it wherever the card is cast from
    /// (`EffectZone$ All`), to its controller (`ValidPlayer$ You`: the card's owner, the only
    /// one who casts it here), when the conditions hold as casting begins
    /// (`StaticAbility.checkConditions`). D-880 also recognizes
    /// a battlefield price for creatures of a specified subtype.
    pub(super) fn alternative_cost(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        // D-1242. Other conditions or limits would need their
        // own checks before offering the price for each spell.
        if self.permanent()
            && self.granting == 0
            && !self.in_effect
            && rd.rec.get("ValidSA") == Some("Spell")
            && rd.rec.get("ValidCard").is_none()
            && rd.rec.get("ValidPlayer") == Some("You")
            && matches!(rd.rec.get("EffectZone"), None | Some("Battlefield"))
        {
            for key in ["ValidSA", "ValidPlayer", "EffectZone"] {
                rd.get(key);
            }
            let cost = self.alt_cost_of(rd.get("Cost")?)?;
            if !cost.only_mana()
                || cost
                    .mana
                    .as_ref()
                    .is_none_or(|m| m.has_x() || m.has_phyrexian() || m.has_hybrid())
            {
                self.block("static:expected a fixed mana cost for spells");
                return None;
            }
            return Some(AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::FixedSpellPrice,
                cost,
                own_mana: false,
                only_if: None,
            }));
        }
        if self.permanent()
            && self.granting == 0
            && !self.in_effect
            && rd.rec.get("ValidSA") == Some("Spell")
            && let Some(kind) = rd
                .rec
                .get("ValidCard")
                .and_then(|filter| filter.strip_prefix("Creature."))
                .and_then(card_model::CreatureType::named)
            && rd.rec.get("ValidPlayer") == Some("You")
            && rd.rec.get("Cost") == Some("0")
            && matches!(rd.rec.get("EffectZone"), None | Some("Battlefield"))
        {
            for key in ["ValidSA", "ValidCard", "ValidPlayer", "Cost", "EffectZone"] {
                rd.get(key);
            }
            return Some(AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::WithoutManaCost(card_model::FreeCast::CreatureSubtype(kind)),
                cost: Cost::default(),
                own_mana: false,
                only_if: None,
            }));
        }
        let own = matches!(
            (rd.get("ValidSA"), rd.get("ValidCard")),
            (Some("Spell.Self"), None) | (Some("Spell"), Some("Card.Self"))
        );
        if !own {
            self.block("static:AlternativeCost of other spells or abilities");
            return None;
        }
        if !matches!(rd.get("ValidPlayer"), None | Some("You")) {
            self.block("static:AlternativeCost for another player");
            return None;
        }
        if rd.rec.get("EffectZone") == Some("Graveyard")
            && !self.in_effect
            && self.granting == 0
            && self.permanent()
        {
            rd.get("EffectZone");
            let Some((cost, others)) = rd
                .get("Cost")
                .and_then(|text| self.graveyard_exile_price(text, false))
            else {
                self.block("static:unsupported graveyard exile price");
                return None;
            };
            return Some(AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::GraveyardExile { others },
                cost,
                own_mana: false,
                only_if: None,
            }));
        }
        if rd.get("EffectZone") != Some("All") {
            self.block("static:AlternativeCost from one zone");
            return None;
        }
        let cost = match rd.get("Cost") {
            Some(text) if text.starts_with("GainLife<") => {
                let Some(amount) = text
                    .strip_prefix("GainLife<")
                    .and_then(|n| n.strip_suffix("/Player.Opponent>"))
                    .and_then(|n| n.parse::<u32>().ok())
                    .filter(|&n| n > 0 && n <= i32::MAX as u32)
                else {
                    self.block("cost:expected fixed life gain for one opponent");
                    return None;
                };
                Some(Cost {
                    opponent_gains_life: amount,
                    ..Cost::default()
                })
            }
            Some(text) => self.alt_cost_of(text),
            None => {
                self.block("static:AlternativeCost without a cost");
                None
            }
        };
        let named = match rd.get("Condition") {
            None => Some(None),
            Some("PlayerTurn") => Some(Some(Condition::YourTurn)),
            Some("NotPlayerTurn") => Some(Some(Condition::NotYourTurn)),
            Some(other) => {
                self.block(format!("condition:{other}"));
                None
            }
        };
        let present = self.condition(rd);
        let (cost, named, mut present) = (cost?, named?, present?);
        // CR 118.9. Forge checks the second variable only after
        // the first, defaulting both comparisons to GE1.
        if let Some(second) = rd.get("CheckSecondSVar") {
            let other =
                self.checked_amount(second, rd.get("SecondSVarCompare").unwrap_or("GE1"), false)?;
            let test = |cond: Condition| match cond {
                Condition::Compare {
                    amount: Amount::Count(what),
                    cmp: Cmp::AtLeast,
                    n: 1,
                } if what.simple_branch() => Some(what),
                _ => None,
            };
            let (Some(_), Some(left), Some(right)) = (
                rd.rec.get("CheckSVar"),
                present.take().and_then(test),
                test(other),
            ) else {
                self.block("condition:paired battlefield presence");
                return None;
            };
            present = Some(Condition::ControlPair(Box::new([left, right])));
        }
        let only_if = match (named, present) {
            (Some(_), Some(_)) => {
                self.block("condition:two");
                return None;
            }
            (a, b) => a.or(b),
        };
        Some(AbilityDef::AlternativeCost(AltCost {
            kind: AltKind::Rather,
            cost,
            only_if,
            own_mana: false,
        }))
    }
}

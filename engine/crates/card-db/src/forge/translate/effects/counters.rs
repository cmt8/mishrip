//! Place or multiply counters on the objects selected by an effect.

use super::super::{Chain, Named, Rd, Tx, player_counter_kind, positive_keyword_number, shape};
use card_model::{
    ActivationZone, Amount, Calc, CardType, Condition, CounterKind, Effect, Measure, ObjRef,
    PlayerRef, Selector, TargetFilter, Who,
};

impl<'a> Tx<'a> {
    pub(super) fn choose_for_counters(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let what = self.permanent_selector(rd.get("Choices")?)?;
        let kind = self.counter_kind(rd.get("CounterType"))?;
        rd.get("ChoiceTitle");
        let optional = match rd.get("ChoiceOptional") {
            None => false,
            Some("True") => true,
            _ => {
                self.block("PutCounter:unsupported optional choice");
                return None;
            }
        };
        let n = rd.get("CounterNum").unwrap_or("1");
        Some(if let Some(count) = positive_keyword_number(n) {
            if let Some(n) = rd.get("ChoiceAmount") {
                if optional || rd.get("MinChoiceAmount") != Some("0") {
                    self.block("PutCounter:unsupported choice range");
                    return None;
                }
                Effect::ChooseCounterRecipients {
                    what,
                    kind,
                    count,
                    limit: n.parse::<u8>().ok().filter(|n| *n >= 2)?,
                }
            } else {
                Effect::ChooseCounterRecipient {
                    what,
                    kind,
                    count,
                    optional,
                }
            }
        } else if chain.groups.is_empty()
            && chain.targets == [TargetFilter::Creature]
            && chain.target_moved == Some((0, "Exile"))
            && chain.noted_at.is_none()
            && self.outcome.is_none()
            && matches!(
                chain.effects.as_slice(),
                [Effect::Exile {
                    what: ObjRef::Target(0)
                }]
            )
        {
            // CR 608.2h. The recipient isn't a second target.
            // Count only the creature actually exiled this way.
            let measure = match self.svar(n)? {
                "Targeted$CardPower" => Measure::Power,
                "Targeted$CardToughness" => Measure::Toughness,
                "Targeted$CardManaCost" => Measure::ManaValue,
                _ => {
                    self.block("PutCounter:expected a measure of the previous target");
                    return None;
                }
            };
            chain.note_moved_target.set(true);
            Effect::ChooseCountersFromExile {
                what,
                kind,
                measure,
                optional,
            }
        } else {
            self.block("PutCounter:choice requires a fixed number or previously exiled creature");
            return None;
        })
    }

    pub(super) fn counters_on_source_and_target(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
    ) -> Option<Effect> {
        let rec = rd.rec;
        if self.in_spell
            || !self.permanent()
            || self.in_effect
            || self.in_delayed
            || self.granting != 0
            || self.from_zone != ActivationZone::Battlefield
            || rec.get("SubAbility").is_some()
            || rd.get("CounterNum").unwrap_or("1") != "1"
        {
            self.block("PutCounter:unsupported source and target");
            return None;
        }
        rd.get("Defined");
        if rec.get("ValidTgts").is_some() {
            if !chain.targets.is_empty()
                || !chain.effects.is_empty()
                || rec.get("TargetMax").unwrap_or("1") != "1"
                || !matches!(rec.get("TargetMin"), None | Some("0" | "1"))
            {
                self.block("PutCounter:one independent target required");
                return None;
            }
            self.target_slots(rd, chain, false)?;
            // The optional target does not make the entire
            // simultaneous instruction optional.
            chain.fresh_group = None;
        } else if !matches!(
            chain.effects.as_slice(),
            [Effect::Apply {
                what: ObjRef::Target(0),
                until_end_of_turn: true,
                ..
            }]
        ) || !chain.groups.is_empty()
        {
            self.block("PutCounter:previous permanent target required");
            return None;
        }
        let slot = self.parent_permanent(chain)?;
        chain.refers_to_targets.set(true);
        let kinds = match (rd.get("CounterType"), rd.get("CounterTypes")) {
            (Some(kind), None) => vec![self.counter_kind(Some(kind))?],
            (None, Some(list)) => {
                let Some((a, b)) = list.split_once(',') else {
                    self.block("PutCounter:expected two counter kinds");
                    return None;
                };
                let kinds = vec![
                    self.counter_kind(Some(a.trim()))?,
                    self.counter_kind(Some(b.trim()))?,
                ];
                if kinds[0] == kinds[1] {
                    self.block("PutCounter:duplicate counter kind");
                    return None;
                }
                kinds
            }
            _ => {
                self.block("PutCounter:unrecognized counter kinds");
                return None;
            }
        };
        Some(Effect::Together(
            kinds
                .into_iter()
                .flat_map(|kind| {
                    [ObjRef::This, ObjRef::Target(slot)].map(|what| Effect::PutCounters {
                        what,
                        kind,
                        count: Amount::Fixed(1),
                    })
                })
                .collect(),
        ))
    }

    pub(super) fn put_counters(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        // Forge's other instructions that put counters, without one `CounterType$`
        // (they used to be `counter:?`): keyword actions and choices of their own.
        if rd.rec.get("CounterType").is_none() {
            for key in [
                "Monstrosity",
                "Bolster",
                "Adapt",
                "Support",
                "TriggeredCounterMap",
                "SharedKeywords",
                "Choices",
            ] {
                if rd.rec.get(key).is_some() {
                    self.block(format!("PutCounter:{key}"));
                    return None;
                }
            }
        }
        // "Put a +1/+1 counter and a trample counter on target creature": several
        // kinds named (`CounterTypes$`), the same number of each on the same object.
        let kinds: Vec<CounterKind> = match (rd.get("CounterTypes"), rd.rec.get("CounterType")) {
            (Some(list), None) => {
                let mut v = Vec::new();
                for k in list.split(',').map(str::trim) {
                    if k.contains('_') || k.contains('$') || k == "Any" {
                        self.block(format!("PutCounter:CounterTypes {}", shape(k)));
                        return None;
                    }
                    v.push(self.counter_kind(Some(k))?);
                }
                v
            }
            // Counters of any one kind (D-084); kinds with rules of their own are
            // named.
            _ => vec![self.counter_kind(rd.get("CounterType"))?],
        };
        let slot = self.target(rd, chain, false);
        let what = match slot {
            Some(i) => Some(ObjRef::Target(i)),
            None => self.group_or_object(rd, chain, triggered),
        };
        // D-212. Count the permanent actually exiled by
        // the parent. A target lost before resolution is
        // never noted. The other target remains independent.
        let n = rd.get("CounterNum").unwrap_or("1");
        let count = if slot == Some(1)
            && chain.groups.is_empty()
            && chain.target_moved == Some((0, "Exile"))
            && chain.noted_at.is_none()
            && matches!(
                chain.effects.as_slice(),
                [Effect::Exile {
                    what: ObjRef::Target(0)
                }]
            )
            && matches!(
                chain.targets[0],
                TargetFilter::Creature | TargetFilter::Permanent(_)
            )
            && self
                .face
                .svars
                .get(n)
                .is_some_and(|s| s == "ParentTargeted$CardManaCost")
            && self.outcome.is_none()
        {
            self.svar(n)?;
            chain.note_moved_target.set(true);
            Some(Amount::NotedTotal(Measure::ManaValue))
        } else if n == "ExiledWith$CardManaCost"
            && triggered
            && slot == Some(0)
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.permanent()
        {
            // D-2358. Face validation requires all three chapters.
            Some(Amount::LinkedCardsManaValue)
        } else if n == "Count$CardPower" && !self.in_effect {
            // D-995. An inline expression has the same
            // meaning as the corresponding named variable.
            Some(Amount::SourcePower)
        } else {
            self.amount(n, chain)
        };
        let (what, count) = (what?, count?);
        let mut each: Vec<Effect> = kinds
            .into_iter()
            .map(|kind| Effect::PutCounters {
                what,
                kind,
                count: count.clone(),
            })
            .collect();
        Some(if each.len() == 1 {
            each.pop().expect("one")
        } else {
            Effect::Together(each)
        })
    }

    pub(super) fn multiply_counters(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        if let Some(m) = rd.get("Multiplier")
            && m != "2"
        {
            self.block(format!("MultiplyCounter:Multiplier {m}"));
            return None;
        }
        let kind = match rd.rec.get("CounterType") {
            None => Some(None),
            Some(_) => {
                let text = rd.get("CounterType");
                match player_counter_kind(text) {
                    Some(k) => Some(Some(k)),
                    None => self.counter_kind(text).map(Some),
                }
            }
        };
        let kind = kind?;
        let slot = self.target(rd, chain, false);
        Some(match (slot, rd.rec.get("Defined")) {
            (Some(i), _) => Effect::DoubleCounters {
                what: ObjRef::Target(i),
                kind,
            },
            // "Double the number of each kind of counter you have."
            (None, Some("You" | "Player.You")) => {
                rd.get("Defined");
                Effect::DoublePlayerCounters {
                    who: PlayerRef::You,
                    kind,
                }
            }
            // "…on each creature you control".
            (None, Some(d)) if d.starts_with("Valid ") => {
                rd.get("Defined");
                // D-2407. One battlefield set, so a permanent
                // matching multiple branches receives counters once.
                Effect::DoubleCountersAll {
                    what: self.permanent_selector(&d["Valid ".len()..])?,
                    kind,
                }
            }
            _ => Effect::DoubleCounters {
                what: self.group_or_object(rd, chain, triggered)?,
                kind,
            },
        })
    }

    pub(super) fn proliferate_remainder(
        &mut self,
        rd: &Rd<'a>,
        noted: &'a str,
        n: u32,
    ) -> Option<Effect> {
        rd.get("Amount");
        if !self.memory || self.in_effect || self.svar(noted)? != "Count$RememberedSize" {
            self.block("param:Proliferate.Amount requires a remembered count");
            return None;
        }
        Some(Effect::ProliferateTimes(Amount::Calc(
            Box::new(Amount::Noted(Vec::new())),
            Calc::From(n),
        )))
    }

    pub(super) fn proliferate_times(&mut self, rd: &Rd<'a>, kind: &str) -> Option<Effect> {
        // CR 608.2h. Read this count when the instruction
        // begins. It does not redefine the resolution's X.
        let times = self.expr(rd.get("Amount")?)?;
        if !matches!(kind, "SP" | "AB")
            || !matches!(times, Amount::X | Amount::Count(_))
            || (matches!(times, Amount::X) != self.has_x_cost)
        {
            self.block("param:Proliferate.Amount unsupported variable");
            return None;
        }
        Some(Effect::ProliferateTimes(times))
    }

    pub(super) fn blight_link(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let who = match self.target(rd, chain, false) {
            Some(i) => PlayerRef::Target(i),
            None => self.player(rd, chain, triggered)?,
        };
        let Some(count) = rd
            .get("Num")
            .and_then(|n| n.parse::<u32>().ok())
            .filter(|n| *n > 0)
        else {
            self.block("Blight:fixed positive amount required");
            return None;
        };
        Some(Effect::Blight { who, count })
    }

    pub(super) fn proliferate_or_time_travel(&mut self, rd: &Rd<'a>, api: &str) -> Option<Effect> {
        let action = if api == "TimeTravel" {
            Effect::TimeTravel
        } else {
            Effect::Proliferate
        };
        let times = match rd.get("Amount") {
            None => Some(1),
            Some(n) => n.parse::<usize>().ok().filter(|n| (1..=10).contains(n)),
        };
        Some(match times {
            Some(1) => action,
            Some(n) => Effect::Seq(vec![action; n]),
            None => {
                self.block(format!("param:{api}.Amount not a number"));
                return None;
            }
        })
    }

    pub(super) fn endure_link(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let count = self.amount(rd.get("Num")?, chain)?;
        let what = self.permanent_ref(rd, chain, triggered)?;
        match what {
            ObjRef::This => {}
            ObjRef::Triggering if self.trig.entered => {}
            _ => {
                self.block("Endure:unknown enduring permanent");
                return None;
            }
        }
        if !self.known.sized_tokens.contains(card_model::ENDURE_TOKEN) {
            self.block("Endure:missing variable-size Spirit");
            return None;
        }
        self.tokens.insert(card_model::ENDURE_TOKEN.to_string());
        Some(Effect::Endure { what, count })
    }

    pub(super) fn earthbend_link(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let land = TargetFilter::Permanent(vec![Selector {
            types: vec![CardType::Land],
            controller: Who::You,
            ..Selector::default()
        }]);
        let what = ObjRef::Target(self.append_targets(chain, land, 1, 1)?);
        let Some(num) = rd.get("Num") else {
            self.block("Earthbend:missing amount");
            return None;
        };
        let count = self.amount(num, chain)?;
        Some(self.earthbend(what, count))
    }

    pub(super) fn empower_link(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        if rd.get("Type") != Some("Jace") || !matches!(rd.get("Defined"), None | Some("You")) {
            self.block("Empower:unsupported type or player");
            return None;
        }
        let Some(num) = rd.get("Num") else {
            self.block("Empower:missing count");
            return None;
        };
        let count = self.amount(num, chain)?;
        let token = String::from("u_empower_jace");
        self.ordinary_token(&token);
        Some(Effect::EmpowerJace { token, count })
    }

    pub(super) fn amass_link(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let Some(subtype) = rd.get("Type").and_then(card_model::CreatureType::named) else {
            self.block("Amass:missing or unknown creature type");
            return None;
        };
        if !matches!(rd.get("Defined"), None | Some("You")) {
            self.block("Amass:other player");
            return None;
        }
        let Some(num) = rd.get("Num") else {
            self.block("Amass:no Num");
            return None;
        };
        let count = self.amount(num, chain)?;
        let token = format!("b_0_0_{}_army", subtype.name().to_ascii_lowercase());
        self.ordinary_token(&token);
        Some(Effect::Amass {
            token,
            subtype,
            count,
        })
    }

    pub(super) fn player_counters(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        api: &str,
        triggered: bool,
    ) -> Option<Effect> {
        let (kind, num) = if api == "Poison" {
            (CounterKind::POISON, rd.get("Num"))
        } else if api == "Radiation" {
            (CounterKind::RAD, rd.get("Num"))
        } else {
            let kind = player_counter_kind(rd.get("CounterType"));
            (kind.expect("checked"), rd.get("CounterNum"))
        };
        let slot = self.target(rd, chain, false);
        let who = match slot {
            Some(i) => Some(PlayerRef::Target(i)),
            None => self.player(rd, chain, triggered),
        };
        let count = self.amount(num.unwrap_or("1"), chain);
        Some(Effect::PlayerCounters {
            who: who?,
            kind,
            count: count?,
        })
    }

    pub(super) fn triggering_player_counters(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        rd.get("Placer");
        rd.get("Defined");
        let kind = self.counter_kind(rd.get("CounterType"))?;
        let Some(count) = rd
            .get("CounterNum")
            .and_then(|n| n.parse::<u32>().ok())
            .filter(|n| *n > 0)
        else {
            self.block("PutCounter:triggering player needs fixed amount");
            return None;
        };
        Some(Effect::TriggeringPlayerPutsCounters { kind, count })
    }

    pub(super) fn counters_per_creature(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let name = rd.get("CounterNumPerDefined")?;
        let Some(filter) = rd
            .get("Defined")
            .and_then(|s| s.strip_prefix("Valid "))
            .filter(|s| !s.contains(',') && s.split('.').next() == Some("Creature"))
        else {
            self.block("PutCounter:expected a set of creatures");
            return None;
        };
        let what = self.selector(filter)?;
        if rd.get("CounterType") != Some("P1P1") {
            self.block("PutCounter:per creature counter kind");
            return None;
        }
        use card_model::CounterQuantity;
        let by = match self.svar(name)? {
            "Count$CardPower/Minus.Count$CardBasePower" if what.above_base_power => {
                CounterQuantity::PowerAboveBase
            }
            "Count$CardToughness" => CounterQuantity::Toughness,
            "Count$CardPower" => CounterQuantity::Power,
            _ => {
                self.block("PutCounter:per creature expression");
                return None;
            }
        };
        Some(Effect::PutCountersPerCreature { what, by })
    }

    pub(super) fn monstrosity_link(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let rec = rd.rec;
        if !self.permanent()
            || self.in_spell
            || self.in_trigger
            || self.in_effect
            || self.granting > 0
            || rec.head() != Some(("AB", "PutCounter"))
        {
            self.block("PutCounter:Monstrosity");
            return None;
        }
        let n = self.amount(rd.get("Monstrosity")?, chain)?;
        Some(Effect::Monstrosity(n))
    }

    pub(super) fn adjust_counters(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        if !chain.targets.is_empty()
            || !chain.effects.is_empty()
            || rd.rec.get("SubAbility").is_some()
            || rd.get("CounterNum").unwrap_or("1") != "1"
            || !matches!(rd.rec.get("EachExistingCounter"), None | Some("True"))
        {
            self.block("AddOrRemoveCounter:expected one counter");
            return None;
        }
        Some(if let Some(kind) = rd.get("CounterType") {
            // D-2458. A named counter need not already be present.
            if rd.rec.get("EachExistingCounter").is_some()
                || rd.rec.get("TgtZone").is_some()
                || rd.rec.get("ValidTgts").is_none()
                || self.target(rd, chain, false) != Some(0)
                || !chain.groups.is_empty()
                || !matches!(
                    chain.targets.as_slice(),
                    [TargetFilter::Permanent(_) | TargetFilter::Creature]
                )
            {
                self.block("AddOrRemoveCounter:expected a single target permanent");
                return None;
            }
            Effect::AdjustTargetCounter(self.counter_kind(Some(kind))?)
        } else {
            match (rd.rec.get("ValidTgts"), rd.rec.get("TgtZone")) {
                (Some("Permanent.inZoneBattlefield,Card.suspended"), Some("Battlefield,Exile")) => {
                    rd.get("ValidTgts");
                    rd.get("TgtZone");
                    self.append_targets(chain, TargetFilter::PermanentOrSuspended, 1, 1)?;
                }
                (Some("Permanent"), None)
                    if self.target(rd, chain, false) == Some(0) && chain.groups.is_empty() => {}
                _ => {
                    self.block("AddOrRemoveCounter:expected one permanent or suspended card");
                    return None;
                }
            }
            Effect::AdjustCounters {
                each: rd.get("EachExistingCounter").is_some(),
            }
        })
    }

    pub(super) fn add_existing_counter(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
    ) -> Option<Effect> {
        // D-990. The counter is chosen on resolution. The
        // permanent or player need not have any at announcement.
        rd.get("CounterType");
        if rd.get("CounterNum").unwrap_or("1") != "1"
            || !matches!(
                rd.rec.get("ValidTgts"),
                Some("Permanent" | "Permanent,Player" | "Player,Permanent" | "Player")
            )
            || self.target(rd, chain, false) != Some(0)
            || !chain.groups.is_empty()
            || !chain.effects.is_empty()
            || rd.rec.get("SubAbility").is_some()
            || !matches!(rd.rec.get("EachExistingCounter"), None | Some("True"))
        {
            self.block("PutCounter:existing kind needs one permanent or player");
            return None;
        }
        Some(Effect::AddExistingCounter {
            each: rd.get("EachExistingCounter").is_some(),
        })
    }

    pub(super) fn copy_counters_from_source(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        rd.get("CounterType");
        // D-1034. An activated ability has its own source, not a
        // departing trigger subject. Keep that distinction in IR.
        Some(
            if rd.get("EachFromSource") == Some("Self")
                && self.permanent()
                && !self.in_spell
                && !self.in_trigger
                && !self.in_effect
                && self.from_zone == ActivationZone::Battlefield
            {
                let what = self.permanent_ref(rd, chain, triggered)?;
                if !matches!(what, ObjRef::Target(_)) {
                    self.block("PutCounter:source counters need a permanent target");
                    return None;
                }
                Effect::PutSourceCounters { what }
            } else {
                if !self.in_trigger
                    || !self.trig.left
                    || !matches!(self.trig.named("TriggeredCard"), Some(Named::It))
                    || rd.get("EachFromSource") != Some("TriggeredCardLKICopy")
                {
                    self.block("PutCounter:EachFromSource needs one departed permanent");
                    return None;
                }
                let what = self.permanent_ref(rd, chain, triggered)?;
                if !matches!(what, ObjRef::Target(_) | ObjRef::This) {
                    self.block("PutCounter:EachFromSource recipient");
                    return None;
                }
                Effect::PutDepartedCounters { what }
            },
        )
    }

    pub(super) fn counters_on_defined_group(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
    ) -> Option<Effect> {
        let filter = rd.get("Defined")?.strip_prefix("Valid ")?;
        let what = self.selector(filter)?;
        let kind = self.counter_kind(rd.get("CounterType"))?;
        let count = self.amount(rd.get("CounterNum").unwrap_or("1"), chain)?;
        Some(Effect::PutCountersAll {
            what,
            controller: None,
            by_target: false,
            kind,
            count,
        })
    }

    pub(super) fn distribute_counters(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let n = rd.get("CounterNum")?;
        let kind = self.counter_kind(rd.get("CounterType"))?;
        rd.get("Choices");
        rd.get("ChoiceTitle");
        if rd.get("ChoiceAmount") != Some(n)
            || rd.get("DividedAsYouChoose") != Some(n)
            || rd.get("MinChoiceAmount") != Some("1")
        {
            self.block("PutCounter:inconsistent division limits");
            return None;
        }
        Some(match self.expr(n)? {
            Amount::DepartedCounters(Some(k)) if self.trig.left && k == kind => {
                Effect::DistributeDepartedCounters(kind)
            }
            Amount::EnteredThisTurn { .. } if !self.trig.left => {
                // CR 608.2h. Keep the same binding as any
                // earlier gain, including through replacements.
                Effect::DistributeCounters {
                    kind,
                    count: self.amount(n, chain)?,
                }
            }
            _ => {
                self.block("PutCounter:unsupported division count");
                return None;
            }
        })
    }

    pub(super) fn conditional_entry_counters(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
    ) -> Option<Effect> {
        let subtype = rd.get("Defined")?.strip_prefix("TriggeredCardLKICopy.")?;
        if !card_model::is_creature_type(subtype) {
            self.block("PutCounter:entrant subtype");
            return None;
        }
        let kind = self.counter_kind(rd.get("CounterType"))?;
        let count = self.amount(rd.get("CounterNum").unwrap_or("1"), chain)?;
        let what = ObjRef::Triggering;
        Some(Effect::If {
            test: Condition::Is {
                what,
                matches: vec![Selector {
                    subtypes: vec![subtype.to_string()],
                    ..Selector::default()
                }],
                negated: false,
            },
            then: Box::new(Effect::PutCounters { what, kind, count }),
        })
    }

    pub(super) fn counters_on_targets(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        rd.get("ValidCards");
        let slot = self.parent_permanent(chain)?;
        let creature = match chain.targets.as_slice() {
            [TargetFilter::Creature] => true,
            [TargetFilter::Permanent(filters)] => {
                !filters.is_empty() && filters.iter().all(|s| s.types == [CardType::Creature])
            }
            _ => false,
        };
        let fixed = |v: Option<&str>| v.and_then(|x| x.parse::<u32>().ok()).filter(|n| *n > 0);
        let first = self.counter_kind(rd.get("CounterType"))?;
        let second = self.counter_kind(rd.get("CounterType2"))?;
        let amounts = fixed(rd.get("CounterNum")).zip(fixed(rd.get("CounterNum2")));
        let Some((a, b)) =
            amounts.filter(|_| creature && first != second && chain.groups.is_empty())
        else {
            self.block("PutCounterAll:expected two fixed counts on one target creature");
            return None;
        };
        chain.refers_to_targets.set(true);
        let put = |kind, n| Effect::PutCounters {
            what: ObjRef::Target(slot),
            kind,
            count: Amount::Fixed(n),
        };
        Some(Effect::Together(vec![put(first, a), put(second, b)]))
    }

    pub(super) fn counters_on_two_groups(&mut self, rd: &Rd<'a>, api: &str) -> Option<Effect> {
        let a = self.valid_cards(rd, api)?;
        let b = self.permanent_selector(rd.get("ValidCards2")?)?;
        let first = self.counter_kind(rd.get("CounterType"))?;
        let second = self.counter_kind(rd.get("CounterType2"))?;
        let fixed = |s: &str| s.parse::<u32>().ok().filter(|n| *n > 0);
        let x = rd.get("CounterNum").unwrap_or("1");
        let y = rd.get("CounterNum2").unwrap_or(x);
        let Some((m, n)) = fixed(x).zip(fixed(y)).filter(|_| first != second) else {
            self.block("PutCounterAll:expected two different kinds and positive fixed counts");
            return None;
        };
        let put = |what, kind, count| Effect::PutCountersAll {
            what,
            controller: None,
            by_target: false,
            kind,
            count: Amount::Fixed(count),
        };
        Some(Effect::Together(vec![put(a, first, m), put(b, second, n)]))
    }

    pub(super) fn player_places_counters(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
    ) -> Option<Effect> {
        rd.get("Placer");
        let Some(cards) = rd
            .get("ValidCards")
            .and_then(|s| s.strip_suffix(".TargetedPlayerCtrl"))
            .filter(|s| matches!(*s, "Creature" | "Artifact" | "Permanent"))
        else {
            self.block("PutCounterAll:targeted placer must control the recipient group");
            return None;
        };
        let slot = self.target(rd, chain, false)?;
        if !matches!(
            chain.targets.as_slice(),
            [TargetFilter::Player | TargetFilter::Opponent]
        ) || !chain.groups.is_empty()
        {
            self.block("PutCounterAll:expected one player as the placer");
            return None;
        }
        Some(Effect::PutCountersAll {
            what: self.selector(cards)?,
            controller: Some(slot),
            by_target: true,
            kind: self.counter_kind(rd.get("CounterType"))?,
            count: self.amount(rd.get("CounterNum").unwrap_or("1"), chain)?,
        })
    }

    pub(super) fn counters_on_group(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        api: &str,
    ) -> Option<Effect> {
        // Stack description only. The actual filter is required.
        rd.get("ValidCardsDesc");
        let kind = self.counter_kind(rd.get("CounterType"));
        let what = self.valid_cards(rd, api);
        let count = self.amount(rd.get("CounterNum").unwrap_or("1"), chain);
        let controller = if rd.rec.get("ValidTgts").is_some() {
            let slot = self.target(rd, chain, false)?;
            if !matches!(
                chain.targets.get(slot as usize),
                Some(TargetFilter::Player | TargetFilter::Opponent)
            ) || chain.fresh_group.is_some()
                || !matches!(
                    rd.rec.get("ValidCards"),
                    Some("Creature" | "Artifact" | "Permanent")
                )
            {
                self.block("PutCounterAll:expected one player and a permanent type");
                return None;
            }
            Some(slot)
        } else {
            None
        };
        Some(Effect::PutCountersAll {
            what: what?,
            controller,
            by_target: false,
            kind: kind?,
            count: count?,
        })
    }
}

//! Check which counters move or are removed and how later effects use the result.

use super::{
    Chain, Named, Rd, Tx, keyword, player_counter_kind, positive_keyword_number, require_fields,
};
use card_model::{
    ActivationZone, Amount, Cmp, Condition, CounterKind, Effect, ObjRef, PlayerRef, Selector,
    TargetFilter, TargetGroup, Who,
};

impl<'a> Tx<'a> {
    /// D-2472. Unlike a one-per-permanent choice, any number of
    /// removable counters may be selected in a single allocation.
    fn remove_among_for_result(
        &mut self,
        rd: &Rd<'a>,
        chain: &Chain,
        triggered: bool,
    ) -> Option<Effect> {
        if !chain.targets.is_empty()
            || !chain.effects.is_empty()
            || rd.get("RememberAmount") != Some("True")
            || rd.get("CounterNum") != Some("Any")
            || rd.get("ChoiceOptional") != Some("True")
        {
            return None;
        }
        let choices = rd.get("Choices")?;
        let which = rd.get("CounterType")?;
        let next = rd.get("SubAbility")?;
        let link = self.sub(next)?;
        let amount = Amount::Outcome(card_model::Outcome::CountersRemoved);
        let (what, kind, then, end) = match link.head()? {
            ("DB", "Draw") if !triggered && self.in_spell && which == "Any" => {
                let count = link.get("NumCards")?;
                let loss = link.get("SubAbility")?;
                require_fields(
                    link,
                    &[
                        ("DB", "Draw"),
                        ("Defined", "You"),
                        ("NumCards", count),
                        ("SubAbility", loss),
                    ],
                )?;
                let loss = self.sub(loss)?;
                let end = loss.get("SubAbility")?;
                require_fields(
                    loss,
                    &[
                        ("DB", "LoseLife"),
                        ("Defined", "You"),
                        ("LifeAmount", count),
                        ("SubAbility", end),
                    ],
                )?;
                if self.svar(count)? != "Count$RememberedNumber" {
                    return None;
                }
                (
                    self.permanent_selector(choices)?,
                    None,
                    Effect::Seq(vec![
                        Effect::Draw {
                            who: PlayerRef::You,
                            amount: amount.clone(),
                        },
                        Effect::LoseLife {
                            who: PlayerRef::You,
                            amount,
                        },
                    ]),
                    end,
                )
            }
            ("DB", "PutCounter")
                if triggered
                    && self.optional_trigger
                    && self.trig.entered
                    && self.trig.it_is_this
                    && !matches!(which, "Any" | "All") =>
            {
                let count = link.get("CounterNum")?;
                let end = link.get("SubAbility")?;
                require_fields(
                    link,
                    &[
                        ("DB", "PutCounter"),
                        ("Defined", "TriggeredCardLKICopy"),
                        ("CounterType", which),
                        ("CounterNum", count),
                        ("SubAbility", end),
                    ],
                )?;
                if self.svar(count)? != "Count$RememberedNumber/Twice" {
                    return None;
                }
                let kind = self.counter_kind(Some(which))?;
                // This predicate is already implied by a nonempty
                // removable share of the required kind.
                let base = choices.strip_suffix(&format!("+counters_GE1_{which}"))?;
                (
                    self.permanent_selector(base)?,
                    Some(kind),
                    Effect::PutCounters {
                        what: ObjRef::This,
                        kind,
                        count: Amount::Calc(Box::new(amount), card_model::Calc::Times(2)),
                    },
                    end,
                )
            }
            _ => return None,
        };
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Effect::RemoveAmongForResult {
            what,
            kind,
            then: Box::new(then),
        })
    }

    // ------------------------------------------------------------------ effects

    /// D-893, D-2007. A singular list gives one counter. A
    /// ChosenFromList in a pair adds a simultaneous fixed kind.
    pub(super) fn chosen_counter(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let (fixed, list) = match (rd.get("CounterType"), rd.get("CounterTypes")) {
            (Some(s), None) => (None, s),
            (None, Some(pair)) => {
                let (a, b) = pair.split_once(',')?;
                let name = match (a.trim(), b.trim()) {
                    ("ChosenFromList", name) | (name, "ChosenFromList") => name,
                    _ => return None,
                };
                (Some(self.counter_kind(Some(name))?), rd.get("TypeList")?)
            }
            _ => return None,
        };
        let mut kinds = Vec::new();
        for name in list.split(',').map(str::trim) {
            let kind = self.counter_kind(Some(name))?;
            if fixed == Some(kind) || kinds.contains(&kind) {
                return None;
            }
            kinds.push(kind);
        }
        let what = match self.target(rd, chain, false) {
            Some(slot) => ObjRef::Target(slot),
            None => self.group_or_object(rd, chain, triggered)?,
        };
        let one = match what {
            ObjRef::This => !self.in_spell && self.permanent(),
            ObjRef::Host => self.enchant.is_some() || self.equipment,
            // CR 508.3a. The individual attacker remains the
            // recipient even if it stops attacking before resolution.
            ObjRef::Triggering => {
                triggered
                    && chain.targets.is_empty()
                    && self.trig.it.contains(&"TriggeredAttacker")
                    && matches!(
                        rd.rec.get("Defined"),
                        Some("TriggeredAttacker" | "TriggeredAttackerLKICopy")
                    )
            }
            ObjRef::Target(i) => matches!(
                chain.targets.get(usize::from(i)),
                Some(TargetFilter::Creature | TargetFilter::Permanent(_))
            ),
            ObjRef::Noted => {
                chain.noted_at == Some("Battlefield")
                    && ((chain.target_moved == Some((0, "Battlefield"))
                        && chain.targets.len() == 1
                        && chain.effects.len() == 1)
                        || (fixed.is_none()
                            && chain.targets.is_empty()
                            && matches!(chain.effects.as_slice(),[Effect::Note(make)]
                                if matches!(make.as_ref(),Effect::CreateToken{
                                    who:PlayerRef::You,count:Amount::Fixed(1),..}))))
            }
            _ => false,
        };
        let optional = what == ObjRef::Target(0)
            && chain.targets.len() == 1
            && chain.fresh_group == Some((0, 1))
            && matches!(chain.groups.as_slice(),[g] if g.min==0 && g.variable.is_none());
        if !one
            || (!optional && (!chain.groups.is_empty() || chain.fresh_group.is_some()))
            || kinds.len() < 2
            || rd.get("CounterNum").unwrap_or("1") != "1"
        {
            return None;
        }
        match (rd.get("RandomType"), rd.get("UniqueType")) {
            (None, None) => Some(Effect::PutChosenCounter { what, fixed, kinds }),
            // D-2151. A random kind the source lacks on resolution.
            (Some("True"), Some("True"))
                if fixed.is_none()
                    && what == ObjRef::This
                    && triggered
                    && self.granting == 0
                    && !self.in_effect
                    && chain.targets.is_empty() =>
            {
                Some(Effect::RandomMissingCounter(kinds))
            }
            _ => None,
        }
    }

    /// D-984. Forge stores one entry per removed counter, or a
    /// single amount. Only a numeric result escapes this instruction.
    pub(super) fn removal_result(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        if self.outcome.is_some() || self.memory || self.in_effect || self.in_delayed {
            return None;
        }
        if rd.rec.get("CounterNum") == Some("Any") {
            return self.remove_among_for_result(rd, chain, triggered);
        }
        let numeric = match (rd.get("RememberRemoved"), rd.get("RememberAmount")) {
            (Some("True"), None) => false,
            (None, Some("True")) => true,
            _ => return None,
        };
        let optional = match rd.get("Optional") {
            None => false,
            Some("True") if rd.rec.get("CounterNum") == Some("All") => true,
            _ => return None,
        };
        let mut exile_owner = None;
        let choices = if let Some(choices) = rd.get("Choices") {
            if optional
                || rd.rec.get("Defined").is_some()
                || rd.rec.get("ValidTgts").is_some()
                || rd.rec.get("CounterNum").unwrap_or("1") != "1"
            {
                return None;
            }
            match rd.get("ChoiceZone").unwrap_or("Battlefield") {
                "Battlefield" if rd.get("ChoiceOptional") == Some("True") => {
                    Some(self.permanent_selector(choices)?)
                }
                "Exile"
                    if triggered
                        && self.optional_trigger
                        && self.trig.is_player("TriggeredTarget")
                        && !numeric
                        && chain.effects.is_empty()
                        && chain.targets.is_empty()
                        && choices
                            == format!(
                                "Card.counters_GE1_{}+OwnedBy TriggeredTarget",
                                rd.rec.get("CounterType")?
                            ) =>
                {
                    exile_owner = Some(PlayerRef::TriggeringPlayer);
                    Some(Selector::default())
                }
                _ => return None,
            }
        } else {
            None
        };
        let from = if choices.is_some() {
            None
        } else if rd.rec.get("ValidTgts").is_some() {
            let slot = self.target(rd, chain, false)?;
            let filter = chain.targets.get(usize::from(slot))?;
            if chain.fresh_group.is_some() || !filter.allows_permanents() || filter.allows_players()
            {
                return None;
            }
            Some(ObjRef::Target(slot))
        } else if !self.in_spell
            && self.permanent()
            && rd.get("Defined").unwrap_or("Self") == "Self"
        {
            Some(ObjRef::This)
        } else {
            return None;
        };
        let kind = self.counter_kind(rd.get("CounterType"))?;
        let mut retain = None;
        let count = match rd.get("CounterNum").unwrap_or("1") {
            "All" => None,
            n if let Some(n) = positive_keyword_number(n) => Some(n),
            // CR 609.3. Only subtract from the specified counter
            // kind on this same permanent, with no optional payment.
            name if from == Some(ObjRef::This) && !optional => {
                let (which, keep) = self
                    .svar(name)?
                    .strip_prefix("Count$CardCounters.")?
                    .split_once("/Minus.")?;
                if which != rd.rec.get("CounterType")? {
                    return None;
                }
                retain = Some(positive_keyword_number(keep)?);
                None
            }
            _ => return None,
        };
        let next = rd.get("SubAbility")?;
        let mut link = self.sub(next)?;
        // D-1867. Count only the counters actually removed. The
        // subsequent exile establishes a new, independent card set.
        if numeric
            && exile_owner.is_none()
            && let Some(what) = &choices
            && link.head() == Some(("DB", "Dig"))
        {
            let number = link.get("DigNum")?;
            let grant = link.get("SubAbility")?;
            require_fields(
                link,
                &[
                    ("DB", "Dig"),
                    ("Defined", "You"),
                    ("DigNum", number),
                    ("ChangeNum", "All"),
                    ("DestinationZone", "Exile"),
                    ("Imprint", "True"),
                    ("SubAbility", grant),
                ],
            )?;
            if self.svar(number)? != "Count$RememberedNumber" {
                return None;
            }
            let permission = self.play_exiled_this_turn(grant, true)?;
            return Some(Effect::RemoveChosenForResult {
                what: what.clone(),
                kind,
                exile_owner: None,
                then: Box::new(Effect::Seq(vec![
                    Effect::Note(Box::new(Effect::ExileTop {
                        who: PlayerRef::You,
                        count: Amount::Outcome(card_model::Outcome::CountersRemoved),
                    })),
                    permission,
                ])),
            });
        }
        let mut variable = None;
        for _ in 0..32 {
            // Only immediate numeric reads of a terminated result.
            // No new targets, nested results, or extra memory users.
            if link.head() == Some(("DB", "Cleanup")) {
                break;
            }
            if !matches!(
                link.head(),
                Some((
                    "DB",
                    "GainLife"
                        | "SetState"
                        | "Untap"
                        | "Token"
                        | "Draw"
                        | "Mana"
                        | "PutCounter"
                        | "Sacrifice"
                ))
            ) {
                return None;
            }
            for key in [
                "ConditionCheckSVar",
                "LifeAmount",
                "TokenAmount",
                "NumCards",
                "Amount",
                "CounterNum",
            ] {
                let Some(name) = link.get(key) else { continue };
                let amount = match self.face.svars.get(name).map(String::as_str) {
                    Some("Count$RememberedSize") => true,
                    Some("Count$RememberedNumber") => numeric,
                    _ => false,
                };
                if amount && variable.replace(name).is_some_and(|old| old != name) {
                    return None;
                }
            }
            link = self.sub(link.get("SubAbility")?)?;
        }
        require_fields(link, &[("DB", "Cleanup"), ("ClearRemembered", "True")])?;
        let name = variable?;
        self.svar(name)?;
        let saved = self.pending_is.take();
        self.outcome = Some((name, card_model::Outcome::CountersRemoved));
        let next = self.branch(next, chain, triggered, "RemoveCounter");
        self.outcome = None;
        self.pending_is = saved;
        let then = next?;
        // A skipped or declined removal cannot suppress an
        // unconditional instruction or an "if you didn't" branch.
        if (optional
            || rd.rec.get("ConditionPresent").is_some()
            || rd.rec.get("ConditionCheckSVar").is_some())
            && !matches!(
                &then,
                Effect::If {
                    test: Condition::Compare {
                        amount: Amount::Outcome(card_model::Outcome::CountersRemoved),
                        cmp: Cmp::AtLeast,
                        n: 1..
                    },
                    ..
                }
            )
        {
            return None;
        }
        if let Some(what) = choices {
            let then = if exile_owner.is_some() {
                // D-1038. One payment, one shared condition. Declining
                // cannot produce a reward or suppress a separate effect.
                let check = Condition::Compare {
                    amount: Amount::Outcome(card_model::Outcome::CountersRemoved),
                    cmp: Cmp::AtLeast,
                    n: 1,
                };
                let parts = match then {
                    Effect::Seq(v) => v,
                    part => vec![part],
                };
                let mut paid = Vec::new();
                for part in parts {
                    match part {
                        Effect::If { test, then } if test == check => paid.push(*then),
                        _ => return None,
                    }
                }
                Effect::If {
                    test: check,
                    then: Box::new(Effect::Seq(paid)),
                }
            } else {
                then
            };
            return Some(Effect::RemoveChosenForResult {
                what,
                exile_owner,
                kind,
                then: Box::new(then),
            });
        }
        if let Some(keep) = retain {
            return Some(Effect::RemoveAllButForResult {
                kind,
                keep,
                then: Box::new(then),
            });
        }
        let e = Effect::RemoveForResult {
            from: from?,
            kind,
            count,
            then: Box::new(then),
        };
        Some(if optional {
            Effect::May(Box::new(e))
        } else {
            e
        })
    }

    /// Forge's CountersRemoveEffect. An omitted Defined means the
    /// source permanent. "Any" permits a mixture of kinds, "All"
    /// removes every counter. A choice is made at resolution.
    pub(super) fn remove_counters(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        use card_model::CounterSubject;
        let which = rd.get("CounterType");
        let n = rd.get("CounterNum").unwrap_or("1");
        let up_to = match (rd.get("UpTo"), rd.get("Optional")) {
            (None, None) => false,
            (Some("True"), None) => true,
            (None, Some("True")) if n == "1" => true,
            _ => {
                self.block("RemoveCounter:optional quantity");
                return None;
            }
        };
        let from = if rd.rec.get("ValidTgts").is_some() {
            let slot = self.target(rd, chain, false)?;
            if chain.fresh_group.is_some_and(|(_, n)| n > 1) {
                self.block("RemoveCounter:several targets");
                return None;
            }
            CounterSubject::Target(slot)
        } else if matches!(
            rd.rec.get("Defined"),
            Some("You" | "Player" | "Opponent" | "Player.Opponent")
        ) {
            CounterSubject::Players(self.player(rd, chain, triggered)?)
        } else {
            let object = self.object(rd, chain, triggered)?;
            if matches!(
                object,
                ObjRef::Noted
                    | ObjRef::ThisCard
                    | ObjRef::DepartedAura { .. }
                    | ObjRef::TriggeringCard
            ) || (object == ObjRef::This && self.in_spell)
                || (matches!(object, ObjRef::Target(_)) && chain.targets.len() != 1)
            {
                self.block("RemoveCounter:needs one permanent");
                return None;
            }
            CounterSubject::Object(object)
        };
        let (can_be_player, can_be_permanent) = match from {
            CounterSubject::Target(i) | CounterSubject::Object(ObjRef::Target(i)) => {
                let filter = &chain.targets[usize::from(i)];
                (filter.allows_players(), filter.allows_permanents())
            }
            CounterSubject::Players(_) => (true, false),
            _ => (false, true),
        };
        if matches!(from, CounterSubject::Object(_)) && can_be_player {
            self.block("RemoveCounter:ambiguous Targeted");
            return None;
        }
        let kind = match which {
            Some("Any") if n != "All" => None,
            Some("All") if n == "All" => None,
            Some("Any" | "All") => {
                self.block("RemoveCounter:kind/quantity");
                return None;
            }
            _ if can_be_player => {
                let Some(k) = player_counter_kind(which).filter(|_| !can_be_permanent) else {
                    self.block("RemoveCounter:wrong player counter");
                    return None;
                };
                Some(k)
            }
            _ => Some(self.counter_kind(which)?),
        };
        let count = match n {
            "All" if !up_to => None,
            // CR 107.1c. One target, unlimited optional quantity.
            "Any"
                if !up_to
                    && kind.is_none()
                    && can_be_permanent
                    && !can_be_player
                    && matches!(from, CounterSubject::Target(_))
                    && chain.fresh_group.is_none() =>
            {
                None
            }
            "Any" | "All" => {
                self.block("RemoveCounter:quantity");
                return None;
            }
            _ => Some(self.amount(n, chain)?),
        };
        if matches!(from, CounterSubject::Players(_))
            && (up_to || (kind.is_none() && count.is_some()))
        {
            self.block("RemoveCounter:several players choosing");
            return None;
        }
        Some(Effect::RemoveCounters {
            from,
            kind,
            count,
            up_to: up_to || n == "Any",
        })
    }

    /// Forge's CountersRemoveAllEffect. A number per permanent,
    /// all of one kind per permanent, or every counter on each.
    pub(super) fn remove_counters_all(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        use card_model::CounterSubject;
        if rd.get("ValidZone").is_some_and(|z| z != "Battlefield") {
            self.block("RemoveCounterAll:zone");
            return None;
        }
        let from = match rd.get("ValidCards") {
            Some("Card.Self") if !self.in_spell && !self.in_effect => {
                CounterSubject::Object(ObjRef::This)
            }
            Some(filter) => {
                CounterSubject::Each(Box::new(match self.battlefield_relation(filter)? {
                    Some(sel) => sel,
                    None => self.selector(filter)?,
                }))
            }
            None => {
                self.block("RemoveCounterAll:missing filter");
                return None;
            }
        };
        let (kind, count) = match (
            rd.get("AllCounterTypes"),
            rd.get("AllCounters"),
            rd.get("CounterType"),
            rd.get("CounterNum"),
        ) {
            (Some("True"), None, None, None) => (None, None),
            (None, Some("True"), Some(k), None) => (Some(self.counter_kind(Some(k))?), None),
            (None, None, Some(k), Some(n)) if !matches!(n, "Any" | "All") => (
                Some(self.counter_kind(Some(k))?),
                Some(self.amount(n, chain)?),
            ),
            _ => {
                self.block("RemoveCounterAll:kind/quantity");
                return None;
            }
        };
        Some(Effect::RemoveCounters {
            from,
            kind,
            count,
            up_to: false,
        })
    }

    /// CR 122.5. CountersMoveEffect reads its source and destination
    /// separately. Two targets are an ordered pair, not a repeated effect.
    pub(super) fn move_counters(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        use card_model::{CounterRoute, MoveCount};
        let count = match rd.get("CounterNum").unwrap_or("1") {
            "1" => MoveCount::One,
            "Any" => MoveCount::Any,
            "All" => MoveCount::All,
            _ => {
                self.block("MoveCounter:quantity");
                return None;
            }
        };
        let kind = match rd.get("CounterType") {
            Some("Any") if count != MoveCount::All => None,
            Some("All") if count != MoveCount::One => None,
            Some("Any" | "All") => {
                self.block("MoveCounter:kind/quantity");
                return None;
            }
            k => Some(self.counter_kind(k)?),
        };
        let source = rd.get("Source");
        let defined = rd.rec.get("Defined");
        let valid = rd.rec.get("ValidTgts").is_some();
        if (source == Some("Self") || defined == Some("Self"))
            && (self.in_spell
                || !self.permanent()
                || self.in_effect
                || self.from_zone != ActivationZone::Battlefield)
        {
            self.block("MoveCounter:source outside the battlefield");
            return None;
        }
        let route = match (
            source,
            defined,
            valid,
            rd.get("ValidSource"),
            rd.get("ValidDefined"),
        ) {
            (None, None, true, None, None)
                if rd.rec.get("TargetMin") == Some("2") && rd.rec.get("TargetMax") == Some("2") =>
            {
                let i = self.target_slots(rd, chain, false)?;
                chain.fresh_group = None;
                CounterRoute::Between {
                    from: ObjRef::Target(i),
                    to: ObjRef::Target(i + 1),
                }
            }
            // D-317. The *other* target need not match the first
            // slot's restrictions. Limit TargetUnique to two slots.
            (Some("ParentTarget"), None, true, None, None)
                if matches!(rd.get("TargetUnique"), None | Some("True"))
                    && rd.get("TargetMin").unwrap_or("1") == "1"
                    && rd.get("TargetMax").unwrap_or("1") == "1"
                    && rd.rec.get("SubAbility").is_none()
                    && chain.groups.is_empty() =>
            {
                let from = self.parent_permanent(chain)?;
                let to = self.target_slots_of(rd.get("ValidTgts")?, 1, 1, chain, false, false)?;
                // D-1378. Opposing controller filters already
                // require two distinct permanents.
                if rd.rec.get("TargetUnique").is_none() {
                    let controlled_by = |slot: u8, who| {
                        matches!(&chain.targets[slot as usize],
                        TargetFilter::Permanent(filters) if !filters.is_empty()
                            && filters.iter().all(|s|s.controller==who))
                    };
                    if !(controlled_by(from, Who::Opponent) && controlled_by(to, Who::You)
                        || controlled_by(from, Who::You) && controlled_by(to, Who::Opponent))
                    {
                        self.block("MoveCounter:overlapping targets without uniqueness");
                        return None;
                    }
                }
                chain.groups.push(TargetGroup {
                    pair: None,
                    first: from,
                    count: 2,
                    min: 2,
                    one_graveyard: false,
                    variable: None,
                    division: None,
                });
                CounterRoute::Between {
                    from: ObjRef::Target(from),
                    to: ObjRef::Target(to),
                }
            }
            (Some("Self"), None, true, None, None) => CounterRoute::Between {
                from: ObjRef::This,
                to: self.permanent_ref(rd, chain, triggered)?,
            },
            (None, Some("Self"), true, None, None) => {
                rd.get("Defined");
                CounterRoute::Between {
                    from: ObjRef::Target(self.target_slots(rd, chain, false)?),
                    to: ObjRef::This,
                }
            }
            (Some("Self"), Some("TriggeredCardLKICopy"), false, None, None)
                if triggered
                    && !self.trig.left
                    && matches!(self.trig.named("TriggeredCard"), Some(Named::It)) =>
            {
                CounterRoute::Between {
                    from: ObjRef::This,
                    to: self.permanent_ref(rd, chain, triggered)?,
                }
            }
            (None, Some("Self" | "Targeted"), false, Some(filter), None)
                if count != MoveCount::One
                    && (kind.is_some() || rd.rec.get("CounterType") == Some("All")) =>
            {
                CounterRoute::Gather {
                    from: Box::new(self.selector(filter)?),
                    to: self.permanent_ref(rd, chain, triggered)?,
                }
            }
            (Some("Self"), None, false, None, Some(filter))
                if kind.is_some() && count == MoveCount::Any =>
            {
                CounterRoute::Distribute {
                    from: ObjRef::This,
                    to: Box::new(self.selector(filter)?),
                }
            }
            _ => {
                self.block("MoveCounter:endpoints");
                return None;
            }
        };
        if chain.fresh_group.is_some() {
            self.block("MoveCounter:ambiguous targets");
            return None;
        }
        Some(Effect::MoveCounters { route, kind, count })
    }

    pub(super) fn counter_kind(&mut self, text: Option<&str>) -> Option<CounterKind> {
        // (Counters on players have their own instructions: `player_counter_kind`.)
        let name = match text {
            Some("P1P1") => return Some(CounterKind::PlusOne),
            Some("M1M1") => return Some(CounterKind::MinusOne),
            // D-101: counters with rules of their own that the engine has (CR 122.1b–d, h).
            Some("SHIELD") => return Some(CounterKind::SHIELD),
            Some("STUN") => return Some(CounterKind::STUN),
            Some("FINALITY") => return Some(CounterKind::FINALITY),
            Some(name) if keyword(name).and_then(CounterKind::of_keyword).is_some() => {
                return keyword(name).and_then(CounterKind::of_keyword);
            }
            Some(name) => name,
            None => {
                self.block("counter:?");
                return None;
            }
        };
        // Kinds with rules of their own (CR 122.1a–j) aren't built (D-084).
        let pt = |n: &str| {
            let mut c = n.chars();
            matches!(c.next(), Some('P' | 'M'))
                && n[1..]
                    .split(['P', 'M'])
                    .all(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))
                && n[1..].contains(['P', 'M'])
        };
        let why = if pt(name) {
            // D-992. Both components use the same sign. Preserve
            // zero components and reject malformed or oversized pairs.
            let sign = char::from(name.as_bytes()[0]);
            if let Some((p, t)) = name[1..].split_once(sign)
                && let (Ok(power), Ok(toughness)) = (p.parse::<u8>(), t.parse::<u8>())
                && p == power.to_string()
                && t == toughness.to_string()
                && let Some(kind) = CounterKind::stat(sign == 'M', power, toughness)
            {
                return Some(kind);
            }
            Some("+X/+Y")
        } else if keyword(name).is_some()
            || matches!(
                name,
                "First Strike" | "Double Strike" | "Exalted" | "Indestructible"
            )
        {
            Some("keyword counter")
        } else {
            match name {
                "DEFENSE" | "HONE" => Some("rules of its own"),
                "POISON" | "ENERGY" | "EXPERIENCE" | "Experience" | "RAD" | "TICKET" => {
                    Some("on players")
                }
                // Forge's words for several kinds at once, not a kind.
                "ALL" | "Any" | "ANY" | "EachFromSource" | "ExistingCounter" => {
                    Some("not one kind")
                }
                _ => None,
            }
        };
        if let Some(why) = why {
            self.block(format!("counter:{name} ({why})"));
            return None;
        }
        // Forge's names are upper case words ("CHARGE", "LORE").
        if !name.chars().all(|c| c.is_ascii_uppercase() || c == '_') {
            self.block(format!("counter:{name}"));
            return None;
        }
        // One multiword name appears without Forge's usual separator.
        let name = if name == "ACQUIREDTASTE" {
            "ACQUIRED_TASTE"
        } else {
            name
        };
        match card_model::CounterName::new(&name.replace('_', " ")) {
            Some(n) => Some(CounterKind::Named(n)),
            None => {
                self.block(format!("counter:{name}"));
                None
            }
        }
    }
}

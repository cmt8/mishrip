//! Resolve references to players and objects in the current effect chain.

use super::{Chain, Named, Rd, Record, Tx, card_type};
use card_model::{
    ActivationZone, CardType, Condition, Effect, ObjRef, PlayerRef, Selector, TargetFilter,
    TargetGroup, TargetRef,
};

impl<'a> Tx<'a> {
    // ------------------------------------------------------------------ references

    /// One player named by Forge's `Defined$`-style name, other than "each player" and
    /// "each opponent": you; the controller or owner of the chain's one target; the
    /// player the trigger's event happened to; the controller of the event's object.
    /// `None` (nothing blocked yet) if the name is none of those.
    pub(super) fn named_player(
        &mut self,
        name: &str,
        chain: &Chain,
        triggered: bool,
    ) -> Option<PlayerRef> {
        if let Some(each) = self.each_player(name) {
            return Some(each);
        }
        match name {
            "You" => Some(PlayerRef::You),
            // D-1046. Reuse the player's existing target slot.
            // An object target would need a controller or owner reference.
            "TargetedPlayer"
                if chain.groups.is_empty()
                    && matches!(
                        chain.targets.as_slice(),
                        [TargetFilter::Player | TargetFilter::Opponent]
                    ) =>
            {
                chain.refers_to_targets.set(true);
                Some(PlayerRef::Target(0))
            }
            // Who controls "those cards" (D-069), or who controls none of them: "each
            // player who can't [sacrifice] discards a card".
            "OppNonRememberedController"
                if self.memory && !self.in_effect && chain.noted_at.is_some() =>
            {
                // Validation requires a single compulsory group discard
                // followed by life loss for the remaining opponents.
                Some(PlayerRef::OpponentsWithoutDiscard)
            }
            "RememberedController" | "NonRememberedController"
                if self.memory && !self.in_effect =>
            {
                if chain.noted_at.is_none() {
                    self.block("remember:read before anything is remembered");
                    return None;
                }
                Some(if name == "RememberedController" {
                    PlayerRef::NotedControllers
                } else {
                    PlayerRef::NotNotedControllers
                })
            }
            "TargetedOrController"
                if chain.groups.is_empty()
                    && matches!(
                        chain.targets.as_slice(),
                        [TargetFilter::AnyTarget | TargetFilter::PlayerOr(_)]
                    ) =>
            {
                chain.refers_to_targets.set(true);
                Some(PlayerRef::TargetOrController(0))
            }
            // "Its controller" / "its owner": of the chain's one target (CR 608.2h). Forge
            // finds no controller for a player or a card in a graveyard, so those are not
            // compiled.
            "TargetedController" | "TargetedOwner" if chain.targets.len() == 1 => {
                if !matches!(
                    chain.targets[0],
                    TargetFilter::AnyTarget
                        | TargetFilter::Creature
                        | TargetFilter::Permanent(_)
                        | TargetFilter::Spell
                        | TargetFilter::SpellMatching(_)
                        | TargetFilter::OnStack {
                            abilities: false,
                            ..
                        }
                ) && !(name == "TargetedController"
                    && matches!(
                        chain.targets[0],
                        TargetFilter::OnStack {
                            abilities: true,
                            ..
                        } | TargetFilter::AbilityOnStack { .. }
                    ))
                {
                    self.block(format!("defined:{name} of a player or card"));
                    return None;
                }
                chain.refers_to_targets.set(true);
                Some(if name == "TargetedController" {
                    PlayerRef::ControllerOf(0)
                } else {
                    PlayerRef::OwnerOf(0)
                })
            }
            // "That player": the player the event happened to — "you", where only the
            // ability's controller's events trigger it.
            // D-1693. "That player" names the player identified at
            // entry, even if the creature changes controllers later.
            "TriggeredCardController"
                if triggered
                    && self.trig.entered
                    && self.trig.is_player(name)
                    && !self.oracle_says("that player") =>
            {
                self.block("defined:ambiguous enchanted player's entrant controller");
                None
            }
            name if triggered && self.trig.is_player(name) => {
                if self.trig.player_is_you {
                    self.took_player_for_you = true;
                    Some(PlayerRef::You)
                } else {
                    Some(PlayerRef::TriggeringPlayer)
                }
            }
            // "Its controller": whoever controlled the event's object last (CR 608.2h);
            // of this permanent, the ability's controller (CR 603.3a).
            name if triggered
                && name
                    .strip_suffix("Controller")
                    .is_some_and(|base| self.trig.named(base).is_some()) =>
            {
                match self.trig.named(name.trim_end_matches("Controller")) {
                    Some(Named::This) => Some(PlayerRef::You),
                    _ if self.trig.it_is_this => {
                        self.took_it_for_this = true;
                        Some(PlayerRef::You)
                    }
                    _ => Some(PlayerRef::TriggeringController),
                }
            }
            _ => None,
        }
    }

    /// Earlier independent slots don't matter when the immediate
    /// target is certainly a player (Forge getParentTargetingPlayer).
    pub(super) fn parent_player(&mut self, chain: &Chain) -> Option<PlayerRef> {
        if let Some(i) = chain.parent_slot()
            && matches!(
                chain.targets[i as usize],
                TargetFilter::Player | TargetFilter::Opponent
            )
        {
            Some(PlayerRef::Target(i))
        } else {
            self.block("defined:player ParentTarget without one earlier player target");
            None
        }
    }

    /// A target that must be a player, or the defined player set.
    pub(super) fn player_subject(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<PlayerRef> {
        let who = match self.target(rd, chain, false) {
            Some(i) => PlayerRef::Target(i),
            None => self.player(rd, chain, triggered)?,
        };
        if let PlayerRef::Target(i) = who
            && !matches!(
                chain.targets.get(i as usize),
                Some(TargetFilter::Player | TargetFilter::Opponent)
            )
        {
            self.block("target:expected a player");
            return None;
        }
        Some(who)
    }

    pub(super) fn player(
        &mut self,
        rd: &Rd<'a>,
        chain: &Chain,
        triggered: bool,
    ) -> Option<PlayerRef> {
        match rd.get("Defined") {
            None => Some(PlayerRef::You),
            // CR 102.3. Every other player in the supported free-for-all
            // games is an opponent of the effect's controller.
            Some("Player.Opponent" | "Opponent" | "Player.Other") => Some(PlayerRef::EachOpponent),
            Some("Player") => Some(PlayerRef::Each),
            Some(name)
                if matches!(rd.rec.head(), Some((_, "Draw")))
                    && rd.rec.get("Upto").is_none()
                    && let Some(power) = name
                        .strip_prefix("Player.controlsCreature.powerGE")
                        .and_then(|s| s.strip_suffix("_GE1"))
                    && let Ok(minimum) = power.parse::<i32>() =>
            {
                Some(PlayerRef::ControllersWithMinimumPower(minimum))
            }
            Some("ParentTarget") if rd.rec.get("ValidTgts").is_none() => self.parent_player(chain),
            Some("Targeted") => match chain.targets.len() {
                0 => {
                    self.block("defined:Targeted-without-target");
                    None
                }
                n => {
                    chain.refers_to_targets.set(true);
                    Some(PlayerRef::Target(n as u8 - 1))
                }
            },
            Some(name) => self.one_player(name, chain, triggered, "defined:player "),
        }
    }

    /// [`Tx::named_player`], or a blocker `<what> <name>`.
    pub(super) fn one_player(
        &mut self,
        name: &str,
        chain: &Chain,
        triggered: bool,
        what: &str,
    ) -> Option<PlayerRef> {
        let before = self.blockers.len();
        let p = self.named_player(name, chain, triggered);
        if p.is_none() && self.blockers.len() == before {
            self.block(format!("{what}{name}"));
        }
        p
    }

    /// D-115: in the body of a `RepeatEach` over players, the player of the repetition (who
    /// is every one of them at once, `Tx::each`).
    pub(super) fn each_player(&self, name: &str) -> Option<PlayerRef> {
        self.each
            .filter(|_| matches!(name, "Remembered" | "Player.IsRemembered"))
    }

    /// `Defined$` of an effect done to objects and players alike (damage). Forge's default
    /// is the card itself.
    pub(super) fn recipient(
        &mut self,
        rd: &Rd<'a>,
        chain: &Chain,
        triggered: bool,
    ) -> Option<TargetRef> {
        match rd.rec.get("Defined") {
            Some(name) if self.each_player(name).is_some() => {
                rd.get("Defined");
                self.each_player(name).map(TargetRef::Players)
            }
            Some(
                "You" | "Opponent" | "Player.Opponent" | "Player" | "TargetedController"
                | "TargetedOwner",
            ) => self.player(rd, chain, triggered).map(TargetRef::Players),
            Some("ParentTargetedController") if rd.rec.get("ValidTgts").is_none() => {
                rd.get("Defined");
                let i = self.parent_permanent(chain)?;
                Some(TargetRef::Players(PlayerRef::ControllerOf(i)))
            }
            Some("ParentTarget")
                if rd.rec.get("ValidTgts").is_none()
                    && matches!(
                        chain.targets.as_slice(),
                        [TargetFilter::Player | TargetFilter::Opponent]
                    ) =>
            {
                rd.get("Defined");
                self.parent_player(chain).map(TargetRef::Players)
            }
            // A player the event names.
            Some(name)
                if triggered
                    && (self.trig.is_player(name)
                        || name
                            .strip_suffix("Controller")
                            .is_some_and(|base| self.trig.named(base).is_some())) =>
            {
                self.player(rd, chain, triggered).map(TargetRef::Players)
            }
            Some("Targeted") => match chain.targets.len() {
                0 => {
                    rd.get("Defined");
                    self.block("defined:Targeted-without-target");
                    None
                }
                _ if chain.target_moved.is_some() => {
                    rd.get("Defined");
                    self.moved_target(chain).map(TargetRef::Object)
                }
                n => {
                    rd.get("Defined");
                    chain.refers_to_targets.set(true);
                    Some(TargetRef::Target(n as u8 - 1))
                }
            },
            _ => self.object(rd, chain, triggered).map(TargetRef::Object),
        }
    }

    /// `Defined$ Targeted` after a link moved the target: Forge follows the card. That is
    /// the card the link put into a public zone, which the rest of the effect can find
    /// (CR 400.7j) — "return target creature card to the battlefield; put a +1/+1 counter
    /// on it".
    pub(super) fn moved_target(&mut self, chain: &Chain) -> Option<ObjRef> {
        match chain.target_moved {
            Some((_, "Battlefield" | "Graveyard" | "Exile"))
                if chain.noted_at.is_none() && chain.targets.len() == 1 =>
            {
                chain.note_moved_target.set(true);
                Some(ObjRef::Noted)
            }
            _ => {
                self.block("defined:Targeted after it moved");
                None
            }
        }
    }

    /// D-556. AbilityUtils.getDefinedCards collects only the card
    /// choices. A player target never adds a candidate.
    pub(super) fn filtered_target(
        &mut self,
        chain: &Chain,
        filter: &str,
    ) -> Option<(u8, Condition)> {
        // CR 608.2b. A single optional slot still refers to at
        // most one object. An omitted target has no characteristics.
        let optional = chain.targets.len() == 1
            && matches!(
                chain.groups.as_slice(),
                [TargetGroup {
                    first: 0,
                    count: 1,
                    min: 0,
                    one_graveyard: false,
                    division: None,
                    variable: None,
                    pair: None
                }]
            );
        if (!chain.groups.is_empty() && !optional) || chain.target_moved.is_some() {
            return None;
        }
        let mut slot = None;
        for (i, target) in chain.targets.iter().enumerate() {
            match target {
                TargetFilter::Opponent | TargetFilter::Player => {}
                TargetFilter::Creature | TargetFilter::Permanent(_) if slot.is_none() => {
                    slot = Some(u8::try_from(i).ok()?);
                }
                _ => return None,
            }
        }
        let slot = slot?;
        if filter == "nonVehicle" {
            // D-1332. A subtype test on the current target, not
            // an announcement restriction on the original artifact.
            return Some((
                slot,
                Condition::Is {
                    what: ObjRef::Target(slot),
                    matches: vec![Selector {
                        subtypes: vec!["Vehicle".into()],
                        ..Default::default()
                    }],
                    negated: true,
                },
            ));
        }
        let negated = filter.starts_with('!');
        let types = filter.strip_prefix('!').unwrap_or(filter);
        if negated && types.contains('+') || !types.split('+').all(|word| card_type(word).is_some())
        {
            return None;
        }
        let matches = self.card_alts(&format!("Card.{types}"), false)?;
        Some((
            slot,
            Condition::Is {
                what: ObjRef::Target(slot),
                matches,
                negated,
            },
        ))
    }

    // D-1029. Require a single distinct creature target. A second
    // instruction can use that same object without targeting it again.
    pub(super) fn target_and_source(&mut self, chain: &Chain) -> Option<ObjRef> {
        if !self.in_trigger
            || !self.permanent()
            || self.in_delayed
            || self.in_effect
            || chain.target_moved.is_some()
            || !chain.groups.is_empty()
            || !matches!(chain.targets.as_slice(),[TargetFilter::Permanent(s)]
                if !s.is_empty() && s.iter().all(|a| a.types==[CardType::Creature] && a.other))
        {
            self.block("defined:expected the source and one other creature target");
            return None;
        }
        chain.refers_to_targets.set(true);
        Some(ObjRef::Target(0))
    }

    /// D-257. A follow-up on one group of permanent targets. Reuse
    /// the slots without announcing targets or testing legality again.
    /// Call only for an instruction supported by the D-113 expansion.
    pub(super) fn group_or_object(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<ObjRef> {
        if rd.rec.get("Defined") == Some("Targeted")
            && rd.rec.get("ValidTgts").is_none()
            && chain.target_moved.is_none()
            && let [g] = chain.groups.as_slice()
            && g.first == 0
            && g.count > 1
            && usize::from(g.count) == chain.targets.len()
            && g.variable.is_none()
            && chain
                .targets
                .iter()
                .all(|f| matches!(f, TargetFilter::Creature | TargetFilter::Permanent(_)))
        {
            rd.get("Defined");
            chain.referenced_group = Some(chain.targets.len());
            chain.fresh_group = Some((0, g.count));
            return Some(ObjRef::Target(0));
        }
        self.object(rd, chain, triggered)
    }

    pub(super) fn object(&mut self, rd: &Rd<'a>, chain: &Chain, triggered: bool) -> Option<ObjRef> {
        self.object_at(rd, "Defined", chain, triggered)
    }

    /// One battlefield object, optionally targeted. Never use a player,
    /// a spell, a card in another zone or an ambiguous earlier target.
    pub(super) fn permanent_ref(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<ObjRef> {
        if rd.rec.get("ValidTgts").is_some() {
            let slot = self.target(rd, chain, false)?;
            if matches!(
                chain.targets[slot as usize],
                TargetFilter::Permanent(_) | TargetFilter::Creature
            ) {
                return Some(ObjRef::Target(slot));
            }
        } else {
            match self.object(rd, chain, triggered)? {
                ObjRef::This
                    if self.permanent()
                        && !self.in_spell
                        && !self.in_effect
                        && self.from_zone == ActivationZone::Battlefield =>
                {
                    return Some(ObjRef::This);
                }
                ObjRef::Target(_) => return self.parent_permanent(chain).map(ObjRef::Target),
                r @ (ObjRef::Host | ObjRef::Triggering) => return Some(r),
                _ => {}
            }
        }
        self.block("effect:expected a permanent");
        None
    }

    /// D-133. A single earlier permanent target, still in its original zone.
    /// Forge's ParentTarget means the nearest ancestor that targets. Never guess
    /// when there are several previous targets or a zone change to follow.
    pub(super) fn parent_permanent(&mut self, chain: &Chain) -> Option<u8> {
        if chain.target_moved.is_none()
            && matches!(
                chain.targets.as_slice(),
                [TargetFilter::Creature | TargetFilter::Permanent(_)]
            )
        {
            Some(0)
        } else {
            self.block("defined:ParentTarget needs one previous permanent target");
            None
        }
    }

    /// D-1101, D-1874. The nearest targeted ancestor supplies the
    /// first permanent. A single mandatory second target must be distinct.
    /// A player and a permanent can never be the same target.
    pub(super) fn distinct_parent_recipient(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        parent: Option<ObjRef>,
    ) -> Option<u8> {
        if rd.get("TargetUnique") != Some("True")
            || parent != Some(ObjRef::Target(0))
            || !chain.groups.is_empty()
            || rd.get("TargetMin").unwrap_or("1") != "1"
            || rd.get("TargetMax").unwrap_or("1") != "1"
            || rd.rec.get("SubAbility").is_some()
        {
            self.block("param:target.TargetUnique");
            return None;
        }
        let slot = self.target_slots_of(rd.get("ValidTgts")?, 1, 1, chain, false, false)?;
        match chain.targets.get(usize::from(slot))? {
            TargetFilter::Player | TargetFilter::Opponent => return Some(slot),
            TargetFilter::Creature | TargetFilter::Permanent(_) => {}
            _ => {
                self.block("param:target.TargetUnique");
                return None;
            }
        }
        chain.groups.push(TargetGroup {
            first: 0,
            count: 2,
            min: 2,
            one_graveyard: false,
            variable: None,
            division: None,
            pair: None,
        });
        Some(slot)
    }

    /// CR 701.12, 701.14 (2026-11-06). A pair of targets in one group,
    /// or a defined permanent and this link's own target.
    pub(super) fn permanent_pair(
        &mut self,
        api: &str,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        // D-2805. The event controller makes the decision. The
        // trigger still belongs to its normal controller.
        if api == "ExchangeControl"
            && triggered
            && self.trig.entered
            && self.trig.it.contains(&"TriggeredCard")
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && chain.effects.is_empty()
            && chain.targets.is_empty()
            && super::require_fields(
                rd.rec,
                &[
                    ("DB", "ExchangeControl"),
                    ("Defined", "TriggeredCard"),
                    ("ValidTgts", "Permanent"),
                    ("TargetingPlayer", "TriggeredCardController"),
                    ("TargetsWithDefinedController", "NonTriggeredCardController"),
                    ("TargetsWithSharedCardType", "TriggeredCard"),
                ],
            )
            .is_some()
        {
            for key in [
                "Defined",
                "ValidTgts",
                "TargetingPlayer",
                "TargetsWithDefinedController",
                "TargetsWithSharedCardType",
            ] {
                rd.get(key);
            }
            self.append_targets(chain, TargetFilter::EntrantsSharedTypeExchange, 1, 1)?;
            return Some(Effect::ExchangeControl {
                first: ObjRef::Triggering,
                second: ObjRef::Target(0),
            });
        }
        if rd.rec.get("ValidTgts").is_none() {
            self.block(format!("{api}:without targets"));
            return None;
        }
        let defined = match rd.rec.get("Defined") {
            None => None,
            Some("ParentTarget") => {
                rd.get("Defined");
                Some(ObjRef::Target(self.parent_permanent(chain)?))
            }
            Some("Self") if self.in_spell || self.from_zone != ActivationZone::Battlefield => {
                self.block(format!("{api}:Self outside the battlefield"));
                return None;
            }
            Some(_) => match self.object(rd, chain, triggered)? {
                r @ (ObjRef::This | ObjRef::Triggering | ObjRef::Host) => Some(r),
                _ => {
                    self.block(format!("{api}:ambiguous permanent"));
                    return None;
                }
            },
        };
        // D-1101. “Another target” is distinct from the parent
        // even when only the first of the two must be yours.
        let slot = if api == "Fight" && rd.rec.get("TargetUnique").is_some() {
            let slot = self.distinct_parent_recipient(rd, chain, defined)?;
            if !chain.targets.iter().all(TargetFilter::requires_creature) {
                self.block("Fight:expected two distinct creature targets");
                return None;
            }
            slot
        } else {
            self.target_slots(rd, chain, false)?
        };
        if !matches!(
            chain.targets[slot as usize],
            TargetFilter::Creature | TargetFilter::Permanent(_)
        ) {
            self.block(format!("{api}:nonpermanent target"));
            return None;
        }
        let (first, second) = match (defined, chain.targets.len() - slot as usize) {
            (Some(r), 1) => (r, ObjRef::Target(slot)),
            (None, 2) if chain.groups.last().is_some_and(|g| g.min == 2) => {
                // Keep the group for the distinctness check (CR 115.3), but
                // don't repeat this instruction once for each member.
                chain.fresh_group = None;
                (ObjRef::Target(slot), ObjRef::Target(slot + 1))
            }
            _ => {
                self.block(if api == "Fight" {
                    "Fight:needs two creatures"
                } else {
                    "ExchangeControl:needs two permanents"
                });
                return None;
            }
        };
        let e = if api == "Fight" {
            Effect::Fight { first, second }
        } else {
            Effect::ExchangeControl { first, second }
        };
        match rd.get("Optional") {
            None => Some(e),
            Some("True") => Some(Effect::May(Box::new(e))),
            Some(_) => {
                self.block(format!("param:{api}.Optional"));
                None
            }
        }
    }

    /// A target and nothing to pump. The sub-ability uses that
    /// permanent, e.g. for attachment, damage, or counters.
    pub(super) fn carries_target(&self, rec: &Record) -> bool {
        let pumps = [
            "NumAtt",
            "NumDef",
            "KW",
            "Defined",
            "Duration",
            "UntilYourNextTurn",
            "UntilHostLeavesPlay",
            "ConditionPresent",
            "ConditionCheckSVar",
            "UnlessCost",
        ];
        rec.get("ValidTgts").is_some()
            && pumps.iter().all(|k| rec.get(k).is_none())
            && rec.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && match r.head() {
                            Some(("DB", "EachDamage")) => {
                                matches!(r.get("Defined"), Some("Targeted" | "ParentTarget"))
                                    && r.get("ValidTgts").is_none()
                                    && r.get("DefinedDamagers")
                                        .is_some_and(|s| s.starts_with("Valid "))
                                    && rec.get("TargetMin").is_none()
                                    && rec.get("TargetMax").is_none()
                            }
                            Some(("DB", "Airbend")) => {
                                r.get("Defined") == Some("Valid Creature.NotDefinedTargeted")
                            }
                            Some(("DB", "GenericChoice")) => {
                                r.get("Defined") == Some("You")
                                    && rec.get("ValidTgts") == Some("Creature")
                                    && r.get("Choices").is_some_and(|s| {
                                        self.shared_pump_options(
                                            &s.split(',').map(str::trim).collect::<Vec<_>>(),
                                        )
                                    })
                            }
                            Some(("DB", "Branch")) => {
                                Self::target_only_pump(rec, "DB")
                                    && r.get("BranchConditionSVar")
                                        .and_then(|var| self.face.svars.get(var))
                                        .is_some_and(|s| {
                                            s.starts_with("Targeted$CardCounters.")
                                                || s == "Targeted$Valid Card.equipped"
                                        })
                                    && r.get("TrueSubAbility").is_some()
                                    && r.get("FalseSubAbility").is_some()
                            }
                            Some(("DB", "Attach")) => r.get("Object") == Some("ParentTarget"),
                            Some(("DB", "CopyPermanent")) => {
                                Self::target_only_pump(rec, "SP")
                                    && r.get("Controller") == Some("ParentTarget")
                            }
                            Some(("DB", "Clone")) => r.get("CloneTarget") == Some("ParentTarget"),
                            // D-935. A single target can be carried
                            // through several conditional counter changes.
                            Some(("DB", "PutCounter")) if r.get("Defined") == Some("Targeted") => {
                                rec.get("TargetMin").is_none_or(|n| n == "1")
                                    && rec.get("TargetMax").is_none_or(|n| n == "1")
                                    && r.get("ValidTgts").is_none()
                            }
                            Some(("DB", "Fight" | "ExchangeControl" | "PutCounter")) => {
                                r.get("Defined") == Some("ParentTarget")
                            }
                            Some(("DB", "MoveCounter")) => r.get("Source") == Some("ParentTarget"),
                            Some(("DB", "PutCounterAll")) => {
                                r.get("ValidCards") == Some("Creature.targetedBy")
                                    && r.get("CounterType2").is_some()
                            }
                            Some(("DB", "DealDamage" | "DamageAll")) => {
                                r.get("DamageSource") == Some("ParentTarget")
                            }
                            _ => false,
                        }
                })
            })
    }

    /// [`Tx::object`] of the key `key` (`Defined$`, or Attach's `Object$`).
    pub(super) fn object_at(
        &mut self,
        rd: &Rd<'a>,
        key: &'a str,
        chain: &Chain,
        triggered: bool,
    ) -> Option<ObjRef> {
        match rd.get(key) {
            // Inside what an effect object carries, "itself" is that effect, not the card
            // that made it (D-106).
            None | Some("Self") if self.in_effect => {
                self.block("defined:Self in an effect");
                None
            }
            // CR 400.7. A cast trigger's spell is not the later
            // permanent. Effects following that change need explicit support.
            None | Some("Self") if triggered && self.trig.cast_this => {
                self.block("defined:permanent from this spell's cast trigger");
                None
            }
            None | Some("Self") => Some(ObjRef::This),
            // CR 301.5f, 303.4m (2026-11-06): the permanent this Aura or
            // Equipment is attached to. A granted ability has a different source.
            // D-390. "That creature" at this player's upkeep
            // refers to the original host even if the Aura moves.
            Some("Enchanted") if triggered && self.trig.named("Enchanted").is_some() => {
                Some(ObjRef::Triggering)
            }
            Some(d @ ("Enchanted" | "Equipped" | "AttachedBy Self"))
                if !self.in_spell
                    && !self.in_effect
                    && self.granting == 0
                    && self.from_zone == ActivationZone::Battlefield
                    && ((self.enchant.is_some() && d != "Equipped")
                        || (self.equipment && d != "Enchanted")) =>
            {
                Some(ObjRef::Host)
            }
            // Forge's plain form follows the card to wherever it is now and the "LKICopy"
            // form is the snapshot from the event; for the effects that use this reference
            // (counters and pumps on a permanent) both act only if it is still the
            // permanent that triggered the ability, which is what `Triggering` means.
            Some(name) if triggered && self.trig.named(name).is_some() => {
                match self.trig.named(name) {
                    Some(Named::This) => Some(ObjRef::This),
                    _ => Some(ObjRef::Triggering),
                }
            }
            // D-212. Forge's getParentTargetingCard walks back
            // from this link, excluding any targets of its own.
            Some("ParentTarget") if rd.rec.get("ValidTgts").is_none() => {
                if chain.target_moved.is_some() {
                    return self.moved_target(chain);
                }
                if let Some(i) = chain.parent_slot()
                    && matches!(
                        chain.targets[i as usize],
                        TargetFilter::Creature | TargetFilter::Permanent(_)
                    )
                {
                    return Some(ObjRef::Target(i));
                }
                self.block("defined:ParentTarget needs an earlier permanent");
                None
            }
            Some(_) if key == "Defined" && rd.filtered_target.is_some() => {
                rd.filtered_target.map(ObjRef::Target)
            }
            // D-1068. TargetedCard covers all cards targeted
            // anywhere in this chain. A final link, one preceding
            // permanent target and no groups give a single answer.
            Some("TargetedCard")
                if key == "Defined"
                    && matches!(rd.rec.head(), Some(("DB", "Pump" | "PutCounter")))
                    && rd.rec.get("ValidTgts").is_none()
                    && rd.rec.get("SubAbility").is_none()
                    && chain.target_moved.is_none()
                    && chain.groups.is_empty()
                    && matches!(
                        chain.targets.as_slice(),
                        [TargetFilter::Creature | TargetFilter::Permanent(_)]
                    ) =>
            {
                chain.refers_to_targets.set(true);
                Some(ObjRef::Target(0))
            }
            Some("Targeted") if chain.target_moved.is_some() => self.moved_target(chain),
            Some("Targeted") if !chain.targets.is_empty() => {
                chain.refers_to_targets.set(true);
                Some(ObjRef::Target(chain.targets.len() as u8 - 1))
            }
            // "Those cards", "that card", "it" (D-069): once the chain has noted some.
            Some(name) if self.memory && !self.in_effect && self.is_remembered(name) => {
                match chain.noted_at {
                    Some(_) => Some(ObjRef::Noted),
                    None => {
                        self.block("remember:read before anything is remembered");
                        None
                    }
                }
            }
            Some(other) => {
                self.block(format!("defined:card {other}"));
                None
            }
        }
    }
}

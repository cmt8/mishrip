//! Translate one effect record. The caller owns the chain and follows
//! sub-abilities after the record's fields have been checked.

mod cards;
mod choices;
mod combat;
mod counters;
mod damage_and_life;
mod draw_and_mill;
mod grants;
mod lasting;
mod linked;
mod mana_production;
mod permanents;
mod players_and_turns;
mod stack;
mod tap_and_status;
mod tokens_and_copies;

use super::{
    Chain, Given, Named, REMEMBER, Rd, Record, TEXT_ONLY, Tx, another_player_chooses, cost_tokens,
    draw_price, may_draw_then, noted_moved, noted_zone, player_counter_kind, require_fields, shape,
    spell_blight_x, spell_waterbend_x, targeted_player_chooses,
};
use card_model::{
    AbilityDef, ActivationZone, AltCost, AltKind, Amount, Calc, CardDest, CardType, CardZone,
    ChoiceOf, Condition, CopyWhat, Cost, CounterKind, DamageBy, Division, DivisionKind, Effect,
    HandShown, ManaCost, Measure, ObjRef, Picker, PlayerRef, PlayerRule, Replaces, Selector,
    TargetFilter, TargetRef, Who,
};

use core::ops::ControlFlow::{Break, Continue};

/// The origin and position of this instruction within a chain.
struct Link<'a> {
    kind: &'a str,
    triggered: bool,
    root: bool,
}

impl<'a> Tx<'a> {
    /// D-1886. Both kicker branches have the same two targets.
    /// Keep the parent's live power bound to its own damage source.
    fn kicked_power(&mut self, key: &str, slot: u8) -> Option<(Amount, Amount)> {
        if !self.in_spell
            || self.in_trigger
            || self.permanent()
            || !self.has_kicker()
            || self.has_multikicker()
        {
            return None;
        }
        let (yes, no) = self
            .svar(key)?
            .strip_prefix("Count$Kicked.")?
            .split_once('.')?;
        let mut branch = |name: &str| {
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphabetic()) {
                return None;
            }
            let power = Amount::OfTarget {
                slot,
                what: card_model::Measure::Power,
            };
            match self.svar(name)? {
                "ParentTargeted$CardPower" => Some(power),
                "ParentTargeted$CardPower/Twice" | "ParentTargeted$CardPower/Times.2" => {
                    Some(Amount::Calc(Box::new(power), card_model::Calc::Times(2)))
                }
                _ => None,
            }
        };
        Some((branch(yes)?, branch(no)?))
    }

    fn face_down_values(&mut self, rd: &Rd<'a>) -> Option<card_model::FaceDown> {
        match (
            rd.get("FaceDownSetType"),
            rd.get("FaceDownPower"),
            rd.get("FaceDownToughness"),
        ) {
            (Some("Artifact & Creature & Cyberman"), Some("2"), Some("2")) => {
                Some(card_model::FaceDown::Cyberman)
            }
            (None, None, None) => Some(card_model::FaceDown::Turned),
            _ => {
                self.block("unsupported face-down characteristics");
                None
            }
        }
    }

    /// One effect record (not following its sub-ability). `None` = blocked.
    pub(super) fn effect(
        &mut self,
        rec: &'a Record,
        chain: &mut Chain,
        triggered: bool,
        kind: &str,
        priced_mode: bool,
        payment_follow_up: bool,
    ) -> Option<Effect> {
        let Some((found, api)) = rec.head() else {
            self.block("record:no-api");
            return None;
        };
        // A trigger or sub-ability written as `AB$` with a cost is "you may pay …; if you
        // do, …" in Forge: not the same as a plain effect.
        if found != kind {
            self.block(format!("record:{found}$ where {kind}$ expected"));
            return None;
        }
        let mut rd = Rd::new(rec, api);
        if self.in_spell
            && !triggered
            && !priced_mode
            && kind == "SP"
            && rec.get("Announce") == Some("Exiled")
        {
            let Some(discount) = self.exile_discount(&rd) else {
                self.block("spell:incomplete exile discount");
                return None;
            };
            self.additional.push(discount);
        }
        // D-820. This flag hides the separate activated text
        // already displayed by the max speed ability.
        if self.granting > 0
            && rec.get("Secondary") == Some("True")
            && rec
                .get("PrecostDesc")
                .is_some_and(|s| s.starts_with("Max speed"))
        {
            rd.get("Secondary");
        }
        rd.get("SubAbility");
        rd.get("Cost");
        // D-959. Read only the second spell line checked by cleave().
        if self.in_spell
            && kind == "SP"
            && rec.get("PrecostDesc") == Some("Cleave")
            && self.face.abilities.get(1) == Some(rec)
        {
            rd.get("NonBasicSpell");
        }
        if priced_mode {
            // Read only at the head of a mode whose price or weight
            // has been checked by its parent Charm (CR 700.2i).
            if rec.get("Pawprint").is_some() {
                rd.get("Pawprint");
            } else {
                rd.get("ModeCost");
            }
        }
        chain.fresh_group = None;
        // "… unless [a player] pays [cost]" (docs/forge/effects.md §0.3).
        // D-1780. Only the chain reader that consumes the payment branch
        // can accept this field. Ordinary continuations always run.
        if payment_follow_up {
            rd.get("UnlessResolveSubs");
        }
        let unless = (
            rd.get("UnlessCost"),
            rd.get("UnlessPayer"),
            rd.get("UnlessSwitched").is_some(),
        );
        let targets_before = chain.targets.len();
        // "If …" on this link alone (docs/forge/script-format.md §2.6): a failed condition
        // skips only this link.
        self.pending_is = None;
        // D-1058. The first-end-step test is encoded by the
        // phase boundary. Validate its exact expression there.
        let mut condition = if api == "AddPhase" && rec.get("ExtraPhase") == Some("End of Turn") {
            None
        } else {
            self.link_condition(&rd, chain)?
        };
        // D-556. Defined$ Targeted.<filter> filters the existing
        // card targets at this link. It does not constrain selection.
        if kind == "DB"
            && matches!(api, "PutCounter" | "Pump" | "Animate")
            && let Some(filter) = rec
                .get("Defined")
                .and_then(|name| name.strip_prefix("Targeted."))
        {
            if condition.is_some() || rec.get("ValidTgts").is_some() || unless.0.is_some() {
                self.block("defined:filtered target with other conditions or new targets");
                return None;
            }
            let Some((slot, test)) = self.filtered_target(chain, filter) else {
                self.block("defined:filtered target needs one permanent and a type test");
                return None;
            };
            rd.filtered_target = Some(slot);
            chain.referenced_group = Some(targets_before);
            // A mixed player/creature choice also uses this spelling
            // for an unconditional "it gains" referring back to the
            // creature. A counter changing its type cannot stop that grant.
            let same_creature = api == "Pump"
                && filter == "Creature"
                && targets_before > 1
                && chain.targets[slot as usize] == TargetFilter::Creature
                && matches!(chain.effects.last(), Some(Effect::PutCounters {what: ObjRef::Target(i), ..}) if *i == slot)
                && self.oracle_says(". it gains ");
            if !same_creature {
                condition = Some(test);
            }
        }
        // CR 608.2h (2026-11-06). A previously bound count used
        // again by name is the same X, even after a player choice.
        if let Some(Condition::LibraryAtMost(limit)) = &mut condition
            && let Some((key, value)) = &chain.x
            && rd
                .rec
                .get("ConditionSVarCompare")
                .and_then(|c| c.strip_prefix("LE"))
                == Some(key.as_str())
            && limit == value
        {
            *limit = Amount::X;
        }
        let turn = self.link_turn(&rd)?;
        if turn.is_some() && unless.0.is_some() {
            self.block("condition:turn and unless");
            return None;
        }
        // (A target an earlier link moved is no longer the object targeted, CR 400.7.)
        let moved_before = chain.target_moved.is_some();
        // The first link is the one whose targets `RememberTargets$` remembers.
        let root = chain.effects.is_empty() && targets_before == 0;
        // D-1016. As on loyalty abilities, Ultimate is achievement
        // metadata (script-format.md). Chapters are ordinary triggers.
        if root && triggered && kind == "DB" && rec.get("Ultimate") == Some("True") {
            rd.get("Ultimate");
        }
        if root
            && !triggered
            && self.in_spell
            && kind == "SP"
            && api == "ChangeZone"
            && spell_waterbend_x(self.face)
        {
            rd.get("Announce");
        }
        if root
            && !triggered
            && self.in_spell
            && kind == "SP"
            && api == "DamageAll"
            && spell_blight_x(self.face)
        {
            rd.get("Announce");
            self.svar(rd.get("XMax")?)?;
        }
        // Read on the root record by ability(). An AB used as a
        // trigger's payment cannot inherit an activation restriction.
        if root && !triggered && (kind == "AB" || (kind == "SP" && self.in_spell)) {
            for key in [
                "PlayerTurn",
                "OpponentTurn",
                "ActivationPhases",
                "ActivationFirstCombat",
            ] {
                rd.get(key);
            }
        }
        if rec.head().map(|h| h.0) == Some("AB") {
            if root && !triggered && kind == "AB" {
                // Parsed in ability() with the activation limits.
                rd.get("Boast");
                rd.get("Exhaust");
                rd.get("AlternateCost");
                rd.get("ManaRestriction");
                rd.get("XColor");
                rd.get("Activator");
                if rec.get("Cost") == Some("Waterbend<X>")
                    || self.has_x_cost
                        && rec.get("XMin") == Some("1")
                        && rec
                            .get("Cost")
                            .is_some_and(|c| !cost_tokens(c).contains(&"XMin1"))
                {
                    rd.get("XMin");
                }
            }
            // The game-type guard is checked together with the commander
            // identity price in activation_cost. Never absorb it on a trigger.
            if !triggered
                && !self.in_effect
                && rd
                    .rec
                    .get("Cost")
                    .is_some_and(|t| cost_tokens(t).contains(&"PayLife<X>"))
                && self
                    .face
                    .svars
                    .get("X")
                    .is_some_and(|v| v == "Count$ColorsColorIdentity")
                && rd.rec.get("ActivationGameTypes")
                    == Some("Commander,Brawl,TinyLeaders,Oathbreaker")
            {
                rd.get("ActivationGameTypes");
            }
            // Read by `ability`: when and whether the ability can be activated.
            for k in [
                "IsPresent",
                "PresentCompare",
                "PresentZone",
                // "Activate only if [a count] …" (CR 602.5b; D-113).
                "CheckSVar",
                "SVarCompare",
                "SorcerySpeed",
                // "Activate only if" by an ability word (D-110).
                "Activation",
                "ActivationZone",
                // Read by `ability`: "this ability costs {1} less to activate …".
                "ReduceCost",
                // Read by `ability`: "activate only once each turn" (D-119).
                "ActivationLimit",
                "GameActivationLimit",
                // Read by `ability`: a loyalty ability (CR 606.2).
                "Planeswalker",
                "Ultimate",
            ] {
                rd.get(k);
            }
        }
        let copy_next = triggered
            && api == "ChangeZone"
            && rec.get("Destination") == Some("Exile")
            && rec.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && matches!(r.get("Defined"), Some("Remembered" | "RememberedCard"))
                        && r.get("CopyCard") == Some("True")
                })
            });
        if copy_next && rec.get("RememberChanged") != Some("True") {
            self.block("ChangeZone:copy needs the exiled card");
            return None;
        }
        // D-1766. ThisTargetedPlayer is local to the current
        // instruction, even in a spell with several modes.
        // D-2499. The count must describe exactly the affected
        // player's sacrifice group. Never bind a different target.
        let nonlands = api == "Sacrifice"
            && triggered
            && self.in_trigger
            && !self.in_delayed
            && !self.in_effect
            && self.granting == 0
            && chain.targets.is_empty()
            && rec
                .get("Amount")
                .and_then(|name| self.face.svars.get(name))
                .is_some_and(|v| v == "Count$Valid Permanent.nonLand+TargetedPlayerCtrl/HalfDown");
        let sacrifice_filter = if nonlands {
            "Permanent.nonLand"
        } else {
            "Creature"
        };
        let fraction = match api {
            "Sacrifice" => Some(("Amount", "Valid Creature.YouCtrl")),
            "Discard" => Some(("NumCards", "CardsInHand")),
            "LoseLife" => Some(("LifeAmount", "LifeTotal")),
            _ => None,
        }
        .and_then(|(key, metric)| {
            let (what, rounding) = rec
                .get(key)?
                .strip_prefix("ThisTargetedPlayer$")?
                .split_once('/')?;
            (what == metric && matches!(rounding, "HalfUp" | "HalfDown")).then_some((key, rounding))
        })
        .or_else(|| nonlands.then_some(("Amount", "HalfDown")));
        let link = Link {
            kind,
            triggered,
            root,
        };
        // Keep the guards in script order and propagate failure once after
        // this match. A separate `?` on every handler keeps hundreds of
        // Effect temporaries in each recursive frame in debug builds.
        let out = match api {
            _ if let Some((key, rounding)) = fraction
                && matches!(rec.get("ValidTgts"), Some("Player" | "Opponent"))
                && rec.get("TargetMin").unwrap_or("1") == "1"
                && rec.get("TargetMax").unwrap_or("1") == "1"
                && rec.get("Defined").is_none() =>
            {
                rd.get(key);
                let who = PlayerRef::Target(self.target_slots(&rd, chain, false)?);
                let half = |a| {
                    Amount::Calc(
                        Box::new(a),
                        if rounding == "HalfUp" {
                            Calc::HalfUp
                        } else {
                            Calc::HalfDown
                        },
                    )
                };
                Some(match api {
                    "Sacrifice"
                        if rd.get("Mode") == Some("TgtChoose")
                            && rd.get("SacValid") == Some(sacrifice_filter) =>
                    {
                        if nonlands {
                            self.svar(rec.get(key)?)?;
                        }
                        let what = self.selector(sacrifice_filter)?;
                        let n = Amount::Count(Selector {
                            controller: Who::You,
                            ..what.clone()
                        });
                        Effect::Sacrifice {
                            who,
                            what,
                            amount: half(Amount::PerPlayer(Box::new(n))),
                        }
                    }
                    "Discard" if rd.get("Mode") == Some("TgtChoose") => Effect::Discard {
                        who,
                        amount: half(Amount::HandOf(who)),
                        cards: Vec::new(),
                        by: Picker::Owner,
                        shown: HandShown::No,
                        unless: Vec::new(),
                    },
                    "LoseLife" => Effect::LoseLife {
                        who,
                        amount: half(Amount::LifeOf(who)),
                    },
                    _ => {
                        self.block("expr:targeted fraction needs the affected player's own choice");
                        return None;
                    }
                })
            }
            "Fight" | "ExchangeControl" => self.permanent_pair(api, &rd, chain, triggered),
            "DealDamage" => self.deal_damage(&rd, chain, triggered),
            // DrawEffect uses Defined first. Both players draw the same number
            // (CR 121.2c: the shared batch is performed in APNAP order).
            "Draw" if rd.rec.get("Defined") == Some("TargetedAndYou") => {
                self.draw_together(&rd, chain)
            }
            "Shuffle" => self.shuffle_link(&rd, chain, link),
            "DayTime" => self.change_day_night(&rd),
            "Venture" => self.venture_link(&rd),
            "TakeInitiative" => self.take_initiative(&rd),
            "RingTemptsYou" => Some(Effect::RingTempts),
            "BecomeMonarch" => self.become_monarch(&rd, chain, triggered),
            // D-113, D-436. Count once, then each draws in APNAP order.
            // The whole instruction is subject to its link's condition.
            "Draw" if rd.rec.get("Defined") == Some("Player") => self.everyone_draws(&rd, chain),
            "ExchangeLife" if root && rec.get("SubAbility").is_none() => {
                self.exchange_life_totals(&rd, chain)
            }
            "ExchangeLifeVariant"
                if kind == "AB"
                    && root
                    && !triggered
                    && self.from_zone == ActivationZone::Battlefield
                    && self.permanent()
                    && rec.get("SubAbility").is_none() =>
            {
                self.exchange_life_stat(&rd, chain, triggered)
            }
            "SetLife" => self.set_life(&rd, chain, triggered),
            "Draw" | "Mill" | "GainLife" | "LoseLife" => {
                match self.draw_mill_or_life(&rd, chain, api, link)? {
                    Break(done) => return Some(done),
                    Continue(out) => Some(out),
                }
            }
            // A spell or a non-mana ability that adds mana (CR 605.5): exactly that mana
            // ("R R R G G G": each type `Amount$` times), or `Amount$` mana of one type the
            // player chooses ("Any"), or in any combination ("Combo R G").
            "Mana" => self.mana_effect(&rd, chain, triggered, kind),
            // D-1631. TriggeredTarget identifies an existing permanent.
            // Airbending it does not choose a second target.
            "Airbend"
                if triggered
                    && rd.rec.get("Defined") == Some("TriggeredTarget")
                    && self.trig.named("TriggeredTarget") == Some(Named::It)
                    && rd.rec.get("ValidTgts").is_none() =>
            {
                rd.get("Defined");
                Some(Effect::Airbend {
                    what: ObjRef::Triggering,
                })
            }
            "Airbend" if rd.rec.get("Defined") == Some("Valid Creature.NotDefinedTargeted") => {
                self.airbend_other_creatures(&rd, chain)
            }
            "Airbend" => self.airbend_object(&rd, chain),
            "Destroy" => self.destroy_objects(&rd, chain, triggered),
            // CR 506.4. No change of zone or new target for later links.
            "RemoveFromCombat" => self.remove_from_combat(&rd, chain, triggered),
            // CR 701.19a: "regenerate [permanent]" — a regeneration shield (Forge's
            // RegenerateEffect: `Defined$` / `ValidTgts$`, the host by default).
            "Regenerate"
                if rec.get("ValidTgts").is_none()
                    && rec.get("Defined").is_some_and(|d| d.starts_with("Valid ")) =>
            {
                let filter = rd.get("Defined")?.strip_prefix("Valid ")?;
                Some(Effect::RegenerateAll(self.selector(filter)?))
            }
            "Regenerate" => {
                let what = match self.target(&rd, chain, false) {
                    Some(slot) => Some(ObjRef::Target(slot)),
                    None if rd.rec.get("Defined").is_none() => Some(ObjRef::This),
                    None => self.object(&rd, chain, triggered),
                };
                Some(Effect::Regenerate { what: what? })
            }
            // CR 701.15a: "goad [creature]" (Forge's GoadEffect: `Defined$` / `ValidTgts$`;
            // until the controller's next turn — another `Duration$` stays a blocker).
            // D-1560. Damage fixes the player, not the creatures.
            "Goad"
                if root
                    && triggered
                    && kind == "DB"
                    && !self.in_effect
                    && !self.in_delayed
                    && self.trig.combat_source
                    && self.trig.players == ["TriggeredTarget"]
                    && rd.rec.get("Defined")
                        == Some("Valid Creature.ControlledBy Player.TriggeredTarget") =>
            {
                require_fields(rec, &[("DB", "Goad"), ("Defined", rd.get("Defined")?)])?;
                Some(Effect::GoadCreatures(PlayerRef::TriggeringPlayer))
            }
            "Goad" if rd.rec.get("Defined") == Some("Valid Creature.IsSuspected") => {
                rd.get("Defined");
                Some(Effect::GoadSuspected)
            }
            // "Goad all [creatures …]": `Defined$ Valid <filter>`.
            "Goad"
                if rd
                    .rec
                    .get("Defined")
                    .is_some_and(|d| d.starts_with("Valid "))
                    && rd.rec.get("ValidTgts").is_none() =>
            {
                let filter = rd.get("Defined").unwrap_or_default();
                Some(Effect::GoadAll(
                    self.selector(filter.trim_start_matches("Valid "))?,
                ))
            }
            "Goad"
                if rec.get("Defined") == Some("Valid Creature.ControlledBy TargetedPlayer")
                    && rec.get("ValidTgts") == Some("Player")
                    && rec.get("TargetMin").unwrap_or("1") == "1"
                    && rec.get("TargetMax").unwrap_or("1") == "1"
                    && chain.targets.is_empty() =>
            {
                rd.get("Defined");
                let slot = self.target_slots(&rd, chain, false)?;
                Some(Effect::GoadCreatures(PlayerRef::Target(slot)))
            }
            "Tap" | "Goad"
                if triggered
                    && !self.in_delayed
                    && !self.in_effect
                    && self.trig.direct_attack.is_some()
                    && rd.rec.get("TargetsWithDefinedController")
                        == Some("TriggeredAttackedTarget") =>
            {
                self.tap_or_goad_trigger(&rd, chain, api)
            }
            "Goad" if rd.rec.get("TargetsWithDefinedController").is_some() => {
                self.goad_targets(&rd, chain, triggered)
            }
            "Goad" => {
                let what = match self.target(&rd, chain, false) {
                    Some(slot) => Some(ObjRef::Target(slot)),
                    None => self.group_or_object(&rd, chain, triggered),
                };
                Some(Effect::Goad { what: what? })
            }
            // D-688. An attack trigger on a different permanent, e.g. an
            // Equipment, requires a block against the attacking creature.
            "MustBlock" if rd.rec.get("DefinedAttacker").is_some() => {
                self.require_specific_block(&rd, chain, triggered)
            }
            // CR 509.1c: the attacker is the host by default.
            "MustBlock" => self.must_block_targets(&rd, chain, triggered),
            // D-1750. Subtract the actual battlefield arrivals. The
            // catalog requires a matching preceding optional dig.
            "Proliferate"
                if kind == "DB"
                    && let Some((upper, noted)) = rd
                        .rec
                        .get("Amount")
                        .and_then(|a| a.strip_prefix("Number$"))
                        .and_then(|s| s.split_once("/Minus."))
                    && let Ok(n @ 1..) = upper.parse::<u32>() =>
            {
                self.proliferate_remainder(&rd, noted, n)
            }
            // CR 701.34a. `Amount$ N`: "proliferate N times" — one after the other, each
            // its own choice (Forge's loop).
            "Proliferate"
                if rd
                    .rec
                    .get("Amount")
                    .is_some_and(|n| self.face.svars.contains_key(n)) =>
            {
                self.proliferate_times(&rd, kind)
            }
            "Blight" => self.blight_link(&rd, chain, triggered),
            "Proliferate" | "TimeTravel" => self.proliferate_or_time_travel(&rd, api),
            // "Untap up to N lands" (docs/forge/effects.md, Untap): the activator chooses
            // among every permanent on the battlefield that fits `UntapType$` (whoever
            // controls it) as it resolves. Forge offers untapped ones too, which can't be
            // untapped (CR 701.26b): the engine offers only tapped ones.
            "Untap"
                if rd.rec.get("UntapUpTo").is_some() || rd.rec.get("UntapExactly").is_some() =>
            {
                self.untap_chosen(&rd, chain)
            }
            // CR 608.2d, 701.26a–b. Choosing whether to tap or untap
            // happens on resolution, separately for each instruction.
            "TapOrUntap" => self.choose_tap_or_untap(&rd, chain, triggered),
            // CR 611.2a,c and 613.1f: a resolved effect removing keywords
            // in layer 6, even when the object had no such keyword then.
            "Debuff" => self.remove_keywords(&rd, chain, triggered),
            "Tap" | "Untap" => self.tap_or_untap(&rd, chain, api, triggered),
            // CR 701.27a: "transform this permanent" (docs/forge/effects.md: SetState). Forge
            // reads `Defined$` (default: the card itself) and `Mode$`; the other modes
            // (flip, turning face up or down, specializing) aren't transforming.
            // CR 701.3d, 608.2c. Detach before continuing with
            // the next instruction, even if it cannot transform.
            "Unattach" if rd.rec.get("ValidTgts").is_none() && self.permanent() => {
                self.unattach_source(&rd)
            }
            "SetState" if rd.get("Mode") == Some("TurnFaceDown") => {
                self.turn_face_down(&rd, chain, triggered)
            }
            "SetState" if rd.get("Mode") == Some("TurnFaceUp") => {
                self.turn_face_up(&rd, chain, triggered)
            }
            "SetState" => self.transform_effect(&rd, chain, triggered),
            // D-1191. The player is targeted while casting. The
            // controller chooses one direction for the whole group.
            "TapOrUntapAll" => self.choose_group_orientation(&rd, chain, api),
            "TapAll" | "UntapAll" if rd.rec.get("ValidTgts").is_some() => {
                self.tap_player_group(&rd, chain, api)
            }
            "TapAll"
                if self.in_trigger
                    && rd.rec.get("Defined") == Some("TriggeredActivator")
                    && self.named_player("TriggeredActivator", chain, triggered)
                        == Some(PlayerRef::TriggeringPlayer) =>
            {
                rd.get("Defined");
                let what = self.valid_cards(&rd, api)?;
                if what.controller != Who::Any || !what.simple_branch() {
                    self.block("TapAll:expected independent permanent filter");
                    return None;
                }
                Some(Effect::TapTriggeringPlayersGroup(what))
            }
            "TapAll" => Some(Effect::TapAll(self.valid_cards(&rd, api)?)),
            "UntapAll"
                if let Some(kind @ ("Creature" | "Land")) = rd
                    .rec
                    .get("ValidCards")
                    .and_then(|s| s.strip_suffix(".TargetedPlayerCtrl")) =>
            {
                self.untap_and_note(&rd, chain, kind)
            }
            "UntapAll" => self.untap_group(&rd, api, triggered),
            // D-1824. Leave each uncounterable object on the stack.
            "Counter"
                if let Some(scope) = rd
                    .rec
                    .get("Defined")
                    .and_then(|s| s.strip_prefix("ValidStack ")) =>
            {
                self.counter_stack_group(&rd, scope)
            }
            // "Counter that spell or ability" of a "becomes the target" trigger (ward).
            "Counter"
                if rd.rec.get("Defined") == Some("TriggeredSourceSA")
                    && self.in_trigger
                    && self.trig.targeting =>
            {
                self.counter_trigger_source(&rd)
            }
            // "Counter that spell" of a trigger on a spell being cast (Hesitation: `Defined$
            // TriggeredSpellAbility`): the triggering spell (CR 701.6a).
            "Counter"
                if rd.rec.get("Defined") == Some("TriggeredSpellAbility")
                    && self.in_trigger
                    && (self.trig.spell
                        || self.trig.cast_this
                            && rd.rec.get("UnlessPayer") == Some("Player")
                            && rd.rec.get("UnlessCost").is_some()
                            && rd.rec.get("UnlessSwitched") == Some("True")) =>
            {
                self.counter_trigger_spell(&rd)
            }
            // "Counter target activated / triggered ability", "…spell, activated ability, or
            // triggered ability" (CR 701.6a: an ability on the stack is removed from it; its
            // costs stay paid, 701.6b). A mana ability never uses the stack (CR 113.4, 605.3b):
            // there is none to target.
            "Counter"
                if rd
                    .rec
                    .get("TargetType")
                    .is_some_and(|t| t.contains("Activated") || t.contains("Triggered")) =>
            {
                self.counter_stack_ability(&rd, chain)
            }
            "Counter" => self.counter_stack_spell(&rd, chain),
            // "Look at the top N cards of [a player's] library, then put them back in any
            // order. You may shuffle." (docs/forge/effects.md): the activator looks and
            // orders (CR 401.4 is about cards put there by an effect, so the order is theirs
            // to choose), then may have that library shuffled.
            "RearrangeTopOfLibrary" => self.rearrange_library(&rd, chain, triggered),
            // CR 115.7: "you may choose new targets for target spell [or ability]" (`Optional$`)
            // or "change the target of target spell with a single target" (`TargetType$
            // Spell.singleTarget`). Forge's ChangeTargetsEffect; its other forms (one target
            // of several, a fixed new target, random targets, a restriction on the new
            // target, another chooser) are not read and block.
            "ChangeTargets" if rec.get("DefinedMagnet").is_some() => {
                self.redirect_to_source(&rd, chain)
            }
            "ChangeTargets" => self.change_targets(&rd, chain),
            // D-1522. Count all spells for an upper bound. Each
            // candidate must still match the narrower spell filter.
            "CopySpellAbility"
                if root
                    && kind == "SP"
                    && self.in_spell
                    && !triggered
                    && !self.in_trigger
                    && chain.targets.is_empty()
                    && rd.rec.get("TargetMin") == Some("0")
                    && rd.rec.get("TargetMax").and_then(|key| self.svar(key))
                        == Some("Count$ValidStack Card")
                    && rd.rec.get("TargetType") == Some("Spell")
                    && rd.rec.get("ValidTgts") == Some("Instant,Sorcery")
                    && rd.rec.get("MayChooseTarget") == Some("True")
                    && rd.rec.get("SubAbility").is_none()
                    && unless.0.is_none() =>
            {
                self.copy_targeted_spells(&rd, chain, api)
            }
            // D-1439. A frozen Forge stack still contains the public
            // originals. Snapshot each group when its instruction runs.
            "CopySpellAbility"
                if self.in_trigger
                    && matches!(
                        rd.rec.get("Defined"),
                        Some(
                            "ValidStack Spell.YouCtrl" | "ValidStack Ability.YouCtrl+otherAbility"
                        )
                    ) =>
            {
                self.copy_controlled_stack(&rd)
            }
            // CR 707.10e (2026-11-06). The specified target
            // is mandatory for every occurrence on the copy.
            "CopySpellAbility"
                if self.in_trigger
                    && self.trig.spell
                    && root
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && rd.rec.get("Defined") == Some("TriggeredSpellAbility")
                    && rd.rec.get("DefinedTarget") == Some("Self") =>
            {
                rd.get("Defined");
                rd.get("DefinedTarget");
                Some(Effect::CopySpellTargetingSource)
            }
            // D-1371. A single distinct permanent identified when a spell
            // is cast. Relative filters are evaluated for the copier.
            "CopySpellAbility"
                if self.in_trigger
                    && self.trig.spell
                    && root
                    && rd.rec.get("Defined") == Some("TriggeredSpellAbility")
                    && rd.rec.get("CopyForEachCanTarget").is_some() =>
            {
                self.copy_for_each_target(&rd)
            }
            // CR 707.10: "copy target instant or sorcery spell", "copy that spell", "copy
            // target triggered ability you control"; `MayChooseTarget$`: "you may choose new
            // targets for the copy" (CopySpellAbilityEffect: without it the copy keeps the
            // original's targets).
            "CopySpellAbility" => self.copy_spell_link(&rd, chain, &condition, unless, link),
            // CR 602.2b, 608.2b, 613.1b. Defined names the
            // permanent here. With no explicit NewController,
            // ControlGainEffect gives it to the target player.
            "GainControl"
                if self.permanent()
                    && rd.rec.get("Defined") == Some("Self")
                    && matches!(
                        rd.rec.get("ValidTgts"),
                        Some("Opponent" | "Player.Opponent")
                    )
                    && rd.rec.get("NewController").is_none()
                    && rd.rec.get("SubAbility").is_none()
                    && rd.rec.get("TargetMin").unwrap_or("1") == "1"
                    && rd.rec.get("TargetMax").unwrap_or("1") == "1" =>
            {
                rd.get("Defined");
                Some(Effect::GiveControlToTarget(
                    self.target_slots(&rd, chain, false)?,
                ))
            }
            "GainControl"
                if self.permanent()
                    && !self.in_effect
                    && !self.in_delayed
                    && rd.rec.get("Defined") == Some("Self")
                    && let Some(direction @ ("NextPlayerToYourRight" | "NextPlayerToYourLeft")) =
                        rd.rec.get("NewController") =>
            {
                rd.get("Defined");
                rd.get("NewController");
                Some(Effect::GiveControlToNeighbor {
                    right: direction == "NextPlayerToYourRight",
                })
            }
            // D-459. Keep the original attacking player through
            // the draws and control change. Untap separately.
            "GainControl"
                if self.in_trigger
                    && let Some(player @ ("TriggeredAttackingPlayer" | "TriggeredPlayer")) =
                        rd.rec.get("NewController")
                    && self.trig.is_player(player)
                    && (player == "TriggeredAttackingPlayer"
                        || self.permanent() && rd.rec.get("Defined") == Some("Self"))
                    && matches!(rd.get("Defined"), None | Some("Self")) =>
            {
                self.give_trigger_control(&rd)
            }
            // CR 611.2c, 613.1b. Freeze the entire set now. The
            // owner of each object gets control at one timestamp.
            "GainControlVariant" if rd.get("ChangeController") == Some("CardOwner") => {
                self.restore_owner_control(&rd)
            }
            // CR 608.2d, 612.2. The type to replace is chosen as
            // this instruction resolves, after control has changed.
            "ChangeText"
                if self.in_spell
                    && !self.in_effect
                    && !self.in_delayed
                    && rd.rec.head() == Some(("DB", "ChangeText"))
                    && rd.get("Defined") == Some("ParentTarget")
                    && rd.get("Duration") == Some("Permanent") =>
            {
                self.change_type_word(&rd, chain)
            }
            // D-2131. The union is evaluated before changing control.
            // Reuse the same untap and grant instructions as other groups.
            "GainControl"
                if rd.rec.get("AllValid") == Some("Creature.IsGoaded,Creature.IsSuspected")
                    && rd.rec.get("LoseControl") == Some("EOT")
                    && rd.rec.get("Untap") == Some("True")
                    && rd.rec.get("AddKWs") == Some("Haste")
                    && rd.rec.get("SubAbility").is_none()
                    && !self.memory
                    && chain.noted_at.is_none() =>
            {
                self.gain_goaded_or_suspected(&rd)
            }
            // CR 613.1b (layer 2): "gain control of target creature [until end of turn].
            // Untap that creature. It gains haste until end of turn." (Forge's
            // ControlGainEffect: the activator gains control; without `LoseControl$` for
            // good; `Untap$`; `AddKWs$` always until end of turn.)
            "GainControl" => self.gain_control(&rd, chain, triggered),
            // CR 603.7: "at the beginning of the next …, [do something]".
            "DelayedTrigger" => self.delayed_trigger(&rd, chain, false),
            // CR 603.12: "… When you do, [do something]" — a reflexive triggered ability
            // (D-106), created where the instruction is reached.
            "ImmediateTrigger" => self.delayed_trigger(&rd, chain, true),
            "DestroyAll"
                if rd.rec.get("ValidTgts") == Some("Creature")
                    && rd
                        .rec
                        .get("ValidCards")
                        .is_some_and(|f| f.starts_with("Creature.powerGT")) =>
            {
                self.destroy_stronger(&rd, chain)
            }
            "DestroyAll" => self.destroy_group(&rd, chain, api, kind),
            // "Choose a creature type. [Instructions about the chosen type.]" (CR 608.2c).
            // Forge keeps the choice on the card; the engine keeps it for the resolution
            // only, which is the same for a spell. A permanent's ability that chooses as it
            // resolves would leave the choice on the permanent for its other abilities.
            "ChooseType" | "ChooseColor" => {
                if !self.in_spell {
                    self.block(format!("{api}:in an ability of a permanent"));
                    return None;
                }
                let what = self.choice(&rd, api)?;
                if what == ChoiceOf::BasicLand {
                    self.block("ChooseType:Basic Land outside entry");
                    return None;
                }
                Some(Effect::Choose(what))
            }
            // FogEffect (docs/forge/effects.md): all combat damage, even by
            // creatures that enter later. CR 611.2c, 615.1 (2026-11-06).
            "Fog" => self.prevent_combat_damage(),
            // DamagePreventEffect: one shield for each recipient. A
            // divided amount is handled by the target group below.
            "PreventDamage" => self.prevent_next_damage(&rd, chain, triggered),
            "EachDamage" => self.each_damage(&rd, chain, triggered),
            // CR 701.47c. Bind this source only to the preceding amass.
            // The handler checks that the chosen creature still exists.
            "DamageAll"
                if rec.get("DamageSource") == Some("Remembered")
                    && self.memory
                    && self.in_spell
                    && !triggered
                    && kind == "DB"
                    && matches!(chain.effects.as_slice(), [Effect::Note(first)] if matches!(first.as_ref(),Effect::Amass{..})) =>
            {
                self.amassed_power_damage(&rd, chain, &mut condition)
            }
            // D-1756. The delayed trigger remembers a single target.
            // Catalog validation ties that memory to this exact recipient.
            "DamageAll"
                if triggered
                    && self.in_effect
                    && self.granting == 1
                    && self.trig.named("TriggeredTarget") == Some(Named::It)
                    && rec.get("DamageSource") == Some("Remembered")
                    && rec.get("ValidCards") == Some("Creature.!IsRemembered")
                    && rec.get("ValidPlayers") == Some("Player") =>
            {
                self.triggered_group_damage(&rd)
            }
            "DamageAll" if rd.rec.get("DamageSource") == Some("ParentTarget") => {
                self.damage_other_creatures(&rd, chain)
            }
            // D-643. DamageAllEffect first limits the permanents
            // to the targeted player's, even without the suffix.
            // D-1793. With no ValidPlayers the target is only the
            // controller of the affected permanents.
            "DamageAll"
                if matches!(rec.get("ValidPlayers"), None | Some("Targeted"))
                    && matches!(rec.get("ValidTgts"), Some("Opponent" | "Player"))
                    && rec.get("TargetMin").unwrap_or("1") == "1"
                    && rec.get("TargetMax").unwrap_or("1") == "1"
                    && chain.targets.is_empty()
                    && chain.groups.is_empty()
                    && matches!(
                        rec.get("ValidCards"),
                        Some("Creature.TargetedPlayerCtrl" | "Creature" | "Creature,Planeswalker")
                    ) =>
            {
                self.damage_player_and_permanents(&rd, chain)
            }
            "DamageAll" => self.damage_all(&rd, chain, triggered, api),
            // D-1847. Announce X before targeting the creature. The
            // corresponding printed death trigger creates the link.
            "ChangeZone"
                if root
                    && kind == "AB"
                    && !triggered
                    && self.granting == 0
                    && self.permanent()
                    && self.has_x_cost
                    && self.from_zone == ActivationZone::Battlefield
                    && chain.targets.is_empty()
                    && rec.get("ValidTgts") == Some("Creature.ExiledWithSource+cmcEQX")
                    && self.svar("X") == Some("Count$xPaid") =>
            {
                self.linked_creature_for_x(&rd, chain)
            }
            // D-1235. The card in exile is the sole target, with
            // X already announced. Check the printed link below.
            "ChangeZone"
                if root
                    && kind == "AB"
                    && !triggered
                    && self.granting == 0
                    && self.permanent()
                    && self.has_x_cost
                    && self.from_zone == ActivationZone::Battlefield
                    && chain.targets.is_empty()
                    && rec.get("ValidTgts") == Some("Card.ExiledWithSource+cmcEQX")
                    && self.svar("X") == Some("Count$xPaid") =>
            {
                self.linked_card_for_x(&rd, chain)
            }
            // D-1232. The host restriction narrows what each Aura
            // can enchant as it enters. The spell has no targets.
            "ChangeZone"
                if root
                    && !triggered
                    && kind == "SP"
                    && rec.get("Defined") == Some("ValidGraveyard Aura.YouOwn")
                    && rec.get("AttachedTo") == Some("Creature") =>
            {
                self.return_auras_on_creatures(&rd)
            }
            // D-1558. CR 607.2q, 607.3. Only the exact printed
            // cost and departure pair can read this group link.
            "ChangeZone"
                if root
                    && triggered
                    && kind == "DB"
                    && self.permanent()
                    && self.granting == 0
                    && !self.in_effect
                    && !self.in_delayed
                    && rec.get("Defined") == Some("ExiledWith")
                    && rec.get("Origin") == Some("Exile")
                    && rec.get("Destination") == Some("Hand") =>
            {
                self.linked_cards_to_hands(&rd)
            }
            // D-960. "The exiled card" covers the entire link when
            // the entry trigger has been copied (CR 607.3).
            "ChangeZone"
                if root
                    && !triggered
                    && kind == "AB"
                    && self.permanent()
                    && self.granting == 0
                    && !self.in_effect
                    && Self::return_link(rec) =>
            {
                self.linked_card_to_hand(&rd)
            }
            // CR 607.2a. The sacrifice is a separate instruction.
            // A single mandatory card choice follows it even if
            // the source could not be sacrificed.
            "ChangeZone"
                if !root
                    && triggered
                    && self.permanent()
                    && self.granting == 0
                    && !self.in_effect
                    && !self.in_delayed
                    && matches!(chain.effects.as_slice(), [Effect::SacrificeThis])
                    && rec.get("ChangeType") == Some("Creature.ExiledWithSource")
                    && rec.get("Origin") == Some("Exile") =>
            {
                self.linked_creature_with_counters(&rd)
            }
            // D-948. An optional trigger chooses one card as
            // it resolves. The paired exile is checked on the face.
            "ChangeZone"
                if root
                    && triggered
                    && self.permanent()
                    && self.granting == 0
                    && !self.in_effect
                    && rec.get("ChangeType") == Some("Creature.ExiledWithSource")
                    && rec.get("Origin") == Some("Exile") =>
            {
                self.put_linked_creature(&rd)
            }
            // D-375. The mill, not the graveyard, supplies the candidates.
            // Forge lists the ordinary destination and the exile replacement.
            "ChangeZone"
                if matches!(
                    rec.get("Origin"),
                    Some("Graveyard,Exile" | "Exile,Graveyard")
                ) && rec
                    .get("ChangeType")
                    .is_some_and(|t| t.contains("IsRemembered"))
                    && matches!(rec.get("Destination"), Some("Hand" | "Battlefield")) =>
            {
                self.recover_milled(&rd, chain)
            }
            // CR 608.2d, 702.124. Choose one commander you own
            // when the instruction resolves, even with two commanders.
            "ChangeZone"
                if rec.get("Origin") == Some("Command")
                    && rec.get("ChangeType") == Some("Card.IsCommander+YouOwn")
                    && (rec.get("Destination") == Some("Hand")
                        || (triggered
                            && rec.get("Destination") == Some("Battlefield")
                            && rec.get("RememberChanged") == Some("True")))
                    && rec.get("Hidden") == Some("True")
                    && rec.get("Mandatory") == Some("True")
                    && rec.get("ChangeNum") == Some("1")
                    && [
                        "Defined",
                        "DefinedPlayer",
                        "Chooser",
                        "ValidTgts",
                        "AtRandom",
                        "Optional",
                    ]
                    .iter()
                    .all(|key| rec.get(key).is_none()) =>
            {
                self.choose_cards(&rd, chain, triggered)
            }
            // Chosen as it resolves: from a hidden zone, or — with `Hidden$` — from a
            // public one ("return a creature card from your graveyard to your hand",
            // "return a creature you control to its owner's hand": no target).
            "ChangeZone"
                if (matches!(
                    rec.get("Origin"),
                    Some("Library" | "Hand" | "Hand,Graveyard" | "Graveyard,Hand")
                ) || (rec.get("Hidden").is_some()
                    && matches!(rec.get("Origin"), Some("Graveyard" | "Battlefield"))))
                    && (rec.get("ValidTgts").is_none()
                        || targeted_player_chooses(rec)
                        || another_player_chooses(rec))
                    && rec.get("Defined").is_none() =>
            {
                self.choose_cards(&rd, chain, triggered)
            }
            // "Look at / reveal the top N cards of your library; put some of them
            // somewhere and the rest somewhere else" (docs/forge/effects.md §16).
            // CR 701.20: "reveal cards from the top of your library until you reveal a [card].
            // Put that card [somewhere] and the rest [somewhere else]" (Forge's
            // DigUntilEffect: found cards move first, then the rest; without
            // `FoundDestination$` the found cards go with the rest).
            "DigUntil" => self.dig_until(&rd, chain, triggered),
            "Reveal" | "RevealHand" if rec.get("Random").is_some() => {
                self.reveal_random_hand_card(&rd, chain, api, triggered)
            }
            // D-331. A private look grants no choice of cards to move.
            "RevealHand" | "PeekAndReveal"
                if matches!(
                    rec.get("ValidTgts"),
                    Some("Player" | "Opponent" | "Player.Opponent")
                ) && rec.get("Defined").is_none()
                    && rec.get("TargetMin").is_none()
                    && rec.get("TargetMax").is_none() =>
            {
                self.inspect_hand(&rd, chain, api, triggered)
            }
            "DigMultiple" => self.dig_multiple(&rd, chain, triggered),
            "Dig"
                if rd.rec.get("FaceDown") == Some("True")
                    && rd.rec.get("FaceDownSetType").is_some() =>
            {
                self.face_down_library_entry(&rd, triggered)
            }
            "Dig" => self.dig(&rd, chain, triggered, root),
            // D-1212. Read the top only after the preceding shuffle,
            // independently for each resolving copy.
            "ChangeZone"
                if !root
                    && self.in_spell
                    && !triggered
                    && matches!(
                        chain.effects.as_slice(),
                        [Effect::Shuffle {
                            who: PlayerRef::You
                        }]
                    )
                    && rec.get("Defined") == Some("TopOfLibrary")
                    && rec.get("Origin") == Some("Library")
                    && rec.get("Destination") == Some("Exile")
                    && rec.get("RememberChanged") == Some("True")
                    && self.oracle_says("exile the top card of your library")
                    && !self.oracle_says("face down") =>
            {
                self.exile_top(&rd)
            }
            // D-447. One card, no choice or permission to look. Validation
            // checks that the noted object is used by a delayed return.
            "ChangeZone"
                if root
                    && kind == "AB"
                    && !triggered
                    && rec.get("Defined") == Some("TopOfLibrary")
                    && rec.get("ExileFaceDown") == Some("True") =>
            {
                self.exile_top_face_down(&rd)
            }
            // "Exile [this spell]", "shuffle [it] into its owner's library": where the
            // resolving spell goes instead of the graveyard (CR 608.2n).
            "ChangeZone"
                if rec.get("Origin") == Some("Stack")
                    && self.in_spell
                    && rec.get("ValidTgts").is_none()
                    && matches!(rec.get("Defined"), None | Some("Self" | "Parent")) =>
            {
                self.move_resolving_spell(&rd)
            }
            "ChangeZone"
                if rd.rec.get("Origin") == Some("Exile")
                    && rd.rec.get("ChangeType") == Some("Land.TargetedPlayerOwn") =>
            {
                self.put_exiled_lands(&rd, chain, triggered)
            }
            "ChangeZone"
                if rd.rec.get("Origin") == Some("Battlefield,Hand")
                    && rd.rec.get("Destination") == Some("Exile") =>
            {
                self.exile_hand_or_permanent(&rd)
            }
            // D-689. General outside-game wishes cannot bring a card
            // into Commander. Constructed setups have no outside pool.
            // Support the independent, public choice in exile.
            "ChangeZone" if rd.rec.get("Origin") == Some("Sideboard,Exile") => {
                self.choose_from_sideboard_or_exile(&rd, chain)
            }
            "ChangeZone" => self.change_zone(&rd, chain, triggered, root, copy_next),
            // D-979, D-2147. A separate activation returns the whole
            // group from a discard trigger or draw replacement.
            "ChangeZoneAll"
                if root
                    && !triggered
                    && !self.in_effect
                    && self.granting == 0
                    && self.from_zone == ActivationZone::Battlefield
                    && self.permanent()
                    && Self::return_linked_group(rec) =>
            {
                self.return_linked_cards_for_cost(&rd)
            }
            "ChangeZoneAll"
                if rd.rec.get("Origin") == Some("Stack")
                    && rd.rec.get("Destination") == Some("Exile")
                    && rd.rec.get("ChangeType") == Some("Card.Other") =>
            {
                for key in ["Origin", "Destination", "ChangeType"] {
                    rd.get(key);
                }
                Some(Effect::ExileOtherSpells)
            }
            "ChangeZoneAll" => self.change_zone_all(&rd, chain, triggered, root),
            // D-1754. The owner discovers using the permanent's
            // last known mana value, even if entry into the library
            // was replaced. Require a single preceding shuffle.
            "Discover" if rd.rec.get("Defined") == Some("TargetedOwner") => {
                self.owner_discovers(&rd, chain, triggered)
            }
            "Discover" => self.discover_link(&rd, chain),
            // CR 701.40, 701.58, 701.62. Defined names the card,
            // DefinedPlayer the player whose library supplies it.
            "Manifest" | "Cloak" | "ManifestDread" => {
                self.manifest_effect(&rd, chain, triggered, api)
            }
            // CR 701.30. The clash occurs at this point in the chain.
            // An opponent is chosen on resolution unless the attack
            // specifies the defending player.
            "Clash" => self.clash_link(&rd, chain, triggered),
            // CR 701.22 / 701.25.
            "Scry" | "Surveil" => self.scry_or_surveil(&rd, chain, api, triggered),
            // CR 701.70. The controller recruits. The normal
            // parameter check rejects alternative players and counts.
            "Recruit" => {
                self.ordinary_token(card_model::RECRUIT_TOKEN);
                Some(Effect::Recruit)
            }
            // D-561. A terminal instruction of a spell refers
            // specifically to the creatures used to convoke it.
            "Connive"
                if rec.get("Defined") == Some("Convoked")
                    && self.in_spell
                    && !triggered
                    && !self.in_effect
                    && self.face.keywords.iter().any(|k| k == "Convoke")
                    && rec.get("SubAbility").is_none() =>
            {
                rd.get("Defined");
                Some(Effect::ConniveConvokers)
            }
            // CR 701.50. One permanent, including one identified by
            // an earlier combat damage or entry event (LKI if absent).
            "Connive" => self.connive_link(&rd, chain, triggered, &condition, &turn, unless),
            // D-865, CR 702.170c. Only the card that moved in
            // this resolution can acquire the plotted status.
            "AlterAttribute" if rec.get("Attributes") == Some("Plotted") => {
                self.plot_noted(&rd, chain)
            }
            // CR 701.64. No target or second activation mode.
            "AlterAttribute"
                if rd.rec.get("Attributes") == Some("Harnessed")
                    && rd.rec.get("Defined") == Some("Self")
                    && self.permanent()
                    && !self.in_effect
                    && !self.in_spell
                    && self.from_zone == ActivationZone::Battlefield =>
            {
                rd.get("Attributes");
                rd.get("Defined");
                Some(Effect::Harness)
            }
            // CR 701.60a–d. A suspected creature remains a legal
            // target. Suspecting it again does not renew either grant.
            "AlterAttribute" if rec.get("Attributes") == Some("Suspected") && !self.in_effect => {
                self.suspect_object(&rd, chain, triggered)
            }
            // CR 723.3a–b. The inset is checked on resolution.
            // A permanent without one can still be a legal target.
            "AlterAttribute" if rd.get("Attributes") == Some("Prepared") => {
                self.prepare_object(&rd, chain, triggered)
            }
            // CR 701.63. This ability's controller can differ from
            // the permanent's controller when it endures.
            "Endure" => self.endure_link(&rd, chain, triggered),
            // CR 701.44 (2026-11-06). A specific explorer can be
            // identified after it leaves. Only follow an entering object
            // or the result of an immediately preceding battlefield move.
            "Explore" => self.explore_link(&rd, chain, triggered),
            // CR 701.66. The keyword specifies its own target.
            // Preserve the slot for a later "that land" instruction.
            "Earthbend" => self.earthbend_link(&rd, chain),
            // CR 701.71a. An explicit token dependency, even when a qualifying copy already exists.
            "Empower" => self.empower_link(&rd, chain),
            // CR 701.47 (2026-11-06). Forge names the Army's additional
            // subtype. Require the dedicated token script in the library,
            // even if the player may already control an Army at resolution.
            "Amass" => self.amass_link(&rd, chain),
            "WinsGame" => self.win_game(&rd, chain, triggered),
            "LosesGame"
                if rec.get("Defined")
                    == Some(
                        "Player.Opponent+controlsLegendary.Creature_EQ0+controlsPlaneswalker_LE0",
                    )
                    && unless.0.is_none()
                    && rec.get("SubAbility").is_none() =>
            {
                rd.get("Defined");
                Some(Effect::OpponentsLoseWithout(
                    self.card_alts("Creature.Legendary,Planeswalker", false)?,
                ))
            }
            "LosesGame" => self.lose_game(&rd, chain, triggered, unless),
            "ControlPlayer" => self.control_player(&rd, chain, triggered),
            "EndCombatPhase" => {
                if rec.get("SubAbility").is_some() || unless.0.is_some() {
                    self.block("EndCombatPhase:unsupported continuation or payment");
                    return None;
                }
                Some(Effect::EndCombatPhase)
            }
            "EndTurn" => self.end_turn(&rd, unless),
            "AddPhase" => self.extra_phases(&rd, chain, triggered),
            "AddTurn" => self.extra_turns(&rd, chain, &condition, &turn, unless, link),
            "RollPlanarDice" => self.roll_planar_die(&rd, kind, triggered),
            "RollDice" => self.roll_dice_link(&rd, chain, triggered, &condition, &turn, unless),
            "FlipCoin" => self.flip_coin(&rd, chain, triggered),
            // CR 701.53. Incubating twice creates two separate events.
            // Each one can have its own creation and entry replacements.
            "Incubate" => self.incubate_effect(&rd, chain, triggered),
            // CR 701.16a, 111.10f (2026-11-06). InvestigateEffect counts once and
            // creates one Clue per investigation (docs/forge/effects.md §48).
            "Investigate" => self.investigate_effect(&rd, chain, triggered),
            "Token"
                if triggered
                    && !self.in_effect
                    && !self.in_delayed
                    && self.trig.direct_attack.is_some()
                    && (self.trig.is_player("TriggeredAttackingPlayer")
                        && rd.rec.get("TokenOwner") == Some("TriggeredAttackingPlayer")
                        || self.trig.direct_attack == Some(Who::You)
                            && rd.rec.get("TokenOwner") == Some("You"))
                    && rd.rec.get("TokenAttacking") == Some("TriggeredAttackedTarget") =>
            {
                self.attackers_per_opponent(&rd)
            }
            "Token"
                if kind == "DB"
                    && triggered
                    && !self.in_effect
                    && !self.in_delayed
                    && self.trig.it.contains(&"TriggeredAttacker")
                    && self.trig.this.contains(&"TriggeredBlocker")
                    && rd.rec.get("TokenBlocking") == Some("TriggeredAttacker")
                    && rd.rec.get("TokenOwner") == Some("You")
                    && rd.rec.get("SubAbility").is_none() =>
            {
                self.create_blocker(&rd)
            }
            "Token" => self.token_effect(&rd, chain, triggered, root),
            // CR 122.1: counters given to players — "you get {E}{E}" (`PutCounter` with a
            // player kind), "that player gets two poison counters" (`Poison | Num$`).
            // CR 608.2g (D-103): "[you may] cast [those cards / a spell from your hand]
            // [without paying its mana cost]" as this resolves; without `ValidSA$ Spell`,
            // "play" (a land too, if the player could play one now).
            // CR 607.2a, 608.2g. A later chapter uses the previous
            // exile group. Verify the paired chapter on the same face.
            "Play"
                if rec.get("Valid")
                    == Some("Instant.ExiledWithSource,Sorcery.ExiledWithSource") =>
            {
                self.play_linked_spell(&rd, chain, link)
            }
            // D-967. The trigger links to itself (CR 607.1c). Even
            // when no new card can be exiled, copy every prior link.
            "Play" if rec.get("Valid") == Some("Card.ExiledWithSource") => {
                self.play_exiled_with_source(&rd, chain, triggered, kind, root)
            }
            // D-479. The first "may" applies to copying all linked
            // cards. Each cast is a separate optional decision.
            "Play" if rec.get("Valid") == Some("Card.IsImprinted+ExiledWithSource") => {
                self.play_imprinted_card(&rd, kind, root)
            }
            // D-976. The command zone is shared and this is a
            // cast, including when a commander's other face is a land.
            "Play" if rec.get("ValidZone") == Some("Command") => {
                self.play_from_command(&rd, kind, root)
            }
            "Play" => self.play_effect(&rd, chain, triggered, root, condition.as_ref()),
            "RemoveCounter"
                if rec.get("RememberRemoved").is_some() || rec.get("RememberAmount").is_some() =>
            {
                let result = self.removal_result(&rd, chain, triggered);
                if result.is_none() {
                    self.block("RemoveCounter:unsupported result chain");
                }
                result
            }
            "RemoveCounter" => self.remove_counters(&rd, chain, triggered),
            "RemoveCounterAll" => self.remove_counters_all(&rd, chain),
            "PutCounter" | "Poison" | "Radiation"
                if api != "PutCounter"
                    || player_counter_kind(rd.rec.get("CounterType")).is_some() =>
            {
                self.player_counters(&rd, chain, api, triggered)
            }
            // CR 608.2h. Read a different number for each creature.
            "PutCounter"
                if self.in_trigger
                    && self.permanent()
                    && self.trig.is_player("TriggeredPlayer")
                    && rd.rec.get("Placer") == Some("TriggeredPlayer")
                    && rd.rec.get("Defined") == Some("Self") =>
            {
                self.triggering_player_counters(&rd)
            }
            "PutCounter" if rd.rec.get("CounterNumPerDefined").is_some() => {
                self.counters_per_creature(&rd)
            }
            // CR 701.37a. Only a permanent's own activated
            // ability. Additional instructions like CounterNum
            // and ValidTgts must remain unread and block.
            "PutCounter" if rd.rec.get("Monstrosity").is_some() => {
                self.monstrosity_link(&rd, chain)
            }
            // CR 701.46a, 701.41a (D-118): the keyword actions Adapt and Support.
            "PutCounter"
                if rd.rec.get("CounterType").is_none()
                    && (rd.rec.get("Adapt").is_some() || rd.rec.get("Support").is_some()) =>
            {
                self.counter_keyword(&rd, chain)
            }
            "MoveCounter" => self.move_counters(&rd, chain, triggered),
            "AddOrRemoveCounter" => self.adjust_counters(&rd, chain),
            "PutCounter" if rd.rec.get("CounterType") == Some("ExistingCounter") => {
                self.add_existing_counter(&rd, chain)
            }
            "PutCounter" if rd.rec.get("CounterType") == Some("EachFromSource") => {
                self.copy_counters_from_source(&rd, chain, triggered)
            }
            "PutCounter"
                if rec.get("ValidTgts").is_none()
                    && rec.get("Defined").is_some_and(|d| d.starts_with("Valid ")) =>
            {
                self.counters_on_defined_group(&rd, chain)
            }
            // D-2101. This division happens on resolution. Require
            // one binding for the number and both choice limits.
            "PutCounter"
                if self.in_trigger
                    && rec.get("Choices") == Some("Creature.YouCtrl")
                    && rec.get("DividedAsYouChoose").is_some() =>
            {
                self.distribute_counters(&rd, chain)
            }
            // CR 701.39a. One instruction with no targets. Keep the
            // amount in the usual chain, including an SVar for X.
            "PutCounter" if rd.rec.get("Bolster").is_some() => {
                let n = rd.get("Bolster")?;
                let count = self.amount(n, chain)?;
                if count == Amount::Fixed(0) {
                    self.block("PutCounter:bolster with a zero count");
                    return None;
                }
                Some(Effect::Bolster(count))
            }
            // D-787. This is a choice during resolution, so there
            // is no target slot or requirement at announcement.
            "PutCounter"
                if rd.rec.get("Choices").is_some() && rd.rec.get("CounterType").is_some() =>
            {
                self.choose_for_counters(&rd, chain)
            }
            // D-893. A list in singular CounterType is one choice,
            // distinct from the simultaneous CounterTypes below.
            // D-1269. The recipient filter affects just this instruction.
            // Earlier links apply to every qualifying entry (CR 608.2c,h).
            "PutCounter"
                if triggered
                    && self.trig.entered
                    && !self.trig.it_is_this
                    && rd
                        .rec
                        .get("Defined")
                        .is_some_and(|s| s.starts_with("TriggeredCardLKICopy.")) =>
            {
                self.conditional_entry_counters(&rd, chain)
            }
            "PutCounter"
                if rd.rec.get("CounterType").is_some_and(|s| s.contains(','))
                    || rd
                        .rec
                        .get("CounterTypes")
                        .is_some_and(|s| s.contains("ChosenFromList")) =>
            {
                let result = self.chosen_counter(&rd, chain, triggered);
                if result.is_none() {
                    self.block("PutCounter:invalid choice on one permanent");
                }
                result
            }
            // CR 608.2b,c. "Self & Targeted" includes the
            // permanent with the ability independently of its one
            // target. Either or both may receive multiple kinds.
            "PutCounter" if rec.get("Defined") == Some("Self & Targeted") => {
                self.counters_on_source_and_target(&rd, chain)
            }
            "PutCounter" => self.put_counters(&rd, chain, triggered),
            // Forge `BranchEffect`: one condition counted once as this link is reached, then the
            // `TrueSubAbility$` chain or the `FalseSubAbility$` one (either may be missing),
            // then this link's own `SubAbility$` as for any link.
            // D-113: "[player] chooses one: …, or …" as it resolves (Forge `GenericChoice`,
            // `ChooseGenericEffect`; CR 608.2d).
            "UnlockDoor"
                if rd.rec.get("ValidTgts") == Some("Room.YouCtrl")
                    && rd.rec.get("TargetMax").unwrap_or("1") == "1" =>
            {
                self.change_door(&rd, chain)
            }
            "GenericChoice" => {
                // Each branch has its own link conditions. Resolve this
                // link's object after declaring the shared target.
                let pending = self.pending_is.take();
                let choice = self.generic_choice(&rd, chain, triggered)?;
                self.pending_is = pending;
                Some(choice)
            }
            "Branch" => self.branch_effect(&rd, chain, triggered),
            // "Double the number of +1/+1 counters on it" / "of each kind of counter" (CR
            // 701.10e; Forge `CountersMultiplyEffect`: a `Multiplier$` of 2, the default, adds
            // as many counters as there are). A counter kind may be named, else every kind.
            "MultiplyCounter" => self.multiply_counters(&rd, chain, triggered),
            // D-761. One previous target, two kinds of counters in
            // one event. Never turn targetedBy into a battlefield scan.
            "PutCounterAll"
                if rec.get("ValidCards") == Some("Creature.targetedBy")
                    && rec.get("CounterType2").is_some() =>
            {
                self.counters_on_targets(&rd, chain)
            }
            // D-980. Determine both sets before applying either placement.
            "PutCounterAll" if rec.get("ValidCards2").is_some() => {
                self.counters_on_two_groups(&rd, api)
            }
            // D-1036. The target is also the player placing counters.
            // Preserve both the recipient filter and the acting player.
            "PutCounterAll" if rec.get("Placer") == Some("TargetedPlayer") => {
                self.player_places_counters(&rd, chain)
            }
            // "Put a +1/+1 counter on each creature you control."
            "PutCounterAll" => self.counters_on_group(&rd, chain, api),
            // CR 611.2c. A graveyard ability grant fixes the cards
            // now. It does not create a rule about future cards.
            "Animate"
                if rd
                    .rec
                    .get("Defined")
                    .is_some_and(|s| s.starts_with("ValidGraveyard "))
                    && rd.rec.get("staticAbilities").is_some() =>
            {
                self.grant_graveyard_plays(&rd)
            }
            "Animate"
                if triggered && self.trig.spell && rd.rec.get("Keywords") == Some("Sunburst") =>
            {
                rd.get("Defined");
                rd.get("Keywords");
                rd.get("Duration");
                self.spell_sunburst(rd.rec)
            }
            // "Becomes a 3/3 green Ape creature with trample until end of turn", "is an
            // artifact in addition to its other types": types, colors, base power and
            // toughness, keywords — for a turn, or for good (docs/forge/effects.md §17).
            "Animate" | "AnimateAll" => self.animate_effect(&rd, chain, triggered, kind, api, root),
            // D-1503. This rule applies to one spell already on the
            // stack and starts only when the activation resolves.
            "Effect"
                if rec.get("RememberObjects") == Some("TargetedSource")
                    && rec.get("TargetType") == Some("Spell") =>
            {
                self.protect_spell(&rd, chain, link)
            }
            // An effect object: abilities that work for a while on no permanent.
            // CR 114: "you get an emblem with …".
            // D-1542. CR 611.2c fixes this group at resolution. The
            // normal sub-ability chain runs after the land types change.
            "Effect"
                if kind == "SP" && rec.get("RememberObjects") == Some("Valid Land.YouCtrl") =>
            {
                self.grant_basic_land_types(&rd)
            }
            "Effect" if rd.get("Name").is_some_and(|n| n.starts_with("Emblem")) => {
                let emblem = self.emblem(&rd)?;
                if matches!(emblem, Effect::TargetOpponentEmblem { .. })
                    && self.target_slots(&rd, chain, false)? != 0
                {
                    return None;
                }
                Some(emblem)
            }
            // D-1025, D-1041. The duration belongs to the targeted
            // permanent even if the source has left the battlefield.
            "Effect" if rec.get("ForgetCounter").is_some() => {
                self.while_counter_remains(&rd, chain, kind)
            }
            // CR 601.2i, 609.4. Use the same spell set for permission
            // and expiration. ForgetOnCast concerns this caster alone.
            "Effect"
                if matches!(kind, "AB" | "SP")
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && rec.get("ForgetOnCast").is_some()
                    && rec.get("StaticAbilities").is_some_and(|name| {
                        self.records
                            .iter()
                            .any(|(key, r)| key == name && r.get("Mode") == Some("CastWithFlash"))
                    }) =>
            {
                self.next_spell_flash(&rd, kind)
            }
            // D-2220. These instructions change only the price. Require
            // the very same spells for the cast filter and expiration.
            "Effect"
                if root
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && rec.get("ForgetOnCast").is_some()
                    && rec.get("StaticAbilities").is_some_and(|name| {
                        self.records.iter().any(|(key, r)| {
                            key == name && r.get("MayPlayWithoutManaCost") == Some("True")
                        })
                    }) =>
            {
                self.next_creature_without_mana(&rd)
            }
            "Effect" if rec.get("ForgetOnCast").is_some() => {
                self.next_spell_keyword(&rd, chain, triggered, kind, root)
            }
            // D-1410. A rule about the unique target. This is
            // independent of its controller and its own abilities.
            "Effect"
                if kind == "DB"
                    && !self.in_effect
                    && !self.in_delayed
                    && chain.groups.is_empty()
                    && chain.target_moved.is_none()
                    && matches!(
                        chain.targets.as_slice(),
                        [TargetFilter::Creature | TargetFilter::Permanent(_)]
                    )
                    && rec.get("RememberObjects") == Some("Targeted")
                    && rec.get("StaticAbilities").is_some_and(|name| {
                        self.records
                            .iter()
                            .any(|(n, r)| n == name && r.get("Mode") == Some("CantTarget"))
                    }) =>
            {
                self.restrict_targeting(&rd, chain)
            }
            // D-783. The remembered permanent gets the trigger.
            // Compile it as an ability of the permanent, in the same
            // context as other AddTrigger grants, before entering
            // the command-zone effect's own rules context.
            "Effect"
                if kind == "DB"
                    && !self.in_effect
                    && matches!(
                        chain.targets.as_slice(),
                        [TargetFilter::Creature | TargetFilter::Permanent(_)]
                    )
                    && chain.groups.is_empty()
                    && rec.get("RememberObjects") == Some("Targeted")
                    && rec.get("StaticAbilities").is_some_and(|name| {
                        self.records.iter().any(|(n, r)| {
                            n == name
                                && r.get("Mode") == Some("Continuous")
                                && r.get("Affected") == Some("Card.IsRemembered")
                                && r.get("AddTrigger").is_some()
                        })
                    }) =>
            {
                self.grant_to_remembered(&rd, chain)
            }
            "Effect"
                if !self.in_effect
                    && !self.in_delayed
                    && rec.get("StaticAbilities").is_some_and(|names| {
                        self.records.iter().any(|(name, rule)| {
                            Some(name.as_str()) == names.split(',').next()
                                && rule.get("Mode") == Some("CantBeCast")
                                && rule.get("Caster") == Some("Player.IsRemembered")
                        })
                    }) =>
            {
                self.remembered_cast_prohibition(&rd, chain, triggered)
            }
            // D-848. This listener remembers the source solely to
            // exclude it. The listener still begins if it has left.
            "Effect"
                if kind == "DB"
                    && triggered
                    && self.permanent()
                    && !self.in_effect
                    && self.granting == 0
                    && rec.get("RememberObjects") == Some("Self")
                    && let Some(trigger) = rec
                        .get("Triggers")
                        .filter(|name| !name.contains(','))
                        .and_then(|name| self.sub(name))
                    && let Some(apply) = trigger.get("Execute").and_then(|name| self.sub(name))
                    && apply.get("ValidCards") == Some("Creature.!IsRemembered") =>
            {
                rd.get("RememberObjects");
                rd.get("Triggers");
                if !matches!(
                    rd.get("Duration"),
                    None | Some("EndOfTurn" | "UntilEndOfTurn")
                ) {
                    self.block("Effect:unsupported duration for source exclusion");
                    return None;
                }
                self.death_modifier_excluding_source(trigger, apply)
            }
            "Effect"
                if self.in_spell
                    && !self.in_effect
                    && rec.head() == Some(("SP", "Effect"))
                    && rec.get("ReplacementEffects").is_some_and(|name| {
                        self.records.iter().any(|(n, r)| {
                            n == name
                                && r.get("Event") == Some("Moved")
                                && r.get("ValidCard") == Some("Permanent.YouCtrl")
                                && r.get("Origin") == Some("Battlefield")
                                && r.get("Destination") == Some("Graveyard")
                        })
                    }) =>
            {
                let result = self.temporary_death_return(&rd);
                if result.is_none() {
                    self.block("Effect:unsupported graveyard replacement or delayed return");
                }
                result
            }
            // D-1568. A temporary allowance for the chosen card,
            // with a replacement on the spell cast using the allowance.
            "Effect"
                if !self.in_effect
                    && rec.head() == Some(("AB", "Effect"))
                    && rec.get("TgtZone") == Some("Graveyard")
                    && rec.get("ReplacementEffects").is_some() =>
            {
                let result = self.target_graveyard_spell(&rd, chain);
                if result.is_none() {
                    self.block("Effect:unsupported targeted casting allowance or replacement");
                }
                result
            }
            // D-645. A resolved permission changes the casting rules
            // for a player. The replacement follows each resulting spell.
            "Effect"
                if !self.in_effect
                    && rec.get("ReplacementEffects").is_some()
                    && rec.get("StaticAbilities").is_some_and(|name| {
                        self.records.iter().any(|(n, s)| {
                            n == name
                                && s.get("Affected") == Some("Card.Instant,Card.Sorcery")
                                && s.get("AffectedZone") == Some("Graveyard")
                        })
                    }) =>
            {
                self.allow_graveyard_spells(&rd)
            }
            "Effect"
                if self.in_spell
                    && rec.head() == Some(("SP", "Effect"))
                    && rec.get("ReplacementEffects").is_some_and(|name| {
                        self.records.iter().any(|(n, r)| {
                            n == name
                                && r.get("ExecuteMode") == Some("PerSource")
                                && r.get("ValidTarget") == Some("You,Planeswalker.YouCtrl")
                        })
                    }) =>
            {
                let effect = self.return_prevented_damage(&rd);
                if effect.is_none() {
                    self.block("Effect:unsupported return damage or source");
                }
                effect
            }
            "Effect"
                if root
                    && kind == "AB"
                    && !triggered
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && !self.in_spell
                    && rec
                        .get("SetChosenNumber")
                        .and_then(|name| self.face.svars.get(name))
                        .is_some_and(|s| s == "Count$LifeYouGainedThisTurn") =>
            {
                let result = self.life_gain_discount(&rd);
                if result.is_none() {
                    self.block("Effect:life gain spell discount");
                }
                result
            }
            // CR 608.2h, 611.2d. The limit comes from the one
            // card you own in this exact exile batch. The command-zone
            // rule belongs only to the resolving effect.
            "Effect"
                if rec.get("SetChosenNumber")
                    == Some("Count$ValidExile Card.YouOwn+IsRemembered$CardManaCost") =>
            {
                self.remembered_exile_discount(&rd, chain, triggered)
            }
            // D-1877. The trigger fixes the payer. Which creatures
            // and planeswalkers qualify is checked at declaration.
            "Effect"
                if kind == "DB"
                    && triggered
                    && rd.rec.get("RememberObjects") == Some("TriggeredPlayer")
                    && self.in_trigger
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && self.trig.is_player("TriggeredPlayer")
                    && chain.effects.is_empty()
                    && chain.targets.is_empty()
                    && rd.rec.get("StaticAbilities").is_some_and(|key| {
                        self.records
                            .iter()
                            .any(|(name, r)| name == key && r.get("Mode") == Some("CantAttack"))
                    }) =>
            {
                self.triggered_player_attack_limit(&rd)
            }
            "Effect" if rd.rec.get("ExileOnLost").is_some() => {
                let prevention = self.temporary_color_prevention(&rd);
                if prevention.is_none() {
                    self.block("Effect:unsupported prevention scope on player loss");
                }
                prevention
            }
            // D-1306. Keep the lifetime separate from the affected
            // player or permanent. Never infer it from leaving play.
            "Effect"
                if !self.in_spell
                    && self.permanent()
                    && !self.in_effect
                    && rd.rec.get("Duration") == Some("AsLongAsControl") =>
            {
                let effect = self.control_duration_rule(&rd, chain);
                if effect.is_none() {
                    self.block("Effect:duration AsLongAsControl");
                }
                effect
            }
            "Effect"
                if root
                    && !triggered
                    && kind == "AB"
                    && self.permanent()
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && chain.targets.is_empty()
                    && chain.effects.is_empty()
                    && rec.get("SubAbility").is_none()
                    && let Some(event) = rec.get("Triggers")
                    && let Some(search) = self.next_creature_search(event) =>
            {
                rd.get("Triggers");
                Some(search)
            }
            "Effect" => self.lasting_effect(&rd, chain, triggered),
            // CR 702.26b (D-108): "[target permanent] phases out", "all [permanents] phase
            // out" (Forge `PhasesEffect`: `Defined$`/targets, or `AllValid$` — one set, at
            // once). Phasing in or out by an effect (`PhaseInOrOut$`), "until …" without the
            // untap step (`WontPhaseInNormal$`, CR 610.4), "any number of" (`AnyNumber$`) and
            // remembering them are not read: named by the parameters left over.
            "Phases" => self.phase_out_group(&rd, chain, triggered),
            // CR 608.2d, 702.16. Colorless is not a color, and the
            // card-type choice includes every type in CR 205.2a.
            "Protection"
                if rec.get("Gains") == Some("Choice")
                    && (matches!(rec.get("Choices"), Some("AnyColor,colorless" | "CardType"))
                        || (rec.get("Choices") == Some("AnyColor,Artifact")
                            && self.oracle_says(
                                "protection from artifacts or from the color of your choice",
                            ))) =>
            {
                self.choose_protection(&rd, chain, link)
            }
            // CR 702.16, 611.2c (D-108): "[target creature] gains protection from [quality]
            // until end of turn" — a one-shot layer-6 effect giving the keyword, the set fixed
            // as it begins; "from the color of your choice": the color is chosen as it
            // resolves (Forge `ProtectEffect`, `ProtectAllEffect`).
            "Protection" | "ProtectionAll" => self.protection_effect(&rd, chain, triggered, api),
            // D-217. The keyword is chosen once, on resolution.
            "Pump" if rec.get("KWChoice").is_some() => self.pump_choice(&rd, chain, triggered),
            // A Pump can solely schedule a later sacrifice. Don't
            // generate an empty continuous change for that record.
            "Pump"
                if rec.get("AtEOT") == Some("Sacrifice")
                    && matches!(
                        rec.get("Defined"),
                        Some("Self" | "Targeted" | "ParentTarget")
                    )
                    && ["KW", "NumAtt", "NumDef", "ValidTgts"]
                        .iter()
                        .all(|k| rec.get(k).is_none()) =>
            {
                Some(Effect::Seq(Vec::new()))
            }
            // D-1024. ChooseCard can just announce the target
            // whose death the following delayed ability watches.
            "ChooseCard"
                if rec.head() == Some(("AB", "ChooseCard"))
                    && rec.get("ValidTgts").is_some()
                    && rec.params.iter().all(|(k, _)| {
                        matches!(k.as_str(), "AB" | "Cost" | "ValidTgts" | "SubAbility")
                            || TEXT_ONLY.contains(&k.as_str())
                    })
                    && rec.get("SubAbility").is_some_and(|name| {
                        self.records.iter().any(|(n, r)| {
                            n == name
                                && r.head() == Some(("DB", "DelayedTrigger"))
                                && r.get("Mode") == Some("ChangesZone")
                                && r.get("RememberObjects") == Some("Targeted")
                        })
                    }) =>
            {
                self.target(&rd, chain, false)?;
                Some(Effect::Seq(Vec::new()))
            }
            // A bare target used by the next instruction (D-114, D-133).
            "Pump" if self.carries_target(rec) => {
                self.target(&rd, chain, false)?;
                Some(Effect::Seq(Vec::new()))
            }
            // D-134: a rule about an object, never an ability it gains (CR 113.12).
            "Pump" | "PumpAll"
                if rec.get("KW")
                    == Some("HIDDEN This card doesn't untap during your next untap step.")
                    && rec.get("Duration") == Some("Permanent") =>
            {
                rd.get("KW");
                rd.get("Duration");
                self.doesnt_untap_next(&rd, chain, triggered, api, condition.as_ref())
            }
            // CR 614.10: skip the step itself, including phasing.
            "SkipPhase"
                if rd.rec.get("Step") == Some("Untap") && rd.rec.get("Defined") == Some("You") =>
            {
                self.skip_untap(&rd)
            }
            // D-171. Forge supplies a placeholder spell record for
            // sorceries whose only instruction is a cast trigger. Keep
            // the spell itself on the stack, with no resolution effects.
            "Pump"
                if found == "SP"
                    && rec.params.len() == 2
                    && rec.get("StackDescription") == Some("None")
                    && self.face.keywords.iter().any(|k| k == "Cascade") =>
            {
                rd.get("StackDescription");
                Some(Effect::Seq(Vec::new()))
            }
            // D-1814. CR 702.2 and 702.15. The spell itself deals
            // the damage. Its controller can choose a different mode.
            "Pump"
                if triggered
                    && self.trig.instant_or_sorcery
                    && rd.rec.get("PumpZone") == Some("Stack")
                    && rd.rec.get("Defined") == Some("TriggeredCard")
                    && rd.rec.get("KW").is_some_and(|s| s != "Rebound") =>
            {
                self.grant_stack_keyword(&rd)
            }
            // CR 702.88. One cast trigger grants the ability to
            // the spell that caused it, for as long as it remains.
            "Pump"
                if triggered
                    && self.trig.spell
                    && rd.rec.get("PumpZone") == Some("Stack")
                    && rd.rec.get("KW") == Some("Rebound")
                    && rd.rec.get("Defined") == Some("TriggeredCard") =>
            {
                self.rebound_for_triggered_spell(&rd)
            }
            "Pump" if rd.rec.get("KW") == Some("Embalm:CardManaCost") => {
                self.grant_embalm(&rd, chain, link)
            }
            "Pump" | "PumpAll" if rec.get("SharedKeywordsZone").is_some() => {
                self.share_keywords(&rd, api)
            }
            "Pump" | "PumpAll"
                if rd.rec.get("PumpZone") == Some("Graveyard")
                    && rd.rec.get("KW") == Some("Flashback") =>
            {
                self.grant_flashback(&rd, chain, api)
            }
            "PumpAll"
                if self.memory
                    && !root
                    && chain.noted_at == Some("Battlefield")
                    && matches!(chain.effects.as_slice(), [Effect::Note(inner)]
                    if matches!(inner.as_ref(), Effect::PutInto{what:ObjRef::LinkedCreatures,..}))
                    && rd.get("ValidCards") == Some("Card.IsRemembered")
                    && rd.get("Duration") == Some("Permanent") =>
            {
                self.pump_remembered(&rd, chain)
            }
            "PumpAll"
                if rd.rec.get("ValidCards")
                    == Some("Card.Self,Creature.sharesCreatureTypeWith+Other+YouCtrl")
                    && triggered
                    && self.permanent()
                    && !self.in_effect =>
            {
                self.pump_shared_type(&rd, chain)
            }
            "PumpAll"
                if rd
                    .rec
                    .get("ValidCards")
                    .and_then(|v| v.strip_prefix("Creature.YouCtrl+powerLE"))
                    .and_then(|n| self.face.svars.get(n))
                    .is_some_and(|v| v == "Targeted$CardPower") =>
            {
                self.pump_player_group(&rd, chain)
            }
            "Pump" | "PumpAll" => self.pump_effect(&rd, chain, triggered, api),
            "SacrificeAll" => self.sacrifice_all(&rd, chain, triggered),
            "Sacrifice" => self.sacrifice_effect(&rd, chain, triggered),
            "Discard" => self.discard_effect(&rd, chain, triggered),
            // CR 700.4, 707.9. Require the actual death, not just
            // a nonempty list of objects destroyed by the first link.
            // D-1563. A single declared defender supplies both
            // the target restriction and the token's destination.
            "CopyPermanent"
                if root
                    && triggered
                    && kind == "DB"
                    && self.trig.direct_attack == Some(Who::You)
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && chain.targets.is_empty()
                    && !self.memory
                    && rec.get("TokenAttacking") == Some("TriggeredAttackedTarget") =>
            {
                self.copy_attacking(&rd, chain)
            }
            "CopyPermanent" if rd.rec.get("Defined") == Some("RememberedLKI") => {
                self.destroy_and_copy(&rd, chain, &mut condition)
            }
            // CR 111.11. DefinedName refers to a printed card, not an
            // object. Library::build checks the definition and dependencies.
            "CopyPermanent" if rec.get("DefinedName").is_some() => self.copy_named_permanent(&rd),
            // "Create a token that's a copy of …" (docs/forge/effects.md §28).
            "CopyPermanent" => self.copy_permanent(&rd, chain, triggered, root),
            // CR 707.2, 608.2h. The triggering spell supplies
            // the model. Only the recipient is targeted.
            "Clone"
                if rd.rec.get("CloneTarget") == Some("Targeted")
                    && rd.rec.get("Defined") == Some("TriggeredCardLKICopy") =>
            {
                self.become_cast_spell(&rd, chain, link)
            }
            // D-1055. A single selected object supplies copiable
            // values to all recipients. The choice is not a target.
            "Clone"
                if rec
                    .get("CloneTarget")
                    .is_some_and(|s| s.starts_with("Valid ")) =>
            {
                self.clone_matching(&rd, chain, triggered, kind, root)
            }
            // D-1051. The parent supplies the object to change.
            // Each slot has its own restrictions, as with D-317.
            "Clone" if rd.rec.get("CloneTarget") == Some("ParentTarget") => {
                self.clone_parent_target(&rd, chain, triggered, kind, root)
            }
            "Clone"
                if root
                    && !triggered
                    && kind == "AB"
                    && self.from_zone == ActivationZone::Battlefield
                    && chain.targets.is_empty()
                    && rd.rec.get("Cost") == Some("X")
                    && rd.rec.get("ChoiceZone") == Some("Exile")
                    && rd.rec.get("Choices") == Some("Card.Creature+ExiledWithSource+cmcEQX")
                    && rd.rec.get("SubAbility").is_none()
                    && self.svar("X") == Some("Count$xPaid") =>
            {
                self.become_linked_creature(&rd)
            }
            "Clone" => self.clone_effect(&rd, chain, triggered, root),
            "Attach" => self.attach(&rd, chain, triggered, targets_before),
            // D-115: "each player …", "for each opponent, …".
            "RepeatEach" => self.repeat_each(&rd, chain, triggered),
            // "Forget them" as the chain's last link (`ClearRemembered$ True`): the end of
            // the resolution forgets anyway (D-069).
            "Cleanup" if self.memory => {
                rd.get("ClearRemembered");
                Some(Effect::Seq(Vec::new()))
            }
            other => {
                self.block(format!("api:{other}"));
                return None;
            }
        }?;
        // D-985. Optional applies to this link alone. It cannot
        // turn a required target into an optional target.
        let out = if triggered
            && kind == "DB"
            && rd.rec.get("AtEOT").is_none()
            && rd.rec.get("Optional") == Some("True")
            && match (api, &out) {
                (
                    "PutCounter",
                    Effect::PutCounters {
                        what: ObjRef::Target(_) | ObjRef::This,
                        count: Amount::Fixed(1..),
                        ..
                    },
                ) => {
                    chain.groups.is_empty()
                        && chain.fresh_group.is_none()
                        && rec.get("TargetMin").unwrap_or("1") == "1"
                        && rec.get("TargetMax").unwrap_or("1") == "1"
                }
                (
                    "Pump",
                    Effect::ApplyAll {
                        until_end_of_turn: true,
                        ..
                    },
                ) => rec.get("Defined").is_some_and(|f| f.starts_with("Valid ")),
                _ => false,
            } {
            rd.get("Optional");
            Effect::May(Box::new(out))
        } else {
            out
        };
        // D-118: `AtEOT$` — "[…]. Sacrifice it at the beginning of the next end step." (a
        // copy's own is read in its arm).
        let out = if api == "CopyPermanent" || rd.rec.get("AtEOT").is_none() {
            out
        } else {
            self.eot_rider(&rd, chain, api, out)?
        };
        if root
            && self.memory
            && rd.rec.get("ForgetOtherTargets").is_some()
            && matches!(
                out,
                Effect::Exile {
                    what: ObjRef::Target(0)
                }
            )
            && chain.targets.len() == 1
            && chain.groups.is_empty()
            && self.local_exile_return(rd.rec)
        {
            // A single target. No other targets can be remembered.
            rd.get("ForgetOtherTargets");
        }
        if root
            && self.memory
            && matches!(out, Effect::Exile { what: ObjRef::This })
            && self.granted_self_return(rec)
        {
            // This activation begins with an empty set.
            rd.get("ForgetOtherRemembered");
        }
        // D-822. Memory is local to a single chain. A hand
        // choice starts empty. A final return reads the
        // selected cards before clearing the old group and
        // never consults it again.
        if api == "ChangeZone"
            && self.memory
            && !self.in_delayed
            && !self.in_effect
            && rec.get("ForgetOtherRemembered") == Some("True")
            && rec.get("Destination") == Some("Battlefield")
        {
            let fresh = root
                && chain.noted_at.is_none()
                && rec.get("Origin") == Some("Hand")
                && rec.get("RememberChanged") == Some("True")
                && matches!(
                    &out,
                    Effect::ChooseCards {
                        from: CardZone::Hand,
                        who: PlayerRef::You,
                        by: Picker::Owner,
                        must: false,
                        count: Amount::Fixed(1),
                        ..
                    }
                );
            let last = !root
                && chain.noted_at == Some("Exile")
                && rec.get("Origin") == Some("Exile")
                && rec.get("Defined") == Some("Remembered")
                && rec.get("Transformed") == Some("True")
                && !REMEMBER.iter().any(|k| rec.get(k).is_some())
                && rec
                    .get("SubAbility")
                    .and_then(|n| self.sub(n))
                    .is_some_and(|clear| {
                        require_fields(clear, &[("DB", "Cleanup"), ("ClearRemembered", "True")])
                            .is_some()
                    });
            // D-1245. Consume this ability's exiled source, then
            // remember only the permanent that actually returned.
            // An explicit replacement of the local set is required.
            let replaced = !root
                && self.in_trigger
                && chain.noted_at == Some("Exile")
                && rec.get("Origin") == Some("Exile")
                && rec.get("Defined") == Some("Remembered")
                && rec.get("RememberChanged") == Some("True")
                && matches!(chain.effects.as_slice(),[Effect::Note(moved)]
                    if matches!(moved.as_ref(),Effect::Exile { what:ObjRef::This }))
                && matches!(
                    out,
                    Effect::PutInto {
                        what: ObjRef::Noted,
                        transformed: true,
                        to: CardDest::Battlefield { .. },
                        ..
                    }
                );
            if replaced {
                chain.noted_at = None;
            }
            if fresh || last || replaced {
                rd.get("ForgetOtherRemembered");
            }
        }
        // What this link remembers (D-069): only in a chain that forgets at its end.
        let remembers = self.memory && {
            let keys: &[&str] = match api {
                "ChangeZone" if root && chain.targets.len() > targets_before => {
                    &["RememberChanged", "RememberLKI", "RememberTargets"]
                }
                "ChangeZone" => &["RememberChanged", "RememberLKI"],
                "Dig"
                    if matches!(
                        out,
                        Effect::Dig {
                            note_revealed: true,
                            ..
                        }
                    ) =>
                {
                    &["RememberRevealed"]
                }
                "Dig" => &["RememberChanged"],
                // CR 400.7. This local chain follows only the found
                // cards that reached exile. The rest stay in the library.
                "DigUntil"
                    if rec.get("RememberFound") == Some("True")
                        && matches!(
                            out,
                            Effect::DigUntil {
                                found_to: CardDest::Exile,
                                rest_to: CardDest::LibraryBottom | CardDest::LibraryTop,
                                on_decline: None,
                                ..
                            }
                        ) =>
                {
                    &["RememberFound"]
                }
                // D-1885. Only carry the exiled cards to the delayed
                // trigger. The crew history itself is on the old objects.
                "ChangeZoneAll"
                    if root
                        && triggered
                        && rec.get("ChangeType") == Some("Creature.CrewedThisTurn")
                        && rec.get("Origin") == Some("Battlefield")
                        && rec.get("Destination") == Some("Exile")
                        && rec.get("SubAbility").is_some_and(|name| {
                            self.records.iter().any(|(n, r)| {
                                n == name
                                    && r.head() == Some(("DB", "DelayedTrigger"))
                                    && r.get("RememberObjects") == Some("RememberedLKI")
                            })
                        }) =>
                {
                    &["RememberLKI"]
                }
                "ChangeZoneAll" => &["RememberChanged"],
                "Destroy"
                    if root
                        && matches!(
                            out,
                            Effect::Destroy {
                                what: ObjRef::Target(0)
                            }
                        )
                        && chain.groups.is_empty()
                        && chain.targets.len() == 1 =>
                {
                    if rec.get("RememberDestroyed") == Some("True")
                        && rec.get("RememberLKI").is_none()
                        && rec.get("SubAbility").is_some_and(|key| {
                            self.records.iter().any(|(name, next)| {
                                name == key && next.get("ConditionDefined") == Some("RememberedLKI")
                            })
                        })
                    {
                        &["RememberDestroyed"]
                    } else {
                        &["RememberLKI"]
                    }
                }
                "DestroyAll" => &["RememberDestroyed"],
                "Sacrifice" | "SacrificeAll" => &["RememberSacrificed"],
                "Token" => &["RememberTokens"],
                // CR 603.7c, 614.6. Preserve the actual attacking
                // token group across a subsequent grant of energy.
                "CopyPermanent"
                    if root
                        && triggered
                        && self.trig.it_is_this
                        && self.trig.it.contains(&"TriggeredAttacker")
                        && rec.get("RememberTokens") == Some("True")
                        && rec.get("ValidTgts") == Some("Creature.!token+YouCtrl+Other")
                        && rec.get("TargetMin") == Some("0")
                        && rec.get("TargetMax") == Some("1")
                        && crate::validation::links::attacking_copy(&out) =>
                {
                    &["RememberTokens"]
                }
                // D-1386. Record the resulting copy tokens only after
                // creation, so a later animation cannot change entry.
                "CopyPermanent"
                    if root
                        && triggered
                        && self.trig.entered
                        && rec.get("Defined") == Some("TriggeredCardLKICopy")
                        && rec.get("RememberTokens") == Some("True")
                        && matches!(
                            out,
                            Effect::CopyPermanent {
                                what: CopyWhat::Obj(ObjRef::Triggering),
                                ..
                            }
                        ) =>
                {
                    &["RememberTokens"]
                }
                "PutCounter"
                    if matches!(
                        out,
                        Effect::ChooseCounterRecipient {
                            optional: false,
                            ..
                        } | Effect::Bolster(_)
                    ) && rd.rec.get("RememberCards") == Some("True") =>
                {
                    &["RememberCards"]
                }
                // CR 701.47c: only the chosen Army, even with zero counters.
                "Amass" if rd.rec.get("RememberAmass") == Some("True") => &["RememberAmass"],
                "Surveil"
                    if root
                        && matches!(
                            out,
                            Effect::Surveil {
                                who: PlayerRef::You,
                                ..
                            }
                        )
                        && rec.get("RememberMoved") == Some("True") =>
                {
                    &["RememberMoved"]
                }
                "Mill" => &["RememberMilled"],
                "Discard" => &["RememberDiscarded"],
                _ => &[],
            };
            // (Forge tests these for presence.)
            keys.iter().filter(|k| rd.get(k).is_some()).count() > 0
        };
        if remembers
            && root
            && kind == "SP"
            && api == "Dig"
            && rec.get("Imprint") == Some("True")
            && self.duplicate_exile_record(rec).is_some()
        {
            rd.get("Imprint");
        }
        // CR 700.4, 704.4. D-255 follows the target even if
        // damage is prevented. D-1098 explicitly follows only
        // the actual damage recipients after all replacements.
        let out = if api == "DamageAll"
            && root
            && self.in_spell
            && !triggered
            && chain.targets.is_empty()
            && !remembers
            && rec.get("ReplaceDyingDefined").is_some()
        {
            let Some(creature_only) = self.group_death_scope(&rd, &out) else {
                self.block("DamageAll:unsupported replacement for damaged permanents");
                return None;
            };
            self.exile_on_death(
                Effect::Note(Box::new(out)),
                Replaces::RememberedDamagedDies { creature_only },
                ObjRef::Noted,
            )?
        } else if matches!(api, "DealDamage" | "Pump" | "Fight")
            && let Some(defined) = rd.get("ReplaceDyingDefined")
        {
            let actual = api == "DealDamage"
                && root
                && self.memory
                && !self.in_effect
                && !self.in_delayed
                && !triggered
                && chain.effects.is_empty()
                && targets_before == 0
                && matches!(defined, "Remembered" | "Remembered.Creature")
                && matches!(
                    out,
                    Effect::DealDamage {
                        by: DamageBy::This,
                        to: TargetRef::Target(0),
                        ..
                    }
                )
                && rd.get("RememberDamaged") == Some("True");
            let valid = match defined {
                _ if actual => true,
                "Targeted" if targets_before == 0 => {
                    chain.refers_to_targets.set(true);
                    true
                }
                "ThisTargetedCard" => true,
                "ThisTargetedCard.Creature" => rec.get("ValidTgts") == Some("Creature"),
                _ => false,
            };
            // D-2481. A single optional fight target is still slot
            // zero. With no target neither instruction finds an object.
            // A missing first fighter prevents only the fight (CR 701.14b).
            let optional_fight = defined == "Targeted"
                && matches!(
                    out,
                    Effect::Fight {
                        first: ObjRef::This | ObjRef::Triggering,
                        second: ObjRef::Target(0)
                    }
                )
                && chain
                    .targets
                    .first()
                    .is_some_and(TargetFilter::requires_creature)
                && chain.fresh_group == Some((0, 1))
                && matches!(
                    chain.groups.as_slice(),
                    [card_model::TargetGroup {
                        first: 0,
                        count: 1,
                        min: 0,
                        variable: None,
                        division: None,
                        pair: None,
                        one_graveyard: false,
                    }]
                );
            if !valid
                || chain.targets.len() != targets_before + 1
                || chain.fresh_group.is_some() && !optional_fight
                || !(matches!(
                    chain.targets[targets_before],
                    TargetFilter::Creature | TargetFilter::Permanent(_)
                ) || actual && chain.targets[targets_before] == TargetFilter::AnyTarget)
                || !matches!(rd.get("ReplaceDyingZone"), None | Some("Exile"))
                || remembers
            {
                self.block(format!("{api}:ReplaceDyingDefined {}", shape(defined)));
                return None;
            }
            let (first, replaces, about) = if actual {
                (
                    Effect::Note(Box::new(out)),
                    Replaces::RememberedDamagedDies {
                        creature_only: defined == "Remembered.Creature",
                    },
                    ObjRef::Noted,
                )
            } else {
                (
                    out,
                    Replaces::RememberedDies,
                    ObjRef::Target(targets_before as u8),
                )
            };
            self.exile_on_death(first, replaces, about)?
        } else {
            out
        };
        // CR 601.2d. Only one direct, fixed instruction on this very
        // group can be split. In particular, Choices$ (no targets) is a
        // different decision made on resolution.
        let out = if !matches!(
            out,
            Effect::DistributeDepartedCounters(_) | Effect::DistributeCounters { .. }
        ) && let Some(text) = rd.get("DividedAsYouChoose")
        {
            let kind = match (&out, api) {
                (Effect::DealDamage { .. }, "DealDamage") => Some(DivisionKind::Damage),
                (Effect::PreventNext { .. }, "PreventDamage") => Some(DivisionKind::Prevention),
                (Effect::PutCounters { kind, .. }, "PutCounter") => {
                    Some(DivisionKind::Counters(*kind))
                }
                _ => None,
            };
            if let Some((first, count)) = chain.fresh_group.take()
                && count > 1
                && let Some(kind) = kind
                && let Ok(total) = text.parse::<u32>()
                && total >= u32::from(count)
                && out == kind.share(first, total)
            {
                let group = chain.groups.last_mut().expect("fresh target group");
                group.division = Some(Division {
                    kind,
                    total,
                    double_at_x: None,
                });
                Effect::Divide { first }
            } else {
                self.block(format!("param:{api}.DividedAsYouChoose"));
                return None;
            }
        } else {
            out
        };
        // CR 603.3d, 603.5. A single targeted damage
        // instruction can be optional on resolution. Announce
        // the target before offering the choice.
        let out = if api == "DealDamage"
            && triggered
            && !self.optional_trigger
            && rd.rec.get("OptionalDecider") == Some("You")
            && rd.rec.get("SubAbility").is_none()
            && unless == (None, None, false)
            && targets_before == 0
            && chain.targets.len() == 1
            && chain.groups.is_empty()
            && matches!(out, Effect::DealDamage { .. })
        {
            rd.get("OptionalDecider");
            Effect::May(Box::new(out))
        } else if api == "DealDamage"
            && !root
            && !triggered
            && kind == "DB"
            && rd.rec.get("OptionalDecider") == Some("TargetedController")
            && rd.rec.get("Defined") == Some("Targeted")
            && rd.rec.get("SubAbility").is_none()
            && unless == (None, None, false)
            && targets_before == 1
            && chain.targets == [TargetFilter::Creature]
            && chain.groups.is_empty()
            && matches!(
                out,
                Effect::DealDamage {
                    to: TargetRef::Target(0),
                    by: DamageBy::This,
                    amount: Amount::Fixed(_)
                }
            )
        {
            // CR 608.2d. The target's controller chooses only this
            // instruction. The original source deals the damage.
            rd.get("OptionalDecider");
            Effect::PlayerMay {
                who: PlayerRef::ControllerOf(0),
                effect: Box::new(out),
            }
        } else {
            out
        };
        rd.finish(&mut self.blockers);
        // One "target" word with several targets: the instruction is done to each of
        // them, at the same time. Only for instructions that are one event each.
        let out = match chain.fresh_group.take() {
            Some((0, 1))
                if api == "GainControl"
                    && matches!(
                        chain.groups.last().and_then(|g| g.variable),
                        Some(card_model::VariableTargets::PerOpponent { .. })
                    )
                    && matches!(out, Effect::Seq(_)) =>
            {
                let Effect::Seq(parts) = out else {
                    unreachable!()
                };
                // CR 608.2b–c. Finish one instruction for every target
                // before continuing to the next instruction.
                // D-1413. The chain processes this untargeted
                // continuation once, after the entire group.
                if rd.rec.get("SubAbility").is_some_and(|name| {
                    self.sub(name).and_then(|r| require_fields(r,&[("DB","RingTemptsYou")])).is_none()
                }) || !parts.iter().all(Effect::per_target_instruction)
                {
                    self.block("GainControl:additional per-opponent instructions");
                    return None;
                }
                Effect::Seq(
                    parts
                        .into_iter()
                        .map(|e| Effect::EachTarget(Box::new(e)))
                        .collect(),
                )
            }
            // CR 701.12c. The pair participates in a single exchange.
            Some((0,2)) if out == Effect::ExchangeLifeTotals(card_model::LifeExchange::Players) => out,
            // The controller orders this group together on resolution.
            Some((0, 1)) if out==Effect::CopyTargetedSpells => out,
            Some((0, 1)) if out.controlled_return_entry().is_some()
                && chain.groups.last().and_then(|g|g.variable)==Some(card_model::VariableTargets::PerPlayer)
                && chain.targets==[TargetFilter::graveyard_creature()] => {
                Effect::EachTarget(Box::new(out))
            }
            Some((0, 1)) if out.controlled_target_return()
                && self.optional_trigger && self.trig.entered
                && chain.groups.last().and_then(|g|g.variable)==Some(card_model::VariableTargets::PerOpponent{required:false})
                && rec.get("ValidTgts")==Some("Creature.OppCtrl")
                && rec.get("SubAbility").is_none()
                && self.oracle_says("for each opponent, you may put up to one target creature card from that player's graveyard") => {
                // D-845. Resolve the optional decision per target.
                Effect::EachTarget(Box::new(Effect::May(Box::new(out))))
            }
            Some((0, 1)) if chain.groups.last().is_some_and(|g| g.variable.is_some()) => {
                if !out.per_target_instruction()
                    || (matches!(out, Effect::Draw { .. }) && (
                        chain.groups.last().and_then(|g|g.variable) != Some(card_model::VariableTargets::AnyNumber)
                        || !matches!(chain.targets.as_slice(),[TargetFilter::Player])
                        || rd.rec.get("SubAbility").is_some()))
                    // Per-opponent reanimation needs separate optional
                    // choices. The aggregate limit path builds its own mode.
                    || matches!(out, Effect::PutInto {to:CardDest::Battlefield { .. },..})
                    || (matches!(out, Effect::PutInto { .. })
                        && !match chain.groups.last().and_then(|g| g.variable) {
                            Some(card_model::VariableTargets::PerOpponent { .. }) => !out.grouped_library_target(),
                            Some(card_model::VariableTargets::AnyNumber) => out.grouped_library_target()
                                && matches!(chain.targets.as_slice(), [TargetFilter::CardInGraveyard {whose:Who::You,..}]),
                            _ => false
                        })
                {
                    self.block(format!("targets:variable group for {api}"));
                    return None;
                }
                Effect::EachTarget(Box::new(out))
            }
            Some((first, count)) if count > 1 => {
                // "If you do, return the chosen cards": the condition is counted once (as the
                // instruction is reached, D-069), then each target's instruction, together.
                let (test, out) = match out {
                    Effect::If { test, then } => (Some(test), *then),
                    out => (None, out),
                };
                let single = matches!(
                    out,
                    // D-113: zone moves of each target, one event (CR 608.2b: each target is
                    // judged on its own; the cards that move, move at once). D-1033:
                    // owners privately order grouped cards in their libraries.
                    Effect::PutInto { to, shuffle, .. }
                        if shuffle || !matches!(to, CardDest::LibraryTop | CardDest::LibraryBottom)
                            || matches!(rec.get("Origin"), Some("Battlefield" | "Graveyard"))
                ) || matches!(
                    out,
                    Effect::ReturnToBattlefield { .. }
                        | Effect::Lasting { .. }
                        | Effect::PreventNext { .. }
                        | Effect::PreventNextCounted { .. }
                        | Effect::DealDamage { .. }
                        | Effect::Destroy { .. }
                        | Effect::Airbend { .. }
                        | Effect::Exile { .. }
                        | Effect::ExileUntilSourceLeaves { .. }
                        | Effect::ReturnToHand { .. }
                        | Effect::Tap { .. }
                        | Effect::Untap { .. }
                        | Effect::PutCounters { .. }
                        | Effect::DoubleCounters { .. }
                        | Effect::Goad { .. }
                        | Effect::Apply { .. }
                        | Effect::GainLife { .. }
                        | Effect::LoseLife { .. }
                        | Effect::Draw { .. }
                        | Effect::Mill { .. }
                );
                let copies: Option<Vec<Effect>> = (0..count)
                    .map(|j| Self::retarget(&out, first, first + j))
                    .collect();
                match copies {
                    Some(copies) if single && copies[0] != copies[1] => match test {
                        Some(test) => Effect::If {
                            test,
                            then: Box::new(Effect::Together(copies)),
                        },
                        None => Effect::Together(copies),
                    },
                    _ => {
                        self.block(format!("targets:several for {api}"));
                        return None;
                    }
                }
            }
            _ => out,
        };
        // D-119: the object a condition of this link is about, now that its targets are known.
        let condition = match (condition, self.pending_is.take()) {
            // D-1447. Test the returned permanent as it is now, not
            // the card as it was in the graveyard.
            (
                Some(Condition::Is {
                    matches,
                    negated: false,
                    ..
                }),
                Some("Targeted"),
            ) if chain.target_moved == Some((0, "Battlefield"))
                && chain.groups.is_empty()
                && matches!(
                    chain.effects.as_slice(),
                    [Effect::ReturnToBattlefield {
                        what: ObjRef::Target(0)
                    }]
                )
                && matches!(
                    chain.targets.as_slice(),
                    [TargetFilter::CardInGraveyard { .. }]
                )
                && matches!(matches.as_slice(),[s] if s.subtypes.len()==1
                        && *s==(Selector{subtypes:s.subtypes.clone(),..Selector::default()})) =>
            {
                Some(Condition::Is {
                    what: self.moved_target(chain)?,
                    matches,
                    negated: false,
                })
            }
            (
                Some(Condition::Is {
                    matches, negated, ..
                }),
                Some(name),
            ) => Some(Condition::Is {
                what: self.object_condition(
                    name,
                    chain,
                    triggered,
                    targets_before,
                    moved_before && !self.past_target(chain, name, &matches, negated),
                )?,
                matches,
                negated,
            }),
            (
                Some(test @ (Condition::TargetAtMost { .. } | Condition::ControlExceptTarget(_))),
                _,
            ) => {
                // The expression means the chain's one object target.
                self.object_condition("Targeted", chain, triggered, targets_before, moved_before)?;
                if let Condition::TargetAtMost {
                    what: Measure::Power | Measure::Toughness,
                    ..
                } = test
                {
                    let creature = match &chain.targets[0] {
                        TargetFilter::Creature => true,
                        TargetFilter::Permanent(sels) if !sels.is_empty() => sels.iter().all(|s| {
                            s.types == [CardType::Creature]
                                || s.all_types.contains(&CardType::Creature)
                        }),
                        _ => false,
                    };
                    if !creature {
                        self.block("condition:power or toughness of a noncreature target");
                        return None;
                    }
                }
                Some(test)
            }
            (c, _) => c,
        };
        let out = if remembers {
            let changed = matches!(api, "ChangeZone" | "Dig")
                && chain.effects.is_empty()
                && rd.rec.get("RememberChanged") == Some("True")
                && rd.rec.get("RememberLKI").is_none()
                && rd.rec.get("RememberTargets").is_none();
            chain.changed_to_exile = changed && noted_zone(&out) == Some("Exile");
            chain.changed_to_hand = changed
                && api == "ChangeZone"
                && rd.rec.get("Origin") == Some("Battlefield")
                && noted_zone(&out) == Some("Hand");
            if matches!(out, Effect::ExileUntilSourceLeaves { .. }) && !chain.changed_to_exile {
                self.block("remember:temporary exile needs RememberChanged");
                return None;
            }
            chain.remembered_graveyard_target = api == "ChangeZone"
                && chain.effects.is_empty()
                && rd.rec.get("RememberTargets") == Some("True")
                && rd.rec.get("Origin") == Some("Graveyard")
                && rd.rec.get("Destination") == Some("Hand")
                && matches!(
                    out,
                    Effect::ReturnToHand {
                        what: ObjRef::Target(0)
                    }
                )
                && matches!(
                    chain.targets.as_slice(),
                    [TargetFilter::CardInGraveyard { .. }]
                )
                && chain.groups.is_empty();
            chain.returned_permanent = api == "ChangeZone"
                && chain.effects.is_empty()
                && rd.rec.get("RememberLKI") == Some("True")
                && rd.rec.get("Origin") == Some("Battlefield")
                && rd.rec.get("Destination") == Some("Hand")
                && matches!(
                    out,
                    Effect::ReturnToHand {
                        what: ObjRef::Target(0)
                    } | Effect::ChooseCards {
                        from: CardZone::Battlefield,
                        to: CardDest::Hand,
                        count: Amount::Fixed(1),
                        must: true,
                        ..
                    }
                );
            self.note(out, api, chain)?
        } else {
            // A move of "those cards" takes them where it puts them.
            if let Some(at) = noted_moved(&out) {
                chain.noted_at = Some(at);
            }
            out
        };
        let (Some(price), payer, switched) = unless else {
            return Some(
                [condition, turn]
                    .into_iter()
                    .flatten()
                    .fold(out, |then, test| Effect::If {
                        test,
                        then: Box::new(then),
                    }),
            );
        };
        // D-2741. The quantity refers to the one announced target.
        // Pay during resolution, after applying the energy gain.
        if price == "PayEnergy<X>" && api == "GainControl" {
            if self.in_spell
                && !triggered
                && !self.has_x_cost
                && kind == "DB"
                && !root
                && payer == Some("You")
                && rd.rec.get("UnlessSwitched") == Some("True")
                && rd.rec.get("SubAbility").is_none()
                && condition.is_none()
                && turn.is_none()
                && targets_before == 0
                && chain.groups.is_empty()
                && matches!(
                    chain.targets.as_slice(),
                    [TargetFilter::Permanent(_) | TargetFilter::Creature]
                )
                && let [gain] = chain.effects.as_slice()
                && out.control_after_energy(gain)
                && self.svar("X") == Some("Targeted$CardManaCost")
            {
                return Some(Effect::PayTargetEnergy(Box::new(out)));
            }
            self.block("unless:unsupported target-based energy payment for control");
            return None;
        }
        // CR 118.12. Every player gets a separate opportunity to
        // counter this spell as the cast trigger resolves.
        if self.trig.cast_this
            && triggered
            && payer == Some("Player")
            && rd.rec.get("UnlessSwitched") == Some("True")
            && matches!(
                out,
                Effect::CounterIt {
                    what: ObjRef::Triggering
                }
            )
            && rd.rec.get("SubAbility").is_none()
            && condition.is_none()
            && turn.is_none()
            && chain.targets.is_empty()
        {
            let cost = if price == "LifeTotalHalfUp" {
                Cost {
                    life_by: Some(card_model::LifePrice::HalfRoundedUp),
                    ..Default::default()
                }
            } else {
                self.resolution_cost(price)?
            };
            if !cost.counter_offer() {
                self.block("unless:unsupported payment to counter this spell");
                return None;
            }
            return Some(Effect::Pay {
                who: PlayerRef::Each,
                cost,
                paid: Box::new(out),
                unpaid: Box::new(Effect::Seq(Vec::new())),
            });
        }
        // D-1512. The permanent found by this search is the only
        // object the optional untap can refer to after shuffling.
        if let Some(name) = price
            .strip_prefix("Behold<1/")
            .and_then(|rest| rest.strip_suffix('>'))
        {
            if let Some(kind) = card_model::CreatureType::named(name)
                && !triggered
                && !self.in_effect
                && !self.in_delayed
                && payer == Some("You")
                && rd.rec.get("UnlessSwitched") == Some("True")
                && condition.is_none()
                && turn.is_none()
                && chain.targets.is_empty()
                && matches!(
                    out,
                    Effect::Untap {
                        what: ObjRef::Noted
                    }
                )
                && matches!(chain.effects.as_slice(),[Effect::Note(first)]
                    if matches!(first.as_ref(),Effect::ChooseCards{
                        who:PlayerRef::You,from:CardZone::Library,
                        to:CardDest::Battlefield{tapped:true},count:Amount::Fixed(1),shuffle:true,cards,..
                    } if matches!(cards.as_slice(),[card] if card.types==[CardType::Land])))
            {
                return Some(Effect::BeholdUntapFound(kind));
            }
            self.block("unless:unsupported behold action");
            return None;
        }
        // D-388. The entrant is already identified. An optional
        // tap of it is a single cost, with no target or selection.
        if matches!(
            price,
            "tapXType<1/Card.TriggeredCard/that card>" | "tapXType<1/Card.TriggeredCard>"
        ) {
            if !triggered
                || !self.trig.entered
                || self.trig.it_is_this
                || switched
                || payer != Some("TriggeredCardLKIController")
                || condition.is_some()
                || turn.is_some()
                || self.optional_trigger
                || rd.rec.get("SubAbility").is_some()
                || !chain.targets.is_empty()
                || !matches!(
                    out,
                    Effect::GainLife {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(_)
                    } | Effect::CreateToken {
                        who: PlayerRef::You,
                        count: Amount::Fixed(_),
                        ..
                    }
                )
            {
                self.block("unless:unsupported tap of an entrant");
                return None;
            }
            return Some(Effect::UnlessTapEntrant(Box::new(out)));
        }
        // CR 118.12. A switched unless-cost applies to this link only.
        // The optional draw itself is also inside the link's condition.
        if let Some(n) = draw_price(price) {
            if payer != Some("You") || rd.rec.get("UnlessSwitched") != Some("True") {
                self.block("unless:draw payer or polarity");
                return None;
            }
            let draw = may_draw_then(self.amount(n, chain)?, out);
            return Some(match condition {
                None => draw,
                Some(test) => Effect::If {
                    test,
                    then: Box::new(draw),
                },
            });
        }
        // "Unless [they] pay {X}, where X is …" (CR 118.12, 107.3): the cost is {X}, with X
        // worked out as this instruction is reached (the chain's X).
        // CR 608.2h. Forge can name this variable Y. Use the
        // same bound amount and never substitute an unrelated X.
        let cost = if self.in_spell
            && !triggered
            && self.has_x_cost
            && !switched
            && payer == Some("TargetedController")
            && chain.x.is_none()
            && chain.effects.is_empty()
            && chain.targets == [TargetFilter::Spell]
            && matches!(
                out,
                Effect::Counter {
                    what: TargetRef::Target(0)
                }
            )
            && self
                .face
                .svars
                .get(price)
                .is_some_and(|v| v == "SVar$X/Twice")
            && self.oracle_says("pays twice {x}")
        {
            // CR 107.3i. Both symbols consume the X announced for
            // the spell. The target’s controller pays once.
            self.svar(price)?;
            if self.svar("X")? != "Count$xPaid" {
                self.block("unless:twice X requires announced spell X");
                return None;
            }
            Cost {
                mana: Some(ManaCost {
                    symbols: vec![card_model::ManaSymbol::X; 2],
                }),
                ..Cost::default()
            }
        } else if matches!(price, "X" | "Y") && self.face.svars.contains_key(price) {
            let mut amount = self.amount(price, chain);
            // D-2512. X reads the single self-sacrifice already paid for
            // this activation. It is independent of the spell's controller.
            if amount == Some(Amount::SacrificedPower)
                && !triggered
                && !switched
                && !self.has_x_cost
                && chain.x.is_none()
                && chain.effects.is_empty()
                && payer.is_none()
                && rd.rec.head() == Some(("AB", "Counter"))
                && rd.rec.get("Cost") == Some("Sac<1/CARDNAME>")
                && rd.rec.get("SubAbility").is_none()
                && matches!(
                    out,
                    Effect::Counter {
                        what: TargetRef::Target(0)
                    }
                )
            {
                chain.x = Some((price.to_string(), Amount::SacrificedPower));
                chain.x_at = 0;
                amount = Some(Amount::X);
            }
            // D-1707. Compute the event player's hand size now, before
            // that player is offered an optional mana payment.
            if let Some(a @ Amount::HandOf(PlayerRef::TriggeringPlayer)) = &amount
                && triggered
                && payer == Some("TriggeredPlayer")
                && !switched
                && !self.has_x_cost
                && chain.x.is_none()
                && chain.effects.is_empty()
                && rd.rec.get("SubAbility").is_none()
                && matches!(out, Effect::CombatLasting { about: None, .. })
            {
                chain.x = Some((price.to_string(), a.clone()));
                chain.x_at = 0;
                amount = Some(Amount::X);
            }
            match amount {
                Some(Amount::X) => Cost {
                    mana: Some(ManaCost {
                        symbols: vec![card_model::ManaSymbol::X],
                    }),
                    ..Cost::default()
                },
                Some(_) => {
                    self.block("unless:cost X of something else");
                    return None;
                }
                None => return None,
            }
        } else {
            self.resolution_cost(price)?
        };
        if cost == Cost::default() || cost.discard_self || cost.exile_self {
            self.block("unless:cost");
            return None;
        }
        // Who pays: Forge's default is the controller of this instruction's target.
        let own_target =
            (chain.targets.len() == targets_before + 1).then_some(targets_before as u8);
        let who = match (payer, own_target) {
            (None | Some("TargetedController" | "ThisTargetedController"), Some(slot)) => {
                // Forge has no controller for a player or a card in a graveyard.
                if !matches!(
                    chain.targets[slot as usize],
                    TargetFilter::AnyTarget
                        | TargetFilter::Creature
                        | TargetFilter::Permanent(_)
                        | TargetFilter::Spell
                        | TargetFilter::SpellMatching(_)
                        | TargetFilter::OnStack {
                            abilities: false,
                            ..
                        }
                ) {
                    self.block("unless:payer of a player or card");
                    return None;
                }
                PlayerRef::ControllerOf(slot)
            }
            (None, None) => {
                self.block("unless:payer without a target");
                return None;
            }
            // The controller of the chain's target, the player the event happened to, the
            // controller of its object, you.
            (Some(name), _) => self.one_player(name, chain, triggered, "unless:payer ")?,
        };
        if (cost.tap || cost.sacrifice_self) && who != PlayerRef::You {
            self.block("unless:cost uses the source");
            return None;
        }
        let nothing = Box::new(Effect::Seq(Vec::new()));
        let out = if switched {
            // "[They] may pay …. If they do, [this]."
            Effect::Pay {
                who,
                cost,
                paid: Box::new(out),
                unpaid: nothing,
            }
        } else {
            Effect::Pay {
                who,
                cost,
                paid: nothing,
                unpaid: Box::new(out),
            }
        };
        Some(match condition {
            None => out,
            Some(test) => Effect::If {
                test,
                then: Box::new(out),
            },
        })
    }

    /// D-118: `Adapt$ N` — CR 701.46a: "If this permanent has no +1/+1 counters on it, put N
    /// +1/+1 counters on it" (the condition counted as the instruction is reached) — and
    /// `Support$ N` — CR 701.41a: "Put a +1/+1 counter on each of up to N other target
    /// creatures" ("other" for a permanent — whatever it is when the ability goes on the stack —;
    /// on an instant or sorcery spell, any target creatures).
    fn counter_keyword(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        for key in [
            "Monstrosity",
            "Bolster",
            "TriggeredCounterMap",
            "SharedKeywords",
            "Choices",
            "CounterNum",
            "Defined",
            "ValidTgts",
            "TargetMin",
            "TargetMax",
            "DividedAsYouChoose",
            "UpTo",
        ] {
            if rd.rec.get(key).is_some() {
                self.block(format!("PutCounter:{key}"));
                return None;
            }
        }
        if rd.rec.get("Adapt").is_some() == rd.rec.get("Support").is_some() {
            self.block("PutCounter:Adapt with Support");
            return None;
        }
        if self.granting > 0 || self.in_effect {
            self.block("PutCounter:keyword action given to another object");
            return None;
        }
        if let Some(n) = rd.get("Adapt") {
            // (A permanent's: "this permanent" is on the battlefield.)
            if self.in_spell {
                self.block("PutCounter:Adapt on a spell");
                return None;
            }
            let Some(n) = n.parse::<u32>().ok().filter(|n| *n > 0) else {
                self.block("PutCounter:Adapt amount");
                return None;
            };
            return Some(Effect::Adapt(n));
        }
        // CR 701.41a, 107.3m. The spell's X survives as the
        // target limit on the permanent's own enters trigger.
        let amount = rd.get("Support")?;
        if amount == "X"
            && self.has_x_cost
            && self.svar("X") == Some("Count$xPaid")
            && chain.targets.is_empty()
            && chain.effects.is_empty()
            && rd.rec.get("SubAbility").is_none()
            && !self.in_delayed
            && (self.in_trigger && self.trig.entered && self.trig.it_is_this && self.permanent()
                || !self.in_trigger && self.in_spell)
        {
            let filter = if self.in_spell {
                "Creature"
            } else {
                "Creature.Other"
            };
            let slot = self.target_slots_of(filter, 0, 1, chain, false, false)?;
            chain.groups.last_mut()?.variable = Some(card_model::VariableTargets::UpToX);
            return Some(Effect::PutCounters {
                what: ObjRef::Target(slot),
                kind: CounterKind::PlusOne,
                count: Amount::Fixed(1),
            });
        }
        let n = amount.parse::<u8>().ok().filter(|n| (1..=6).contains(n));
        let Some(n) = n else {
            self.block("PutCounter:Support amount");
            return None;
        };
        let other = !self.in_spell;
        let text = if other { "Creature.Other" } else { "Creature" };
        let first = self.target_slots_of(text, 0, n, chain, false, false)?;
        Some(Effect::PutCounters {
            what: ObjRef::Target(first),
            kind: CounterKind::PlusOne,
            count: Amount::Fixed(1),
        })
    }

    /// D-1053. A static phase rule is a turn-based action,
    /// even when the script stores it with the triggers.
    fn emblem_abilities(&mut self, kind: Given, names: &str) -> Option<Vec<u16>> {
        let mut result = Vec::new();
        for name in names.split(',').map(str::trim) {
            let rec = self.sub(name)?;
            let rule = match (kind, rec.get("Mode")) {
                (Given::Static, Some("Continuous"))
                    if rec.get("MayPlayWithoutManaCost") == Some("True") =>
                {
                    require_fields(
                        rec,
                        &[
                            ("Mode", "Continuous"),
                            ("Affected", "Card.nonLand+YouOwn"),
                            ("MayPlay", "True"),
                            ("MayPlayWithoutManaCost", "True"),
                            ("AffectedZone", "Hand"),
                        ],
                    )?;
                    AbilityDef::AlternativeCost(AltCost {
                        kind: AltKind::WithoutManaCost(card_model::FreeCast::Hand),
                        cost: Cost::default(),
                        only_if: None,
                        own_mana: false,
                    })
                }
                (Given::Static, Some("CastWithFlash"))
                    if rec.get("ValidSA") == Some("Activated.Loyalty") =>
                {
                    require_fields(
                        rec,
                        &[
                            ("Mode", "CastWithFlash"),
                            ("ValidCard", "Planeswalker.YouCtrl"),
                            ("ValidSA", "Activated.Loyalty"),
                            ("Caster", "You"),
                        ],
                    )?;
                    AbilityDef::PlayerRule {
                        who: Who::You,
                        rule: PlayerRule::PlaneswalkerLoyaltyInstant,
                        only_if: None,
                    }
                }
                (Given::Static, Some("UntapOtherPlayer")) => {
                    let valid = rec.get("ValidCard")?;
                    require_fields(
                        rec,
                        &[
                            ("Mode", "UntapOtherPlayer"),
                            ("ValidCard", valid),
                            ("ValidPlayer", "Opponent"),
                        ],
                    )?;
                    let matching = self.permanent_selector(valid)?;
                    if matching.controller != Who::You || matching.noted.is_some() || matching.other
                    {
                        return None;
                    }
                    AbilityDef::UntapOtherPlayer {
                        what: card_model::UntapSubject::Matching(Box::new(matching)),
                        only_if: None,
                    }
                }
                (Given::Triggered, Some("Phase"))
                    if rec.get("Static") == Some("True") && rec.get("Phase") == Some("Draw") =>
                {
                    let action = rec.get("Execute")?;
                    require_fields(
                        rec,
                        &[
                            ("Mode", "Phase"),
                            ("Phase", "Draw"),
                            ("ValidPlayer", "Opponent"),
                            ("Execute", action),
                            ("Static", "True"),
                        ],
                    )?;
                    require_fields(
                        self.sub(action)?,
                        &[("DB", "Draw"), ("Defined", "You"), ("NumCards", "1")],
                    )?;
                    AbilityDef::DrawDuringOpponentsDrawSteps
                }
                _ => {
                    result.extend(self.grant(kind, name, ',')?);
                    continue;
                }
            };
            result.extend(self.give(vec![rule]));
        }
        Some(result)
    }

    /// CR 114.2: "You get an emblem with …" — Forge's `DB$ Effect | Name$ Emblem — … |
    /// Duration$ Permanent` with `StaticAbilities$`, `Triggers$` and/or
    /// `ReplacementEffects$` (docs/forge/effects.md §10: a name starting with "Emblem" makes
    /// the effect object an emblem). Owned by whoever gets it, including
    /// each opponent. Activated abilities require a command-zone cost.
    pub(super) fn emblem(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        if rd.get("Duration") != Some("Permanent") {
            self.block("emblem:duration");
            return None;
        }
        // (Cosmetic and AI keys.)
        for k in ["Image", "AILogic", "Stackable"] {
            rd.get(k);
        }
        let mut abilities = Vec::new();
        let was = std::mem::replace(&mut self.in_effect, true);
        let mut ok = Some(());
        for (key, kind) in [
            ("StaticAbilities", Given::Static),
            ("Triggers", Given::Triggered),
            ("ReplacementEffects", Given::Replacement),
        ] {
            let Some(names) = rd.get(key) else { continue };
            match self.emblem_abilities(kind, names) {
                Some(given) => abilities.extend(given),
                None => ok = None,
            }
        }
        if let Some(names) = rd.get("Abilities") {
            match self.grant(Given::EmblemActivated, names, ',') {
                Some(given)
                    if given
                        .iter()
                        .all(|&i| self.granted[i as usize].emblem_activation()) =>
                {
                    abilities.extend(given)
                }
                _ => {
                    self.block("emblem:activated abilities");
                    ok = None;
                }
            }
        }
        self.in_effect = was;
        ok?;
        if abilities.is_empty() {
            self.block("emblem:nothing");
            return None;
        }
        match rd.get("EffectOwner") {
            None | Some("You") => Some(Effect::Emblem { abilities }),
            Some("Player.Opponent") => Some(Effect::EachOpponentEmblem { abilities }),
            Some("Targeted") if rd.rec.get("ValidTgts") == Some("Opponent") => {
                Some(Effect::TargetOpponentEmblem { abilities })
            }
            Some(_) => {
                self.block("emblem:unsupported recipient");
                None
            }
        }
    }
}

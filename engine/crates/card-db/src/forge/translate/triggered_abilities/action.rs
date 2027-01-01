//! Compile the instruction under the event's bindings and restore the enclosing context.

use super::super::{Chain, Record, TrigCtx, Tx, draw_price, require_fields};
use super::{TriggerAction, TriggerLimits, TriggerPattern};
use card_model::{
    ActivationZone, Amount, Body, Condition, CopyWhat, DamagePer, DamageTo, Effect, Mode,
    ObjFilter, ObjRef, PlayerRef, Trigger, Who,
};

impl<'a> Tx<'a> {
    pub(super) fn trigger_action(
        &mut self,
        rec: &'a Record,
        pattern: &TriggerPattern<'a>,
        limits: &TriggerLimits<'a>,
    ) -> TriggerAction<'a> {
        let event = &pattern.event;
        let cond = &pattern.cond;
        let TriggerPattern {
            decider,
            secondary,
            graveyard_source,
            discard_return,
            ..
        } = *pattern;
        let optional = decider.is_some();
        let TriggerLimits {
            exec,
            once_each_turn,
            entry_payment,
            entry_others,
            ..
        } = *limits;
        self.in_trigger = true;
        self.optional_trigger = optional;
        self.trig = event.as_ref().map(TrigCtx::of).unwrap_or_default();
        if matches!(cond, Some(Some(Condition::YourMainPhase))) {
            self.trig.phase = Some(card_model::PhaseBoundary::Main);
        }
        // CR 107.3e,k, 702.29c. This is the activation's X,
        // separate from any spell or triggered cost.
        self.trig.cycle_x = matches!(event, Some(Trigger::Cycles { this: true, .. }))
            && self.granting == 0
            && !self.in_effect
            && self.face.keywords.iter().any(|k| {
                k.strip_prefix("Cycling:")
                    .is_some_and(|price| price.split_whitespace().any(|s| s == "X"))
            });
        if let Some(Some(Condition::Compare {
            amount: Amount::TriggeringPlayerLifeShortfall(n),
            ..
        })) = cond
        {
            self.trig.recipient_life_limit = Some(*n);
        }
        self.trig.name_checked = matches!(cond, Some(Some(Condition::EnteringNameUnique)));
        self.trig.defender_life_checked =
            matches!(cond, Some(Some(Condition::AttackedOpponentMoreLife)));
        if rec.get("Mode") == Some("Exiled") && !once_each_turn {
            // This is the creature that left, for its last power.
            self.trig.it = &["TriggeredCard"];
        }
        if once_each_turn
            && (matches!(event, Some(Trigger::CountersPlaced { what, .. }) if *what != ObjFilter::This)
                || matches!(event, Some(Trigger::YouPutCounters { .. })))
        {
            // Several qualifying permanents can receive different amounts at once.
            // Don't silently choose which one a limited trigger refers to.
            self.trig.it = &[];
            self.trig.amount = None;
        }
        self.cast_kinds = match event {
            Some(Trigger::Cast {
                by: Who::You,
                types,
                spells,
                nth: None,
                copies: false,
            }) if spells.is_empty() && !types.is_empty() => Some(types.clone()),
            _ => None,
        };
        self.took_it_for_this = false;
        self.took_player_for_you = false;
        // "You may …", or "that creature's controller may …" (CR 603.5: decided as
        // the ability resolves). Forge asks this player whether the ability resolves.
        let mut decider = match decider {
            None => Some(None),
            Some(name) => self
                .one_player(name, &Chain::default(), true, "trig:OptionalDecider ")
                .map(Some),
        };
        let granted_before = self.granted.len();
        let instruction = self.sub(exec);
        let draw_cost = instruction.is_some_and(|r| {
            matches!(r.head(), Some(("AB", _))) && r.get("Cost").and_then(draw_price).is_some()
        });
        let previous = std::mem::replace(&mut self.entry_payment, entry_payment);
        let old_others = std::mem::replace(&mut self.entry_others, entry_others);
        let from = self.from_zone;
        // D-444. A printed graveyard ability can return only its own
        // card. Some scripts mark a mandatory return as optional, so
        // require the matching choice in the printed instructions.
        if matches!(
            event,
            Some(Trigger::CrimeWhileInGraveyard | Trigger::DiesWhileInGraveyard(_))
        ) {
            // D-609. OptionalDecider may repeat the choice to
            // pay. The card has no additional optional action.
            if !instruction.is_some_and(|r| {
                let Some(cost @ ("W" | "U" | "B" | "R" | "G")) = r.get("Cost") else {
                    return false;
                };
                let mut fields = vec![
                    ("AB", "ChangeZone"),
                    ("Origin", "Graveyard"),
                    ("Destination", "Battlefield"),
                    ("Cost", cost),
                ];
                if r.get("Defined").is_some() {
                    fields.push(("Defined", "Self"));
                }
                require_fields(r, &fields).is_some()
                    && matches!(decider, Some(None | Some(PlayerRef::You)))
                    && self.oracle_says(
                        &format!("you may pay {{{cost}}}. if you do, return ").to_lowercase(),
                    )
                    && self.oracle_says(" from your graveyard to the battlefield.")
            }) {
                self.block("trig:graveyard event needs an optional paid return");
            }
            self.from_zone = ActivationZone::Graveyard;
        } else if matches!(event, Some(Trigger::TurnedFaceUpWhileInGraveyard)) {
            if decider != Some(Some(PlayerRef::You))
                || !self.oracle_says("from your graveyard to the battlefield face up or face down")
                || !instruction.is_some_and(|r| r.head() == Some(("DB", "GenericChoice")))
            {
                self.block("trig:graveyard turn-up needs an optional return with a face choice");
            }
            self.from_zone = ActivationZone::Graveyard;
        } else if matches!(
            event,
            Some(
                Trigger::EntersWhileInGraveyard(_)
                    | Trigger::CombatDamageWhileInGraveyard { .. }
                    | Trigger::DayNightSwitchWhileInGraveyard
                    | Trigger::StepWhileInGraveyard { .. }
                    | Trigger::AttacksWhileInGraveyard(_)
                    | Trigger::PlayerAttacksWhileInGraveyard(_)
                    | Trigger::AttackCountWhileInGraveyard(_)
            )
        ) {
            if !instruction.is_some_and(|r| {
                r.get("Origin") == Some("Graveyard")
                    && matches!(r.get("Destination"), Some("Hand" | "Battlefield"))
                    && matches!(r.get("Defined"), None | Some("Self"))
                    && r.get("SubAbility").is_none()
                    && match r.head() {
                        Some(("DB", "ChangeZone")) => {
                            (decider == Some(Some(PlayerRef::You))
                                && self.oracle_says("you may return "))
                                || (matches!(event, Some(Trigger::StepWhileInGraveyard { .. }))
                                    && decider == Some(None)
                                    && r.get("Destination") == Some("Battlefield")
                                    && self.oracle_says("return ")
                                    && self.oracle_says(" from your graveyard to the battlefield.")
                                    && !self.oracle_says("you may "))
                        }
                        Some(("AB", "ChangeZone")) => {
                            if discard_return {
                                decider == Some(None)
                                    && r.get("Cost") == Some("Discard<2/Card>")
                                    && r.get("Destination") == Some("Hand")
                                    && r.get("Defined") == Some("Self")
                            } else if graveyard_source {
                                matches!(decider, Some(None | Some(PlayerRef::You)))
                                    && r.get("Destination") == Some("Hand")
                                    && match r.get("Cost") {
                                        Some("Discard<1/Card>") => {
                                            self.oracle_says("you may discard a card.")
                                        }
                                        Some(_) => self.oracle_says("you may pay "),
                                        None => false,
                                    }
                            } else {
                                decider == Some(None) && self.oracle_says("you may pay ")
                            }
                        }
                        _ => false,
                    }
            }) {
                self.block("trig:graveyard event needs a matching return");
            }
            self.from_zone = ActivationZone::Graveyard;
        }
        let body = instruction.and_then(|r| {
            if decider == Some(Some(PlayerRef::You))
                && !self.in_effect && !self.in_delayed && self.granting == 0
                && matches!(event, Some(Trigger::Cast { .. }))
                && r.head() == Some(("DB", "Destroy"))
                && let Some(body) = Self::may_destroy_by_status(r)
            {
                // The status check precedes the choice, so the
                // generic outer optional wrapper is unnecessary.
                decider = Some(None);
                return Some(body);
            }
            if self.in_effect && !self.in_delayed && self.granting==1
                && matches!(event,Some(Trigger::Damage{
                    by:Some(ObjFilter::Remembered),to:DamageTo::Anything,
                    combat:Some(true),per:DamagePer::Source}))
                && decider==Some(Some(PlayerRef::You))
                && r.head()==Some(("DB","ChangeZone"))
                && r.get("Defined")==Some("Remembered")
            {
                let body=self.return_damage_source(r);
                if body.is_none(){self.block("ChangeZone:unsupported combat damage source return");}
                return body;
            }
            if r.head()==Some(("AB","ChangeZone"))
                && r.get("Cost").is_some_and(|cost|cost.starts_with("Mill<"))
            {
                let result = if decider == Some(None) && !secondary && !self.in_effect && !self.in_delayed && self.granting==0 {
                    self.mill_to_recover(r)
                } else {None};
                if result.is_none(){self.block("cost:unsupported mill payment or graveyard return");}
                return result;
            }
            if r.head()==Some(("DB","Manifest")) && r.get("DefinedPlayer")==Some("Targeted")
                && matches!(event,Some(Trigger::CastThis))
                && self.granting==0 && !self.in_delayed && !self.in_effect
                && decider==Some(None) && !secondary
            {
                let body=self.manifest_targeted_hands(r);
                if body.is_none() {
                    self.block("Manifest:unsupported hand choices or follow-up");
                }
                return body;
            }
            if r.head() == Some(("DB", "Pump")) && r.get("Defined") == Some("TriggeredAttackers") {
                if !event.as_ref().is_some_and(Trigger::identifies_declared_group)
                    || self.in_effect || self.in_delayed || self.granting != 0
                    || decider != Some(None) || secondary
                {
                    self.block("Pump:unsupported declaration group");
                    return None;
                }
                return Some(Body::Effect(Mode {
                    targets: Vec::new(), groups: Vec::new(),
                    effect: self.declared_attacker_bonus(r, ObjRef::Noted)?,
                }));
            }
            if rec.get("AttackedTarget") == Some("Player.EnchantedBy") {
                let body = self.attacked_player_rewards(r);
                if body.is_none() {
                    self.block("trig:unsupported rewards for attacking an enchanted player");
                }
                return body;
            }
            if self.departure_returns() {
                let body=self.entry_exile_and_return(exec);
                if body.is_none(){self.block("trig:unsupported exile and departure return");}
                return body;
            }
            let for_owner=|t:&Record| t.get("TokenOwner")==Some("RememberedOwner")
                || (t.head()==Some(("DB","ManifestDread")) && t.get("DefinedPlayer")==Some("RememberedOwner"));
            if for_owner(r)
                || (r.head() == Some(("DB", "ChangeZone"))
                    && r.get("RememberChanged") == Some("True")
                    && self.records.iter().any(|(_,t)|for_owner(t)))
            {
                let body = self.exile_and_owner_effect(exec);
                if body.is_none() {
                    self.block("trig:unsupported linked exile and owner effect");
                }
                return body;
            }
            if r.head() == Some(("DB", "CopyPermanent"))
                && r.get("Defined") == Some("Enchanted")
                && r.get("UnlessResolveSubs").is_some()
            {
                let body = self.pay_to_copy_host(r);
                if body.is_none() {
                    self.block("CopyPermanent:unsupported host payment or fallback");
                }
                return body;
            }
            if r.head()==Some(("DB","ChangeZone")) && r.get("DifferentNames")==Some("True")
                && r.get("Exactly")==Some("True") && r.get("Destination")==Some("Library") {
                let body=self.divide_pair(rec,exec,r);
                if body.is_none(){
                    self.block("ChangeZone:unsupported division of a pair");
                }
                return body;
            }
            if r.head()==Some(("DB","ChangeZone")) && r.get("WithCountersType").is_some()
                && r.get("ValidTgts")==Some("Creature.ControlledBy TriggeredTarget"){
                let body=self.marked_exile_loss(rec,exec,r);
                if body.is_none(){
                    self.block("ChangeZone:unsupported combat exile and marked-card loss");
                }
                return body;
            }
            if r.head()==Some(("DB","ChangeZone")) && r.get("Defined")==Some("TriggeredNewCardLKICopy")
                && r.get("UnlessPayer")==Some("Targeted") {
                let body=self.opponent_return_choice(rec,exec,r);
                if body.is_none(){
                    self.block("ChangeZone:unsupported targeted payment for a death return");
                }
                return body;
            }
            if r.head()==Some(("DB","DealDamage")) && r.get("RememberDamaged").is_some() {
                let body=self.entrant_damage_bonus(rec,exec,r)
                    .or_else(|| self.damage_life_ban(rec,exec,r));
                if body.is_none() {
                    self.block("DealDamage:unsupported trigger or remembered damage follow-up");
                }
                return body;
            }
            if matches!(event, Some(Trigger::CastThis))
                && r.head() == Some(("AB", "Draw"))
                && r.get("Cost")==Some("ExileFromHand<1/All>")
            {
                let body = self.exile_hand_to_draw(rec,exec,r);
                if body.is_none() {
                    self.block("Draw:unsupported whole-hand payment trigger");
                }
                return body;
            }
            if matches!(event, Some(Trigger::CastThis))
                && r.head() == Some(("DB", "RepeatEach"))
                && r.get("RepeatPlayers") == Some("Opponent")
                && r.get("SubAbility")
                    .and_then(|s| self.records.iter().find(|(name, _)| name == s))
                    .is_some_and(|(_, sub)| sub.get("Choices") == Some("Creature.IsImprinted"))
            {
                let body = self.combined_creature(r);
                if body.is_none() {
                    self.block("RepeatEach:unsupported combined creature copy");
                }
                return body;
            }
            if r.head() == Some(("DB", "CopyPermanent"))
                && r.get("Choices") == Some("Card.TriggeredCards")
            {
                let mut fields = vec![("DB", "CopyPermanent"), ("Choices", "Card.TriggeredCards")];
                if let Some(prompt) = r.get("ChoiceTitle") {
                    fields.push(("ChoiceTitle", prompt));
                }
                if !matches!(event, Some(Trigger::GraveyardEntryGroup(_)))
                    || require_fields(r, &fields).is_none()
                {
                    self.block("CopyPermanent:unsupported choice from entry group");
                    return None;
                }
                return Some(Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::CopyPermanent {
                        what: CopyWhat::OneEntrant,
                        count: Amount::Fixed(1),
                        except: Vec::new(),
                        gains: Vec::new(),
                        tapped: false,
                        attacking: false,
                    },
                }));
            }
            if r.head()==Some(("DB","Scry"))
                && matches!(event,Some(Trigger::PlayerAttacks { .. }))
                && r.get("SubAbility").and_then(|name| self.records.iter().find(|(n,_)| n==name))
                    .is_some_and(|(_,dig)| dig.get("Attacking")==Some("True") && dig.get("RevealOptional")==Some("True"))
            {
                let body=self.scry_attack(rec,exec,r);
                if body.is_none() {self.block("Dig:unsupported attacking reveal");}
                return body;
            }
            if r.head() == Some(("DB", "CopyPermanent"))
                && r.get("Defined") == Some("TriggeredCardLKICopy")
                && matches!(event, Some(Trigger::Sacrifices { .. }))
                && r.get("RememberTokens") == Some("True")
            {
                let body = self.temporary_sacrifice_copy(rec, exec, r);
                if body.is_none() {
                    self.block("CopyPermanent:unsupported delayed sacrifice of copied tokens");
                }
                return body;
            }
            if r.head() == Some(("DB", "CopyPermanent"))
                && r.get("Defined") == Some("TriggeredCards")
            {
                return self.triggered_token_copies(rec, exec, r);
            }
            if r.get("ChooseFromDefined") == Some("TriggeredCards") {
                return self.choose_triggered_card(rec, exec, r);
            }
            if matches!(event, Some(Trigger::Dies(f)) if f.enchanted_player_controls()) {
                let body = self.exile_then_token(rec, exec, r);
                if body.is_none() {
                    self.block("ChangeZone:expected death exile and independent token");
                }
                return body;
            }
            if matches!(rec.get("Mode"), Some("Sacrificed" | "Discarded"))
                && r.get("Defined") == Some("TriggeredCard")
                && r.get("Destination") == Some("Battlefield")
                && (self.optional_trigger || self.oracle_says("that card from a graveyard"))
            {
                return self.return_event_card(rec, exec, r);
            }
            if r.head() == Some(("DB", "Repeat"))
                && r.get("RepeatDefined") == Some("Remembered")
                && decider == Some(Some(PlayerRef::You))
            {
                let result = self.repeat_land_draw(r);
                if result.is_none() {
                    self.block("Repeat:unsupported hand placement or draw");
                }
                return result;
            }
            // D-1071. The entry trigger identifies one permanent
            // and fixes the player who may make this choice.
            if r.get("ChangeType")==Some("Triggered.Other+sharesPermanentTypeWith"){
                if !matches!(event,Some(Trigger::Enters(ObjFilter::Matching(s))) if s.controller==Who::You) || decider!=Some(None)
                || require_fields(r,&[
                    ("DB","ChangeZone"),
                    ("DefinedPlayer","TriggeredCardController"),
                    ("ChangeType","Triggered.Other+sharesPermanentTypeWith"),
                    ("ChangeNum","1"),
                    ("Origin","Battlefield"),
                    ("Destination","Hand"),
                    ("Hidden","True"),
                    ("Optional","You"),
                ]).is_none() {
                    self.block("ChangeZone:unsupported permanent type choice");
                    return None;
                }
                return Some(Body::Effect(Mode{
                    targets:Vec::new(),groups:Vec::new(),
                    effect:Effect::MayReturnSharingPermanentType,
                }));
            }
            if r.get("ChangeType") == Some("Card.TriggeredCards") {
                return self.triggered_land_cards(rec, exec, r);
            }
            if r.head()==Some(("AB","ImmediateTrigger")) && r.get("Cost")==Some("X")
                && matches!(event,Some(Trigger::Enters(ObjFilter::This)))
                && decider==Some(Some(PlayerRef::You))
                && !self.in_effect && !self.in_delayed && !self.has_x_cost && self.granting==0
                && r.get("Execute").and_then(|k|self.sub(k)).is_some_and(|next|next.head()==Some(("DB","Play"))) {
                let body=self.paid_graveyard_spell(r);
                if body.is_none(){self.block("trigger:unsupported graveyard spell after X payment");}
                return body;
            }
            if r.head() == Some(("DB", "Effect"))
                && r.get("StaticAbilities").is_some()
                && r.get("Triggers").is_some()
                && matches!(event, Some(Trigger::Attacks(ObjFilter::This)))
                && matches!(cond, Some(Some(Condition::Control { at_least: 1, .. })))
                && decider == Some(None)
                && !once_each_turn
                && !self.in_effect && !self.in_delayed
                && self.granting == 0 && self.permanent()
                && r.get("SubAbility").is_some_and(|name| {
                    self.records.iter().any(|(key, sub)| {
                        key == name && sub.head() == Some(("DB", "Planeswalk"))
                    })
                })
            {
                let body = self.next_cascade_and_planeswalk(r);
                if body.is_none() {
                    self.block("trigger:unsupported next-cast grant or planeswalk");
                }
                return body;
            }
            if r.get("Cost")==Some("ExileFromGrave<1/Card.TriggeredCards>") {
                let body=self.discard_group_permission(rec,exec,r);
                if body.is_none() {self.block("trigger:unsupported grouped discard permission");}
                return body;
            }
            self.body(r, true, "DB")
        });
        self.from_zone = from;
        self.entry_others = old_others;
        self.entry_payment = previous;
        if std::mem::take(&mut self.took_it_for_this) {
            self.it_is_you.insert(exec.to_string());
        }
        if std::mem::take(&mut self.took_player_for_you) {
            self.player_is_you.insert(exec.to_string());
        }
        self.in_trigger = false;
        self.optional_trigger = false;
        self.trig = TrigCtx::default();
        self.cast_kinds = None;
        TriggerAction {
            body,
            decider,
            granted_before,
            instruction,
            draw_cost,
        }
    }
}

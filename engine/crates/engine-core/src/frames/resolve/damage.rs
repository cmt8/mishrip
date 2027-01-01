//! CR 120, 615. Damage sources, recipients, prevention and fights.

use super::*;

impl ResolveFrame {
    /// CR 615.7, 608.2b (2026-11-06): one shield per recipient still present,
    /// each of the size determined now. Defined recipients aren't targets.
    pub(super) fn prevent_next(&self, st: &mut GameState, k: usize, to: TargetRef, amount: u32) {
        if amount > 0 {
            for target in self.recipients(st, k, to) {
                if let Target::Object(o) = target
                    && !st
                        .objects
                        .get(&o)
                        .is_some_and(|o| o.zone == Zone::Battlefield)
                {
                    continue;
                }
                execute(st, GameAction::AddShield { target, amount });
            }
        }
    }

    /// Everything `r` stands for right now: objects and players.
    fn recipients(&self, st: &GameState, k: usize, r: TargetRef) -> Vec<Target> {
        match r {
            TargetRef::Target(_) => self.target(st, k, r).into_iter().collect(),
            TargetRef::Players(p) => self
                .players(st, k, p)
                .into_iter()
                .map(Target::Player)
                .collect(),
            TargetRef::Object(o) => self
                .objs(st, k, o)
                .into_iter()
                .map(Target::Object)
                .collect(),
            // D-1756. The subject remains the source of damage if
            // it leaves. A blinked card is another creature.
            TargetRef::OtherCreaturesAndPlayers => {
                let Some(subject) = self.subject else {
                    return Vec::new();
                };
                st.zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|&id| id != subject && chars(st, id).is(CardType::Creature))
                    .map(Target::Object)
                    .chain(st.apnap_order().into_iter().map(Target::Player))
                    .collect()
            }
            // CR 120.1, 400.7. If the damaged player left, do
            // not fall back to the source that dealt the damage.
            TargetRef::EventRecipient => match self.facts.player {
                Some(p) => st.in_game(p).then_some(Target::Player(p)),
                None => self
                    .subject
                    .filter(|&id| crate::replacement::damageable(st, id))
                    .map(Target::Object),
            }
            .into_iter()
            .collect(),
            // CR 506.4c, 608.2h. A creature still on the battlefield
            // needs a live attack. Use the recorded attack only if
            // the attacker left while attacking that destination.
            // CR 508.5. A battle and its protector do not qualify.
            TargetRef::AttackDestination => self
                .subject
                .and_then(|id| st.attack_destination(id))
                .and_then(|to| {
                    use crate::state::AttackDestination;
                    match to {
                        AttackDestination::Player(p) => st.in_game(p).then_some(Target::Player(p)),
                        AttackDestination::Planeswalker(id) => st
                            .objects
                            .get(&id)
                            .is_some_and(|o| {
                                o.zone == Zone::Battlefield
                                    && chars(st, id).is(CardType::Planeswalker)
                            })
                            .then_some(Target::Object(id)),
                        AttackDestination::Battle(_) => None,
                    }
                })
                .into_iter()
                .collect(),
        }
    }

    pub(super) fn damage(&self, st: &GameState, target: DamageTarget, amount: u32) -> Proposed {
        self.damage_by(st, 0, DamageBy::This, target, amount)
            .expect("this spell or ability's source can deal damage")
    }

    /// CR 608.2h: "If an ability states that an object does something, it's the object as
    /// it exists — or as it most recently existed — that does it, not the ability."
    pub(super) fn damage_by(
        &self,
        st: &GameState,
        k: usize,
        by: DamageBy,
        target: DamageTarget,
        amount: u32,
    ) -> Option<Proposed> {
        // A target that was illegal as resolution began deals nothing (CR 608.2b).
        if let DamageBy::Target(i) = by {
            return Some(self.target_known(k, i)?.damage(st, target, amount));
        }
        let (source, c) = match (by, self.subject) {
            (DamageBy::Triggering, Some(subject)) if st.stack_object(subject).is_some() => {
                (subject, Some(chars(st, subject)))
            }
            (DamageBy::Triggering, Some(subject)) => (subject, self.subject_chars(st)),
            _ => (self.source, self.source_chars(st)),
        };
        Some(Proposed::Damage {
            source,
            deathtouch: c.as_ref().is_some_and(|c| c.has(Keyword::Deathtouch)),
            lifelink: c.as_ref().is_some_and(|c| c.has(Keyword::Lifelink)),
            target,
            amount,
            combat: false,
            traits: c
                .as_ref()
                .map(crate::replacement::DamageTraits::of)
                .unwrap_or_default(),
            // CR 702.16e: a source that has left is judged as it last existed.
            source_lki: if st.still_there(source) {
                None
            } else {
                c.map(alloc::boxed::Box::new)
            },
        })
    }

    /// CR 608.2b, 701.14b (2026-11-06): eligibility as a target was checked
    /// when resolution began. For the fight there must still be a creature,
    /// even where a different action could use last known information.
    pub(super) fn fighter(&self, st: &GameState, k: usize, r: ObjRef) -> Option<TargetInfo> {
        let id = match r {
            ObjRef::Target(i) => self.target_known(k, i)?.object,
            _ => self.obj(st, k, r)?,
        };
        if st.objects.get(&id)?.zone != Zone::Battlefield {
            return None;
        }
        TargetInfo::now(st, id).filter(|t| t.chars.is(CardType::Creature))
    }

    /// CR 701.14a–d. Both creatures' characteristics are
    /// taken before any of the simultaneous damage is dealt.
    pub(super) fn fight_damage(st: &GameState, a: TargetInfo, b: TargetInfo) -> Vec<Proposed> {
        let power = |t: &TargetInfo| t.power.unwrap_or(0).max(0) as u32;
        let hit = |from: &TargetInfo, to: &TargetInfo, n| {
            from.damage(st, DamageTarget::Object(to.object), n)
        };
        if a.object == b.object {
            vec![hit(&a, &a, 2 * power(&a))]
        } else {
            vec![hit(&a, &b, power(&a)), hit(&b, &a, power(&b))]
        }
    }
}

/// `player`'s cards in a zone: what they own there, or the permanents they control. In
/// the zone's own order.
/// CR 609.7a. This is a choice, never a target. Keep references
/// to former objects (e.g. a sacrificed source) in encounter order.
pub(super) fn damage_sources(st: &GameState) -> Vec<ObjectId> {
    let mut out = Vec::new();
    let mut add = |id: ObjectId| {
        if id != ObjectId::NO_SOURCE
            && !out.contains(&id)
            && st
                .objects
                .get(&id)
                .is_none_or(|o| o.zone != Zone::PhasedOut)
        {
            out.push(id);
        }
    };
    for &id in &st.zones.battlefield {
        add(id);
    }
    for &id in &st.zones.command {
        if st.object(id).face_down.is_none() {
            add(id);
        }
    }
    for so in &st.stack {
        match so.kind {
            StackKind::Spell => add(so.id),
            StackKind::Ability { source, .. } => add(source),
        }
        for target in so.all_targets() {
            if let Target::Object(id) = target {
                add(*id);
            }
        }
        for id in so
            .subject
            .into_iter()
            .chain(so.remembered.iter().copied())
            .chain(so.facts.moved)
            .chain(so.facts.aura_card)
            .chain(so.revealed_cards())
        {
            add(id);
        }
        for &(id, _) in &so.convokers {
            add(id);
        }
    }
    for d in &st.delayed {
        if st.in_game(d.controller) {
            add(d.source);
            for &id in &d.objects {
                add(id);
            }
            for id in d.facts.moved.into_iter().chain(d.facts.aura_card) {
                add(id);
            }
        }
    }
    for (e, _, a) in crate::effects::lasting_abilities(st) {
        if matches!(a, AbilityDef::Replacement { .. }) {
            add(e.source);
            for id in e.about.into_iter().chain(e.objects.iter().copied()) {
                add(id);
            }
        }
    }
    for s in &st.shields {
        if let Target::Object(id) = s.target {
            add(id);
        }
        if let Some(r) = &s.reflection {
            add(r.chosen);
            add(r.spell);
        }
    }
    out
}

pub(super) fn damage_source_name(
    st: &GameState,
    id: ObjectId,
    index: usize,
) -> alloc::string::String {
    if let Some(o) = st.objects.get(&id) {
        if matches!(o.zone, Zone::Hand | Zone::Library) {
            return alloc::format!("Referenced card {}", index + 1);
        }
        if o.face_down.is_some() {
            return alloc::format!("Face-down object #{}", id.0);
        }
        return alloc::format!("{} (#{})", chars(st, id).name, id.0);
    }
    let last = st
        .stack
        .iter()
        .find_map(|so| {
            if matches!(so.kind,StackKind::Ability{source,..} if source==id) {
                so.source_lki.as_ref()
            } else if so.subject == Some(id) {
                so.subject_lki.as_ref()
            } else {
                None
            }
        })
        .or_else(|| {
            st.delayed
                .iter()
                .find(|d| d.source == id)
                .and_then(|d| d.source_lki.as_ref())
        });
    if let Some(c) = last
        && !c.is_face_down
    {
        return alloc::format!("{} (former source #{})", c.name, id.0);
    }
    alloc::format!("Referenced object #{}", id.0)
}

impl ResolveFrame {
    pub(super) fn eval_excess_damage(
        &mut self,
        st: &mut GameState,
        k: usize,
        j: u8,
        amount: Amount,
        by: DamageBy,
    ) -> Vec<Proposed> {
        // CR 120.4a. Compute both portions before applying
        // any prevention or damage replacement effects.
        let Some(recipient) = self.fighter(st, k, ObjRef::Target(j)) else {
            return Vec::new();
        };
        let (by, split, deathtouch) = if let DamageBy::TramplingTarget(i) = by {
            let Some(source) = self.target_known(k, i) else {
                return Vec::new();
            };
            (
                DamageBy::Target(i),
                source.chars.has(Keyword::Trample),
                source.deathtouch,
            )
        } else {
            (
                DamageBy::This,
                true,
                self.source_chars(st)
                    .is_some_and(|s| s.has(Keyword::Deathtouch)),
            )
        };
        let total = self.amount(st, k, &amount);
        let mut hit = total;
        if split {
            let obj = st.object(recipient.object);
            let toughness = recipient.toughness.unwrap_or_default().max(0) as u32;
            hit = hit.min(toughness.saturating_sub(obj.damage_marked));
            if deathtouch {
                hit = hit.min(1);
            }
            for (kind, counter) in [
                (CardType::Planeswalker, card_model::CounterKind::LOYALTY),
                (CardType::Battle, card_model::CounterKind::DEFENSE),
            ] {
                if recipient.chars.is(kind) {
                    hit = hit.min(obj.counters_of(counter));
                }
            }
        }
        [
            (DamageTarget::Object(recipient.object), hit),
            (DamageTarget::Player(recipient.controller), total - hit),
        ]
        .into_iter()
        .filter(|(_, n)| *n > 0)
        .filter_map(|(t, n)| self.damage_by(st, k, by, t, n))
        .collect()
    }

    pub(super) fn eval_deal_damage(
        &mut self,
        st: &mut GameState,
        k: usize,
        to: TargetRef,
        amount: Amount,
        by: DamageBy,
    ) -> Vec<Proposed> {
        let once = (!amount.per_player()).then(|| self.amount(st, k, &amount));
        // Several recipients ("to each opponent") are dealt damage at once — each
        // player's amount counted first, if it is about that player (D-115).
        let recipients = self.recipients(st, k, to);
        let dealt: Vec<(DamageTarget, u32)> = recipients
            .into_iter()
            .map(|t| match t {
                Target::Player(p) => (
                    DamageTarget::Player(p),
                    once.unwrap_or_else(|| self.amount_for(st, k, &amount, p)),
                ),
                Target::Object(o) => (DamageTarget::Object(o), once.unwrap_or(0)),
            })
            .collect();
        dealt
            .into_iter()
            .filter(|(t, _)| match t {
                DamageTarget::Player(_) => true,
                DamageTarget::Object(id) => crate::replacement::damageable(st, *id),
            })
            .filter_map(|(t, n)| self.damage_by(st, k, by, t, n))
            .collect()
    }

    pub(super) fn eval_damage_player_and_permanents(
        &mut self,
        st: &mut GameState,
        k: usize,
        amount: u32,
        planeswalkers: bool,
        only_permanents: bool,
    ) -> Vec<Proposed> {
        let Some(Target::Player(player)) = self.target(st, k, TargetRef::Target(0)) else {
            return Vec::new();
        };
        self.damage_player_group(st, player, amount, planeswalkers, only_permanents)
    }

    pub(super) fn damage_player_group(
        &self,
        st: &GameState,
        player: PlayerId,
        amount: u32,
        planeswalkers: bool,
        only_permanents: bool,
    ) -> Vec<Proposed> {
        let mut damage = Vec::new();
        if !only_permanents {
            damage.push(self.damage(st, DamageTarget::Player(player), amount));
        }
        for &id in &st.zones.battlefield {
            let c = chars(st, id);
            if c.controller == player
                && (c.is(CardType::Creature) || (planeswalkers && c.is(CardType::Planeswalker)))
            {
                damage.push(self.damage(st, DamageTarget::Object(id), amount));
            }
        }
        damage
    }

    pub(super) fn eval_damage_by_each(
        &mut self,
        st: &mut GameState,
        k: usize,
        sources: Selector,
        recipient: Option<ObjRef>,
        fixed: Option<u32>,
    ) -> Vec<Proposed> {
        let shared = if let Some(r) = recipient {
            let Some(id) = self.obj(st, k, r) else {
                return Vec::new();
            };
            if !st.still_there(id) {
                return Vec::new();
            }
            let c = chars(st, id);
            if ![CardType::Creature, CardType::Planeswalker, CardType::Battle]
                .iter()
                .any(|&ty| c.is(ty))
            {
                return Vec::new();
            }
            Some(id)
        } else {
            None
        };
        // CR 120.4. Capture all sources before any damage or
        // life gain can affect their characteristics.
        self.matching(st, &sources)
            .into_iter()
            .filter_map(|id| {
                let src = TargetInfo::now(st, id)?;
                let n = fixed.unwrap_or_else(|| src.power.unwrap_or(0).max(0) as u32);
                (n > 0).then(|| src.damage(st, DamageTarget::Object(shared.unwrap_or(id)), n))
            })
            .collect()
    }

    /// CR 120.3, 701.47c. Re-read power and damage traits after
    /// amass, including any changes to the counters and Army's types.
    pub(super) fn eval_amassed_power_damage(
        &self,
        st: &GameState,
        each: &Selector,
    ) -> Vec<Proposed> {
        let &[army] = self.findable_noted(st).as_slice() else {
            return Vec::new();
        };
        let Some(src) = TargetInfo::now(st, army).filter(|s| s.chars.is(CardType::Creature)) else {
            return Vec::new();
        };
        let n = src.power.unwrap_or(0).max(0) as u32;
        if n == 0 {
            return Vec::new();
        }
        self.matching(st, each)
            .into_iter()
            .map(|id| src.damage(st, DamageTarget::Object(id), n))
            .collect()
    }

    pub(super) fn eval_creature_damages_others(
        &mut self,
        st: &mut GameState,
        k: usize,
        source: u8,
        opponents: bool,
    ) -> Vec<Proposed> {
        let entrant;
        let info = if matches!(
            self.filters
                .get(k)
                .and_then(|filters| filters.get(source as usize)),
            Some(card_model::TargetFilter::CardInGraveyard { .. })
        ) {
            // CR 400.7j, 208.3, 614.6. Only the new creature can
            // deal damage. A prevented return or noncreature entrant
            // cannot use the power of the old graveyard object.
            entrant = self
                .obj(st, k, ObjRef::Noted)
                // A token created by a replacement is never the returned card.
                .filter(|&id| st.object(id).zone == Zone::Battlefield && !st.object(id).is_token)
                .and_then(|id| TargetInfo::now(st, id));
            entrant.as_ref().filter(|t| t.chars.is(CardType::Creature))
        } else {
            // note_targets updates power and damage abilities between instructions.
            self.target_known(k, source)
        };
        let Some(src) = info else {
            return Vec::new();
        };
        let n = src.power.unwrap_or(0).max(0) as u32;
        if n == 0 {
            return Vec::new();
        }
        let mut damage: Vec<_> = st
            .zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| id != src.object && chars(st, id).is(CardType::Creature))
            .map(|id| src.damage(st, DamageTarget::Object(id), n))
            .collect();
        if opponents {
            damage.extend(
                st.apnap_order()
                    .into_iter()
                    .filter(|&p| p != self.controller)
                    .map(|p| src.damage(st, DamageTarget::Player(p), n)),
            );
        }
        damage
    }
}

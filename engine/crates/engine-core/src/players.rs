//! Rules about players (CR 613.10, 613.11): maximum hand size (402.2), how many lands a
//! player may play (305.2), hexproof and shroud on players (702.11c, 702.18a), the top card
//! of a library being revealed or looked at (401.5), and the cards a player may play or
//! cast from zones other than their hand (601.3, 116.2a). Text:
//! docs/rules-notes/402-305-401.5-rules-about-players.md.
//!
//! None of this is stored: like the layered characteristics, it is read off the static
//! abilities permanents currently have (CLAUDE.md invariant 4) and the lasting effects in
//! force ("you may play an additional land this turn", CR 611.2c) whenever it is asked.

use crate::effects::lasting_abilities;
use crate::ids::{ObjectId, PlayerId, Timestamp};
use crate::layers::{abilities, controller_of};
use crate::state::{GameState, LoyaltyUse};
use crate::zones::Zone;
use alloc::vec::Vec;
use card_model::{AbilityDef, CardType, PlayZone, PlayerRule, Who};

/// One rule about players in force: whose ability it is and what it says.
#[derive(Clone, Copy, Debug)]
pub struct InForce<'a> {
    /// The permanent with the ability, or the source of the lasting effect.
    pub source: ObjectId,
    /// The printed ability, when required to identify linked cards.
    pub printed: Option<card_model::CardDefId>,
    /// "You".
    pub controller: PlayerId,
    pub timestamp: Timestamp,
    pub who: Who,
    pub rule: &'a PlayerRule,
    /// The cards a lasting effect is about ([`PlayerRule::PlayThose`], D-103); empty for
    /// a permanent's ability.
    pub objects: &'a [ObjectId],
    /// The one object a lasting effect is about ("its activated abilities can't be
    /// activated this turn"); none for a permanent's ability.
    pub about: Option<ObjectId>,
    pub affected_player: Option<PlayerId>,
    pub spell_name: Option<&'a str>,
    /// D-1324. A variable land play allowance fixed on resolution.
    pub fixed_count: Option<u32>,
    /// CR 116.2d. These players have paid to ignore this rule this turn.
    pub ignored_by: &'a [PlayerId],
}

impl InForce<'_> {
    /// CR 601.2i. Countered spells still count. Copies placed
    /// straight on the stack never entered the casting history.
    pub(crate) fn remaining_casts(&self, st: &GameState) -> u32 {
        self.fixed_count
            .unwrap_or(0)
            .saturating_sub(st.player(self.controller).cast_this_turn.len() as u32)
    }

    /// CR 702.16k. The other player is the quality of the protection.
    pub(crate) fn bind_player(&self, q: card_model::Quality) -> card_model::Quality {
        match q {
            card_model::Quality::Player(None) => {
                card_model::Quality::Player(self.affected_player.map(|p| p.0))
            }
            _ => q,
        }
    }

    /// Is player `p` one of the players the rule is about?
    pub fn about(&self, p: PlayerId) -> bool {
        if self.ignored_by.contains(&p) {
            return false;
        }
        if matches!(
            self.rule,
            PlayerRule::Protection(card_model::Quality::Player(None))
                | PlayerRule::PlayAffectedLibraryTop
        ) {
            return self.controller == p;
        }
        if self.affected_player.is_some_and(|player| player != p) {
            return false;
        }
        match self.who {
            Who::Any => true,
            Who::You => p == self.controller,
            Who::Opponent => p != self.controller,
        }
    }
}

/// CR 607.2d, 607.5a. Changing the source's abilities neither
/// copies a choice nor links an unrelated one.
pub(crate) fn linked_card_name(
    st: &GameState,
    id: ObjectId,
    ability: card_model::AbilityId,
) -> Option<&str> {
    if ability.granted || ability.gained_from.is_some() {
        return None;
    }
    let printed = st.catalog.printed_ability(ability).card;
    st.object(id).chosen.iter().find_map(|entry| match entry {
        card_model::Chosen::CardName { source, card, .. }
            if st.catalog.printed_text(*source) == printed =>
        {
            Some(st.catalog.get(*card).name.as_str())
        }
        _ => None,
    })
}

/// CR 607.2a, 607.5a. From the linked cards of this printed
/// source, take only face-up cards exiled by its own combat trigger.
fn combat_exile(st: &GameState, id: ObjectId) -> bool {
    let o = st.object(id);
    let Some(crate::objects::SpecialExile::Linked { ability, .. }) = o.special_exile else {
        return false;
    };
    crate::copy::is_card(o)
        && o.face_down.is_none()
        && ability.gained_from.is_none()
        && matches!(
            st.catalog.ability(ability),
            AbilityDef::Triggered {
                when: card_model::Trigger::EquippedBlocksOrBlockedByGroup,
                ..
            }
        )
}

/// CR 201.2a, 709.4. Only split cards have the names of both
/// halves in a library or in face-up exile.
pub(crate) fn printed_names(def: &card_model::CardDef) -> impl Iterator<Item = &str> {
    let entries = if def.layout == card_model::Layout::Split {
        def.faces.as_slice()
    } else {
        core::slice::from_ref(def)
    };
    entries
        .iter()
        .map(|d| d.name.as_str())
        .filter(|name| !name.is_empty())
}

/// CR 201.2, 601.2a, 709.3. Check the proposed spell, including
/// both names of a fused spell and no name on a face-down spell.
pub(crate) fn spell_has_name(
    def: &card_model::CardDef,
    spell: &crate::layers::Characteristics,
    name: &str,
) -> bool {
    if spell.name.is_empty() {
        return false;
    }
    if def.has_fuse() {
        def.faces.iter().any(|half| half.name == name)
    } else {
        spell.name == name
    }
}

/// Every rule about players in force, in timestamp order (CR 613.11): the static abilities
/// of permanents whose condition holds now, and those lasting effects carry.
pub fn in_force(st: &GameState) -> Vec<InForce<'_>> {
    let mut out = Vec::new();
    // Permanents, then emblems (CR 114.4: their abilities work from the command zone).
    let sources: Vec<crate::ids::ObjectId> = st
        .zones
        .battlefield
        .iter()
        .copied()
        .chain(crate::effects::emblems(st))
        .collect();
    for id in sources {
        let controller = controller_of(st, id);
        for (ability, a) in abilities(st, id) {
            // ("Cast this card from your graveyard" works off the battlefield only.)
            if let AbilityDef::PlayerRule { who, rule, only_if } = a
                && !rule.self_play_permission()
                && crate::triggers::condition_holds(st, only_if.as_ref(), controller, id)
            {
                // D-1103. An unattached Aura affects nobody.
                // Keep the view and rule queries on the same player.
                let affected_player = if matches!(
                    rule,
                    PlayerRule::CantChangeLife {
                        enchanted: true,
                        ..
                    }
                ) {
                    let Some(player) = st.object(id).attached_player else {
                        continue;
                    };
                    Some(player)
                } else {
                    None
                };
                let spell_name = if matches!(rule, PlayerRule::ChosenNameBan { .. }) {
                    let Some(name) = linked_card_name(st, id, ability) else {
                        continue;
                    };
                    Some(name)
                } else {
                    None
                };
                out.push(InForce {
                    source: id,
                    // D-1543. A Class level grants a rule to itself.
                    printed: ((!ability.granted || matches!(rule, PlayerRule::ClassExile))
                        && ability.gained_from.is_none())
                    .then_some(ability.card),
                    controller,
                    timestamp: st.object(id).timestamp,
                    who: *who,
                    rule,
                    objects: &[],
                    about: None,
                    affected_player,
                    spell_name,
                    fixed_count: None,
                    ignored_by: if matches!(rule, PlayerRule::SearchBanUntilPaid(_)) {
                        st.turn.players_ignoring_search_ban(id, ability)
                    } else {
                        &[]
                    },
                });
            }
        }
    }
    for (e, _, a) in lasting_abilities(st) {
        if let AbilityDef::PlayerRule { who, rule, only_if } = a
            && crate::triggers::condition_holds(st, only_if.as_ref(), e.controller, e.source)
        {
            out.push(InForce {
                source: e.source,
                printed: None,
                controller: e.controller,
                timestamp: e.timestamp,
                who: *who,
                rule,
                objects: &e.objects,
                about: e.about,
                affected_player: e.affected_player,
                spell_name: e.spell_name.as_deref(),
                fixed_count: e.fixed_count,
                ignored_by: &[],
            });
        }
    }
    // Stable: battlefield order (itself timestamp order), then lasting effects.
    out.sort_by_key(|r| r.timestamp);
    out
}

/// CR 101.2, 701.23a, 724.2. Check the searcher before any
/// change of control during this search. Only the narrower rule
/// requires all three roles to be the same player.
pub(crate) fn search_prohibited(
    st: &GameState,
    controller: PlayerId,
    searcher: PlayerId,
    owner: PlayerId,
) -> bool {
    about(st, searcher).any(|r| match r.rule {
        PlayerRule::CantSearchLibraries | PlayerRule::SearchBanUntilPaid(_) => true,
        PlayerRule::CantCauseOwnSearch => controller == searcher && searcher == owner,
        _ => false,
    })
}

pub(crate) fn own_search_prohibited(st: &GameState, controller: PlayerId) -> bool {
    search_prohibited(st, controller, controller, controller)
}

/// CR 724.1a, 724.2. Only the latest control effect applies. All
/// exile effects still compete for each card the opponent finds.
pub(crate) fn search_controller(st: &GameState, p: PlayerId) -> Option<PlayerId> {
    about(st, p)
        .filter(|r| matches!(r.rule, PlayerRule::ControlSearch))
        .map(|r| r.controller)
        .last()
}

pub(crate) fn search_grants(st: &GameState, p: PlayerId) -> Vec<PlayerId> {
    let mut out = Vec::new();
    for r in about(st, p).filter(|r| matches!(r.rule, PlayerRule::ExileFound)) {
        if !out.contains(&r.controller) {
            out.push(r.controller);
        }
    }
    out
}

/// CR 702.142. Multiple allowances set the same limit.
pub(crate) fn boasts_twice(st: &GameState, p: PlayerId) -> bool {
    st.turn.active == p && about(st, p).any(|r| matches!(r.rule, PlayerRule::BoastTwice))
}

/// CR 613.11. Keep distinct sources for the planner. Losing
/// one may still leave an independent permission.
pub(crate) fn life_for_black(st: &GameState, p: PlayerId) -> Vec<ObjectId> {
    about(st, p)
        .filter_map(|r| matches!(r.rule, PlayerRule::PayLifeForBlack).then_some(r.source))
        .collect()
}

/// CR 609.4b. Keep each granting permanent so that the
/// planner can account for mana activations sacrificing it.
pub(crate) fn spend_as(
    st: &GameState,
    p: PlayerId,
) -> impl Iterator<Item = (ObjectId, &PlayerRule)> + '_ {
    about(st, p).filter_map(|r| {
        matches!(
            r.rule,
            PlayerRule::SpendManaAs { .. }
                | PlayerRule::SourceActivationMana(_)
                | PlayerRule::CreatureActivationMana
                | PlayerRule::PlaneswalkerSpellMana
        )
        .then_some((r.source, r.rule))
    })
}

/// CR 500.5. Static instructions apply anew at each boundary.
pub(crate) fn keep_mana(st: &GameState, p: PlayerId) -> [bool; 6] {
    let mut keep = [false; 6];
    for r in about(st, p) {
        match r.rule {
            PlayerRule::KeepUnspent(Some(c)) => {
                keep[card_model::ManaType::from_color(*c).index()] = true
            }
            PlayerRule::KeepUnspent(None) => return [true; 6],
            _ => {}
        }
    }
    keep
}

/// CR 500.5, 702.189a. Check that a loss would actually occur
/// before asking the player to choose a conversion. Unrestricted
/// units with riders are already included in the mana pool.
pub(crate) fn loses_mana(st: &GameState, player: PlayerId, keep: [bool; 6]) -> bool {
    let p = st.player(player);
    let persists = |r: &crate::state::CarriedMana| {
        r.persistent
            && !(st.turn.step == crate::turn::Step::EndOfCombat
                && st
                    .catalog
                    .ability(r.ability)
                    .persistent_mana()
                    .is_some_and(|m| m.until_combat_end))
    };
    let mut plain = p.mana_pool.amounts;
    for r in &p.rider_mana {
        if persists(r) {
            let n = &mut plain[r.mana.index()];
            *n = n.saturating_sub(r.amount);
        }
    }
    plain.iter().zip(keep).any(|(&n, stays)| n > 0 && !stays)
        || p.restricted_mana
            .iter()
            .any(|r| r.amount > 0 && !keep[r.mana.index()] && !persists(r))
}

/// CR 602.5d–e, 702.6. The timing and cost rules are independent.
pub(crate) fn equip_instant(st: &GameState, p: PlayerId) -> bool {
    about(st,p).any(|r|matches!(r.rule,PlayerRule::EquipInstant{your_turn} if !*your_turn || st.turn.active==p))
}
/// CR 601.2f. Sum independent reductions once per effective source.
pub(crate) fn creature_discount(st: &GameState, p: PlayerId) -> u32 {
    about(st, p)
        .filter_map(|r| match r.rule {
            PlayerRule::CreatureTargetDiscount(n) => Some(*n),
            _ => None,
        })
        .fold(0, u32::saturating_add)
}
/// CR 606.3, 611.3a. Twice sets a limit. Two permissions do not add.
pub(crate) fn loyalty_use(
    st: &GameState,
    p: PlayerId,
    source: ObjectId,
    ability: card_model::AbilityId,
) -> Option<LoyaltyUse> {
    let used = st
        .loyalty_activated
        .iter()
        .filter(|&&id| id == source)
        .count();
    if used == 0 {
        return Some(LoyaltyUse::Ordinary);
    }
    let walker = crate::layers::chars(st, source).is(CardType::Planeswalker);
    let mut extra = 0usize;
    for r in about(st, p) {
        match r.rule {
            PlayerRule::LoyaltyTwice { this }
                if used == 1 && if *this { r.source == source } else { walker } =>
            {
                return Some(LoyaltyUse::Ordinary);
            }
            PlayerRule::AdditionalLoyalty(n) if walker => extra = extra.saturating_add(*n as usize),
            _ => {}
        }
    }
    // D-2139. Keep flexible additional uses available for other abilities.
    let printed = st.catalog.printed_ability(ability);
    if st
        .player(p)
        .loyalty_uses_left
        .iter()
        .any(|&(id, ab, remaining)| id == source && ab == printed && remaining > 0)
    {
        return Some(LoyaltyUse::Specific(printed));
    }
    // CR 609.4. Only this player's previous uses of an additional
    // permission can spend this player's extra activations.
    let spent = st
        .player(p)
        .planeswalker_activations
        .iter()
        .filter(|&&(id, kind)| id == source && kind == LoyaltyUse::Additional)
        .count();
    (extra > spent).then_some(LoyaltyUse::Additional)
}
/// CR 606.5. Only planeswalkers pay this additional cost.
pub(crate) fn loyalty_increase(st: &GameState, source: ObjectId) -> u32 {
    if st
        .objects
        .get(&source)
        .is_none_or(|o| o.zone != crate::zones::Zone::Battlefield)
    {
        return 0;
    }
    let c = crate::layers::chars(st, source);
    if !c.is(CardType::Planeswalker) {
        return 0;
    }
    about(st, c.controller)
        .filter(|r| matches!(r.rule, PlayerRule::RaiseLoyaltyCost))
        .count() as u32
}
/// CR 101.1, 704.5i. Each check sees the current controller.
pub(crate) fn keep_zero_loyalty(st: &GameState, p: PlayerId) -> bool {
    about(st, p).any(|r| matches!(r.rule, PlayerRule::KeepZeroLoyalty))
}

pub(crate) fn loyalty_instant(st: &GameState, p: PlayerId, source: ObjectId) -> bool {
    about(st, p).any(|r| match r.rule {
        PlayerRule::LoyaltyInstant => r.source == source,
        PlayerRule::PlaneswalkerLoyaltyInstant | PlayerRule::LoyaltyInstantForSubtype(_) => {
            // CR 611.2c. This permission changes the rules of the game.
            // Include planeswalkers created after the effect began.
            let c = crate::layers::chars(st, source);
            c.controller == p && c.is(CardType::Planeswalker) &&
                !matches!(r.rule,PlayerRule::LoyaltyInstantForSubtype(kind) if !c.has_subtype(kind))
        }
        _ => false,
    })
}
pub(crate) fn first_equip(st: &GameState, p: PlayerId) -> bool {
    !st.player(p).activated_equip_this_turn&&about(st,p).any(|r|matches!(r.rule,PlayerRule::FirstEquipZero{your_turn}if !*your_turn||st.turn.active==p))
}

/// CR 701.38d. Required and optional votes at the player's place in turn order.
pub(crate) fn votes(st: &GameState, p: PlayerId) -> (u32, u32) {
    let mut required = 1;
    let mut optional = 0;
    for r in about(st, p) {
        match r.rule {
            PlayerRule::AdditionalVote { optional: true } => optional += 1,
            PlayerRule::AdditionalVote { optional: false } => required += 1,
            _ => {}
        }
    }
    (required, optional)
}

/// CR 702.143a. Multiple grants give one action per eligible card.
pub(crate) fn grants_foretell(st: &GameState, p: PlayerId) -> bool {
    about(st, p).any(|r| matches!(r.rule, PlayerRule::ForetellHand))
}

/// CR 729.1. Multiple instances change the same instruction once.
pub(crate) fn radiation_gain(st: &GameState, p: PlayerId) -> bool {
    about(st, p).any(|r| matches!(r.rule, PlayerRule::RadiationGain))
}

/// CR 609.4, 120.3b. Test the life total before processing the
/// simultaneous damage results. Other causes of life loss are unchanged.
pub(crate) fn damage_as_infect(st: &GameState, p: PlayerId) -> bool {
    st.player(p).life <= 0
        && about(st, p).any(|r| matches!(r.rule, PlayerRule::InfectDamageAtNonpositiveLife))
}

/// CR 120.4c, 614.17c. Exclude the life-loss result before
/// consulting replacements that would modify that loss.
pub(crate) fn damage_causes_no_life_loss(st: &GameState, p: PlayerId) -> bool {
    about(st, p).any(|r| matches!(r.rule, PlayerRule::DamageCausesNoLifeLoss))
}

/// The rules in force about player `p`.
fn about(st: &GameState, p: PlayerId) -> impl Iterator<Item = InForce<'_>> {
    in_force(st).into_iter().filter(move |r| r.about(p))
}

/// CR 508.1a–b, 613.11. The last applicable rule chooses
/// the group, never the destinations or the attack costs.
pub(crate) fn chooses_attackers(st: &GameState) -> PlayerId {
    about(st, st.turn.active)
        .filter(|r| matches!(r.rule, PlayerRule::ChooseAttackers) && st.in_game(r.controller))
        .map(|r| r.controller)
        .last()
        .unwrap_or(st.turn.active)
}

/// CR 509.1a, 613.11. Only the choice is reassigned. The defender
/// still pays any costs, and the creatures don't change controller.
pub(crate) fn chooses_blocks(st: &GameState, defender: PlayerId) -> PlayerId {
    about(st, defender)
        .filter_map(|r| match r.rule {
            PlayerRule::ChooseBlocks {
                attacking_player: true,
            } => Some(st.turn.active),
            PlayerRule::ChooseBlocks {
                attacking_player: false,
            } if st.in_game(r.controller) => Some(r.controller),
            _ => None,
        })
        .last()
        .unwrap_or(defender)
}

/// CR 402.2: `p`'s maximum hand size; `None` if they have none. Effects that change it
/// apply in timestamp order (CR 613.11).
pub fn max_hand_size(st: &GameState, p: PlayerId) -> Option<u32> {
    let mut size = Some(st.config.max_hand_size as i64);
    for r in about(st, p) {
        match r.rule {
            PlayerRule::NoMaximumHandSize => size = None,
            PlayerRule::MaximumHandSize(n) => size = Some(*n as i64),
            PlayerRule::MaximumHandSizeBy(n) => size = size.map(|s| s + *n as i64),
            _ => {}
        }
    }
    size.map(|s| s.max(0) as u32)
}

/// CR 305.2: how many lands `p` can play this turn; `None` = any number.
pub fn land_plays(st: &GameState, p: PlayerId) -> Option<u32> {
    let mut n = 1u32;
    for r in about(st, p) {
        match r.rule {
            PlayerRule::AdditionalLandPlays(k) => n = n.saturating_add(*k),
            PlayerRule::AdditionalLandPlaysX => n = n.saturating_add(r.fixed_count.unwrap_or(0)),
            PlayerRule::AnyNumberOfLandPlays => return None,
            _ => {}
        }
    }
    Some(n)
}

/// CR 305.2a–b: may `p` play a land now, as far as the number of lands goes?
pub fn land_play_left(st: &GameState, p: PlayerId) -> bool {
    land_plays(st, p).is_none_or(|n| st.player(p).lands_played_this_turn < n)
}

/// CR 121.2b, 614.17. The strictest remaining limit, counting
/// only cards actually drawn since this turn began.
pub(crate) fn draw_allowance(st: &GameState, p: PlayerId) -> u32 {
    about(st, p)
        .filter_map(|r| match r.rule {
            PlayerRule::DrawLimit(n) => Some(n.saturating_sub(st.player(p).drawn_this_turn)),
            _ => None,
        })
        .min()
        .unwrap_or(u32::MAX)
}

/// CR 104.2a–b. A win by instruction, including a draw
/// replacement. The automatic last-player win is independent.
pub fn can_win_by_effect(st: &GameState, p: PlayerId) -> bool {
    !about(st, p).any(|r| matches!(r.rule, PlayerRule::CantWinGame))
}

/// CR 104.3, 704.5a. A rule limited to life totals leaves
/// poison, empty draws, commander damage and instructions intact.
pub fn can_lose_game(st: &GameState, p: PlayerId, reason: crate::events::LossReason) -> bool {
    !about(st, p).any(|r| {
        matches!(r.rule, PlayerRule::CantLoseGame { life_only }
        if !*life_only || reason == crate::events::LossReason::ZeroLife)
    })
}

/// CR 101.2, 122.1. Existing counters remain available for payment.
pub(crate) fn can_get_counters(st: &GameState, p: PlayerId, kind: card_model::CounterKind) -> bool {
    !about(st,p).any(|r| matches!(r.rule,PlayerRule::CantGetCounters(blocked) if blocked.is_none_or(|k| k==kind)))
}

/// CR 119.7 (D-111): can `p` gain life now? No rule says they can't.
pub fn can_gain_life(st: &GameState, p: PlayerId) -> bool {
    !about(st, p).any(|r| matches!(r.rule, PlayerRule::CantChangeLife { gain: true, .. }))
}

/// CR 119.8 (D-111): can `p` lose life now — by an effect, by damage, by paying life?
pub fn can_lose_life(st: &GameState, p: PlayerId) -> bool {
    !about(st, p).any(|r| matches!(r.rule, PlayerRule::CantChangeLife { loss: true, .. }))
}

/// CR 119.7–8, 701.12. A prohibited direction prevents
/// the entire exchange, before considering replacements.
pub(crate) fn can_exchange_life(st: &GameState, p: PlayerId, total: i32) -> bool {
    let old = st.player(p).life;
    (total <= old || can_gain_life(st, p)) && (total >= old || can_lose_life(st, p))
}

/// CR 119.4, 119.4b, 119.8: can `p` pay `n` life? Always 0; more only with that much life
/// and while they can lose life.
pub fn can_pay_life(st: &GameState, p: PlayerId, n: u32) -> bool {
    n == 0 || (n <= st.player(p).life.max(0) as u32 && can_lose_life(st, p))
}

/// CR 601.2h, 602.2b, 605.3. Payments during resolution and special
/// actions are distinct from costs to cast spells or activate abilities.
pub(crate) fn allows_action_life(st: &GameState, p: PlayerId, mana_ability: bool) -> bool {
    !about(st, p).any(|r| match r.rule {
        PlayerRule::CantChangeLife { loss: true, .. } => true,
        PlayerRule::CantPayLifeForActions { mana_abilities } => !mana_ability || *mana_abilities,
        _ => false,
    })
}

pub(crate) fn allows_action_sacrifice(st: &GameState, p: PlayerId, id: ObjectId) -> bool {
    !about(st, p).any(|r| match r.rule {
        PlayerRule::CantSacrificeForActions { nonland: true } => {
            !crate::layers::chars(st, id).is(card_model::CardType::Land)
        }
        PlayerRule::CantSacrificeForActions { nonland: false } => {
            crate::layers::chars(st, id).is(card_model::CardType::Creature)
        }
        _ => false,
    })
}

/// CR 702.11d. Keep the restricted versions separate from
/// unconditional hexproof for testing the targeting source.
pub(crate) fn hexproof_from(st: &GameState, p: PlayerId) -> Vec<card_model::Quality> {
    about(st, p)
        .filter_map(|r| match r.rule {
            PlayerRule::HexproofFrom(q) => Some(*q),
            _ => None,
        })
        .collect()
}

/// CR 609.4. Only targeting legality changes. None means the
/// protected player, Some means a permanent that player controls.
pub(crate) fn ignores_hexproof(
    st: &GameState,
    by: PlayerId,
    protected: PlayerId,
    creature: Option<bool>,
) -> bool {
    use card_model::HexproofException::*;
    about(st, protected).any(|r| {
        let PlayerRule::IgnoreHexproof { scope, anyone } = r.rule else {
            return false;
        };
        (*anyone || r.controller == by)
            && match creature {
                None => *scope != Creatures,
                Some(is_creature) => is_creature || *scope == PlayersAndPermanents,
            }
    })
}

pub(crate) fn creature_ward_disabled(st: &GameState, controller: PlayerId) -> bool {
    about(st, controller).any(|r| matches!(r.rule, PlayerRule::DisableCreatureWard))
}

/// CR 702.11c: `p` has hexproof.
pub fn has_hexproof(st: &GameState, p: PlayerId) -> bool {
    about(st, p).any(|r| matches!(r.rule, PlayerRule::Hexproof))
}

/// CR 702.18a: `p` has shroud.
pub fn has_shroud(st: &GameState, p: PlayerId) -> bool {
    about(st, p).any(|r| matches!(r.rule, PlayerRule::Shroud))
}

/// CR 702.16b, 702.16e: the qualities `p` has protection from (D-108).
pub fn protections(st: &GameState, p: PlayerId) -> Vec<card_model::Quality> {
    about(st, p)
        .filter_map(|r| match r.rule {
            PlayerRule::Protection(card_model::Quality::ChosenCardType) => {
                crate::chosen::card_type_quality(crate::chosen::of_source(st, r.source))
            }
            PlayerRule::Protection(q) => Some(r.bind_player(*q)),
            _ => None,
        })
        .collect()
}

/// CR 402.3, 613.11. Recompute from the current sources. Cache
/// only whether such a rule can occur in this game (D-1720).
pub(crate) fn revealed_hands(st: &GameState) -> u8 {
    if !*st.has_hand_reveal.get_or_init(|| {
        st.catalog.defs.iter().any(|d| {
            d.abilities.iter().any(|a| {
                matches!(
                    a,
                    AbilityDef::PlayerRule {
                        rule: PlayerRule::HandRevealed,
                        ..
                    }
                )
            })
        })
    }) {
        return 0;
    }
    let mut mask = 0u8;
    for rule in in_force(st)
        .iter()
        .filter(|r| matches!(r.rule, PlayerRule::HandRevealed))
    {
        for p in &st.players {
            if rule.about(p.id) {
                mask |= 1 << p.id.0;
            }
        }
    }
    mask
}

/// CR 400.7, 701.20. A change in the set of public hands
/// affects the whole hand. Otherwise only new objects are shown.
/// Check after each complete frame so simultaneous departures
/// cannot expose cards that enter a now-private hand.
pub(crate) fn sync_revealed_hands(st: &mut GameState, before: u8, first_new: u32) -> u8 {
    let after = revealed_hands(st);
    if after == before && (after == 0 || first_new == st.next_object_id) {
        return after;
    }
    for i in 0..st.players.len() {
        let bit = 1u8 << i;
        if (before | after) & bit == 0 {
            continue;
        }
        let shown = after & bit != 0;
        let cards: Vec<_> = st.zones.hands[i]
            .iter()
            .copied()
            .filter(|id| {
                if shown {
                    before & bit == 0 || id.0 >= first_new
                } else {
                    !st.revealed_in_hand(*id) && id.0 < first_new
                }
            })
            .collect();
        if !cards.is_empty() {
            crate::actions::execute(
                st,
                crate::actions::GameAction::HandVisibility {
                    player: PlayerId(i as u8),
                    cards,
                    shown,
                },
            );
        }
    }
    after
}

mod library;
pub use library::library_top;
pub(crate) use library::{
    has_library_cards, library_cards, library_cut, library_size, searched_library,
};

/// CR 401.5: may `viewer` see the top card of `owner`'s library now? Everyone, if `owner`
/// plays with it revealed. Private permissions are checked against
/// the viewer and the library owner separately.
///
/// While a spell is being cast or an ability activated, no top card is shown (CR 401.5: a
/// new top card is not revealed until the spell becomes cast). The engine doesn't remember
/// which card was on top as the cast began, so it shows none until the cast is complete.
pub fn sees_library_top(st: &GameState, viewer: PlayerId, owner: PlayerId) -> bool {
    library_top_seen_by(st, Some(viewer), owner)
}

/// [`sees_library_top`] for a viewer who may not be a player (`None`: a spectator, who sees
/// it only if it is revealed to everyone).
pub fn library_top_seen_by(st: &GameState, viewer: Option<PlayerId>, owner: PlayerId) -> bool {
    if casting(st) || st.hidden_top == Some(owner) {
        return false;
    }
    in_force(st).iter().any(|r| match r.rule {
        PlayerRule::TopCardRevealed => r.about(owner),
        PlayerRule::LookAtTopCard => r.about(owner) && viewer == Some(owner),
        PlayerRule::PlayAffectedLibraryTop => {
            r.affected_player == Some(owner) && viewer == Some(r.controller)
        }
        _ => false,
    })
}

/// A spell is being cast or an ability activated (CR 601.2, 602.2).
pub(crate) fn casting(st: &GameState) -> bool {
    st.frames.iter().any(|f| {
        matches!(
            f,
            crate::frames::Frame::Cast(c)
                if matches!(
                    c.source,
                    crate::frames::CastSource::Card(_)
                        | crate::frames::CastSource::Face { .. }
                        | crate::frames::CastSource::Ability { .. }
                )
        )
    })
}

/// The zone `card` is in, as a zone a rule may let its owner play it from.
fn play_zone(st: &GameState, card: ObjectId) -> Option<PlayZone> {
    let o = st.object(card);
    match o.zone {
        Zone::Graveyard => Some(PlayZone::Graveyard),
        Zone::Exile => Some(PlayZone::Exile),
        Zone::Library if library_top(st, o.owner) == Some(card) => Some(PlayZone::LibraryTop),
        _ => None,
    }
}

/// CR 601.3 / 116.2a: does a rule let `p` play (a land) or cast (anything else) `card` from
/// the zone it is in — their graveyard, exile, the top of their library? (From the hand,
/// and a commander from the command zone, the game's own rules allow it.)
/// A permission may refer to linked cards regardless of their owner.
pub fn may_play_from(st: &GameState, p: PlayerId, card: ObjectId) -> bool {
    may_play_face_from(st, p, card, 0)
}

/// [`may_play_from`] for one face of the card (0 = its front): a rule about "lands" or
/// "creature spells" is judged by the face that would be played or cast (CR 601.3e,
/// 712.8c, 712.9: "you may play lands from your graveyard" lets a modal double-faced card
/// be played as its land face, not cast as its spell face).
pub fn may_play_face_from(st: &GameState, p: PlayerId, card: ObjectId, face: u8) -> bool {
    let rules: Vec<InForce<'_>> = about(st, p).collect();
    may_play_with(st, p, card, face, &rules)
        || (linked_life_cost(st, p, card).is_some()
            && crate::layers::chars_as(st, card, face).is(CardType::Land))
        || (exiled_free_cost(st, p, card, face, true).is_some()
            && crate::layers::chars_as(st, card, face).is(CardType::Land))
        || (library_top(st, p) == Some(card)
            && crate::layers::chars_as(st, card, face).is(CardType::Land)
            && library_life_cost(st, p, card).is_some())
}

/// CR 723.3c. Permission follows control of the prepared permanent.
pub(crate) fn may_cast_prepared(st: &GameState, p: PlayerId, card: ObjectId) -> bool {
    st.prepared_source(card).is_some_and(|source| {
        st.object(source).zone == Zone::Battlefield && crate::layers::controller_of(st, source) == p
    })
}

/// CR 118.9, 601.3, 611.2c. A permanent or lasting effect grants both
/// top-card visibility and this alternative cost. A second active
/// copy offers the identical payment, so one option suffices.
pub(crate) fn library_life_cost(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
) -> Option<card_model::AbilityId> {
    if library_top(st, p) != Some(card) || st.object(card).face_down.is_some() {
        return None;
    }
    about(st, p)
        .filter(|r| {
            matches!(r.rule, PlayerRule::LookAtTopCard)
                && r.controller == p
                && st
                    .objects
                    .get(&r.source)
                    .is_some_and(|o| o.zone == Zone::Battlefield)
                && controller_of(st, r.source) == p
        })
        .find_map(|r| {
            abilities(st, r.source).into_iter().find_map(|(id, a)| {
                matches!(
                    a,
                    AbilityDef::AlternativeCost(card_model::AltCost {
                        kind: card_model::AltKind::LibraryTopLife,
                        ..
                    })
                )
                .then_some(id)
            })
        })
        .or_else(|| {
            lasting_abilities(st).find_map(|(e, i, a)| {
                (e.controller == p
                    && matches!(
                        a,
                        AbilityDef::AlternativeCost(card_model::AltCost {
                            kind: card_model::AltKind::LibraryTopLife,
                            ..
                        })
                    ))
                .then_some(e.abilities[i])
            })
        })
}

/// CR 607.2b. The permission follows control of the exact
/// permanent. It need not have retained the replacement itself.
pub(crate) fn linked_life_cost(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
) -> Option<card_model::AbilityId> {
    let o = st.object(card);
    if p != st.turn.active || o.zone != Zone::Exile || o.face_down.is_some() {
        return None;
    }
    let crate::objects::SpecialExile::Linked { source, ability } = o.special_exile? else {
        return None;
    };
    if ability.granted
        || ability.gained_from.is_some()
        || st.objects.get(&source)?.zone != Zone::Battlefield
        || controller_of(st, source) != p
    {
        return None;
    }
    abilities(st, source).into_iter().find_map(|(id, a)| {
        (st.catalog.printed_text(id.card) == st.catalog.printed_text(ability.card)
            && matches!(
                a,
                AbilityDef::AlternativeCost(card_model::AltCost {
                    kind: card_model::AltKind::LinkedExileLife,
                    ..
                })
            ))
        .then_some(id)
    })
}

/// CR 607.1c, 611.2c. A rule about cards exiled with a source
/// consults its current links. Most choices cover a fixed group.
pub(crate) fn exile_choice_contains(
    st: &GameState,
    effect: &crate::effects::Lasting,
    ability: card_model::AbilityId,
    card: ObjectId,
) -> bool {
    effect.objects.contains(&card)
        || matches!(
            st.catalog.ability(ability),
            AbilityDef::AlternativeCost(card_model::AltCost {
                kind: card_model::AltKind::ExileChoice(
                    card_model::ExileChoice::LinkedSpell | card_model::ExileChoice::LinkedCard
                ),
                ..
            })
        ) && matches!(st.object(card).special_exile,
            Some(crate::objects::SpecialExile::Linked {source, ability:linked})
            if source==effect.source && st.catalog.printed_text(linked.card)==st.catalog.printed_text(ability.card)
                && !linked.granted && linked.gained_from.is_none())
}

/// CR 406.3, 607.2a. A permission to play a linked card
/// does not transfer the original viewer's right to inspect it.
pub(crate) fn private_linked_price(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
) -> Option<card_model::AbilityId> {
    let o = st.object(card);
    if !o.exile_viewers.contains(&p)
        || !matches!(
            o.special_exile,
            Some(crate::objects::SpecialExile::Linked { .. })
        )
    {
        return None;
    }
    lasting_abilities(st).find_map(|(effect, i, a)| {
        (effect.controller == p
            && matches!(
                a,
                AbilityDef::AlternativeCost(card_model::AltCost {
                    kind: card_model::AltKind::ExileChoice(card_model::ExileChoice::LinkedCard),
                    ..
                })
            )
            && exile_choice_contains(st, effect, effect.abilities[i], card))
        .then_some(effect.abilities[i])
    })
}

/// D-1218. Each object in a group was freshly exiled by one
/// resolving activation. Spending its grant consumes only that group.
pub(crate) fn single_exile_cast(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
) -> Option<card_model::AbilityId> {
    if st.object(card).zone != Zone::Exile {
        return None;
    }
    lasting_abilities(st).find_map(|(effect, i, a)| {
        (effect.controller == p
            && effect.objects.contains(&card)
            && matches!(
                a,
                AbilityDef::PlayerRule {
                    rule: PlayerRule::CastOneExiledSpell,
                    ..
                }
            ))
        .then_some(effect.abilities[i])
    })
}

/// D-956. A permission may cover another player's face-up cards.
pub(crate) fn exile_choices(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
) -> Vec<card_model::AbilityId> {
    let o = st.object(card);
    if o.zone != Zone::Exile || o.face_down.is_some() || o.spell_copy {
        return Vec::new();
    }
    let mut choices = Vec::new();
    for (effect, i, a) in lasting_abilities(st) {
        let AbilityDef::AlternativeCost(card_model::AltCost {
            kind: card_model::AltKind::ExileChoice(choice),
            ..
        }) = a
        else {
            continue;
        };
        if effect.controller != p || !exile_choice_contains(st, effect, effect.abilities[i], card) {
            continue;
        }
        if matches!(
            choice,
            card_model::ExileChoice::SpellType(_) | card_model::ExileChoice::LinkedSpell
        ) {
            let spell = crate::layers::chars_as(st, card, face);
            if spell.is(CardType::Land)
                || matches!(choice, card_model::ExileChoice::SpellType(kind) if !spell.is(*kind))
            {
                continue;
            }
        }
        // Multiple copies of a trigger can give interchangeable
        // prices. Each use still consumes only one allowance.
        if !choices.contains(&effect.abilities[i]) {
            choices.push(effect.abilities[i]);
        }
    }
    choices
}

/// CR 400.7, 611.2c. The permission covers precisely the cards
/// remembered by the lasting effect. A cast-only grant excludes lands.
/// CR 601.3e. A spell may have a different type from its front face.
/// CR 712.9. A modal land play also uses the proposed face.
fn exiled_free_cost(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
    land_play: bool,
) -> Option<card_model::AbilityId> {
    let o = st.objects.get(&card)?;
    if o.zone != Zone::Exile || o.face_down.is_some() || o.spell_copy {
        return None;
    }
    lasting_abilities(st).find_map(|(effect, i, a)| {
        if effect.controller != p || !effect.objects.contains(&card) {
            return None;
        }
        let AbilityDef::AlternativeCost(card_model::AltCost {
            kind: card_model::AltKind::WithoutManaCost(from),
            ..
        }) = a
        else {
            return None;
        };
        let applies = match from {
            card_model::FreeCast::Exile { lands } => !land_play || *lands,
            card_model::FreeCast::ExileOwnedOrLesser => {
                let limit = effect.fixed_count?;
                o.owner == p || crate::layers::chars_as(st, card, face).mana_value() < limit
            }
            card_model::FreeCast::ExileArtifactSubtype(kind) if !land_play => {
                let c = crate::layers::chars_as(st, card, face);
                !c.is(CardType::Land) && c.has_subtype(kind.name())
            }
            card_model::FreeCast::ExileInstantSorcery if !land_play => {
                let c = crate::layers::chars_as(st, card, face);
                !c.is(CardType::Land) && (c.is(CardType::Instant) || c.is(CardType::Sorcery))
            }
            _ => false,
        };
        applies.then_some(effect.abilities[i])
    })
}

/// CR 118.9a, 601.3. Use the proposed spell's characteristics. The
/// caller independently checks permission to cast from this zone.
pub(crate) fn matching_free_cost(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
) -> Option<card_model::AbilityId> {
    if !st.lasting.is_empty() {
        let spell = crate::layers::chars_as(st, card, face);
        if let Some(price) = st
            .lasting
            .iter()
            .find_map(|e| e.next_creature_price(st, p, &spell))
        {
            return Some(price);
        }
    }
    let view = crate::layers::view(st);
    st.zones.battlefield.iter().find_map(|id| {
        let c = view.get(id)?;
        if c.controller != p {
            return None;
        }
        c.abilities.iter().copied().find(|&a| {
            let AbilityDef::AlternativeCost(card_model::AltCost {
                kind: card_model::AltKind::WithoutManaCost(price),
                ..
            }) = st.catalog.ability(a)
            else {
                return false;
            };
            let (kind, creature) = match price {
                card_model::FreeCast::Subtype(kind) => (kind, false),
                card_model::FreeCast::CreatureSubtype(kind) => (kind, true),
                _ => return false,
            };
            let spell = crate::layers::chars_as(st, card, face);
            (!creature || spell.is(card_model::CardType::Creature))
                && spell.has_subtype(kind.name())
        })
    })
}

/// CR 607.2a, 611.3. Only this source's printed link grants a
/// permission. Count permanents, including kindred permanents, once
/// each. The limit concerns the spell, not the front face in exile.
pub(crate) fn linked_price(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
) -> Option<(ObjectId, card_model::AbilityId)> {
    let o = st.object(card);
    let crate::objects::SpecialExile::Linked { source, ability } = o.special_exile? else {
        return None;
    };
    if o.zone != Zone::Exile
        || o.face_down.is_some()
        || o.arrived.turn != st.turn.turn_number
        || ability.granted
        || ability.gained_from.is_some()
        || st.objects.get(&source)?.zone != Zone::Battlefield
    {
        return None;
    }
    let board = crate::layers::view(st);
    let host = board.get(&source)?;
    if host.controller != p {
        return None;
    }
    host.abilities.iter().find_map(|&id| {
        let AbilityDef::AlternativeCost(card_model::AltCost {
            kind: card_model::AltKind::LimitedPrice(card_model::LimitedPrice::LinkedThisTurn(a, b)),
            ..
        }) = st.catalog.ability(id)
        else {
            return None;
        };
        if st.catalog.printed_text(id.card) != st.catalog.printed_text(ability.card)
            || st
                .used_play_rules
                .contains(&(source, st.catalog.printed_ability(id)))
        {
            return None;
        }
        let spell = crate::layers::chars_as(st, card, face);
        let limit = st
            .zones
            .battlefield
            .iter()
            .filter(|id| {
                board.get(id).is_some_and(|c| {
                    c.controller == p && (c.has_subtype(a.name()) || c.has_subtype(b.name()))
                })
            })
            .count();
        (!spell.is(CardType::Land) && spell.mana_value() <= limit as u32).then_some((source, id))
    })
}

/// D-517, D-1242. Except for the linked price, the calling route
/// separately checks the zone permission. A fixed mana price has
/// no per-turn limit.
pub(crate) fn battlefield_prices(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
) -> Vec<(ObjectId, card_model::AbilityId)> {
    use card_model::LimitedPrice::*;
    let o = st.object(card);
    let hand = o.owner == p && o.zone == Zone::Hand;
    let mut out = Vec::new();
    let board = crate::layers::view(st);
    for &source in &st.zones.battlefield {
        let Some(c) = board.get(&source) else {
            continue;
        };
        if c.controller != p {
            continue;
        }
        for &ability in &c.abilities {
            let AbilityDef::AlternativeCost(alt) = st.catalog.ability(ability) else {
                continue;
            };
            let card_model::AltKind::LimitedPrice(price) = &alt.kind else {
                let grant = match alt.kind {
                    card_model::AltKind::FixedSpellPrice
                    | card_model::AltKind::PermanentEnergyPrice => None,
                    card_model::AltKind::Prowl(Some(kind)) => Some(kind),
                    _ => continue,
                };
                let spell = crate::layers::chars_as(st, card, face);
                if !spell.is(card_model::CardType::Land)
                    && (!matches!(alt.kind, card_model::AltKind::PermanentEnergyPrice)
                        || spell.is_permanent_type())
                    && grant.is_none_or(|kind| spell.has_subtype(kind.name()))
                    && !out.contains(&(source, ability))
                {
                    out.push((source, ability));
                }
                continue;
            };
            if (price.your_turn() && st.turn.active != p)
                || st
                    .used_play_rules
                    .contains(&(source, st.catalog.printed_ability(ability)))
            {
                continue;
            }
            let spell = crate::layers::chars_as(st, card, face);
            use card_model::CardType;
            let fits = match price {
                TimeCounters => {
                    spell.mana_value()
                        <= st.object(source).counters_of(card_model::CounterKind::TIME)
                }
                ColorlessInHand => hand && spell.colors.is_empty(),
                NotOwned { max } => o.owner != p && spell.mana_value() <= *max,
                Exile { creatures, .. } => {
                    o.zone == Zone::Exile && (!*creatures || spell.is(CardType::Creature))
                }
                HandOrTop => hand || library_top(st, p) == Some(card),
                HandInstantOrSorcery => {
                    hand && (spell.is(CardType::Instant) || spell.is(CardType::Sorcery))
                }
                HandNoncreatureOr(kind) => {
                    hand && (!spell.is(CardType::Creature) || spell.has_subtype(kind.name()))
                }
                LifeFromHand => hand,
                LifeForEnchantment => spell.is(CardType::Enchantment),
                LinkedThisTurn(..) => linked_price(st, p, card, face) == Some((source, ability)),
            };
            if fits && !spell.is(CardType::Land) && !out.contains(&(source, ability)) {
                out.push((source, ability));
            }
        }
    }
    out
}

/// CR 118.9a. Equivalent permissions offer one alternative payment.
/// A permanent's permission follows its current controller, whereas
/// a lasting permission can outlive the source which created it.
pub(crate) fn free_cast_cost(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
) -> Option<card_model::AbilityId> {
    let o = st.object(card);
    match o.zone {
        Zone::Exile => exiled_free_cost(st, p, card, face, false),
        Zone::Hand if o.owner == p && o.face_down.is_none() => {
            let view = crate::layers::view(st);
            let free = |a: &card_model::AbilityId| {
                matches!(
                    st.catalog.ability(*a),
                    AbilityDef::AlternativeCost(card_model::AltCost {
                        kind: card_model::AltKind::WithoutManaCost(card_model::FreeCast::Hand),
                        ..
                    })
                )
            };
            st.zones
                .battlefield
                .iter()
                .find_map(|id| {
                    let c = view.get(id)?;
                    if c.controller != p {
                        return None;
                    }
                    c.abilities.iter().copied().find(free)
                })
                .or_else(|| {
                    crate::effects::emblems(st)
                        .into_iter()
                        .filter(|&id| st.object(id).owner == p)
                        .find_map(|id| {
                            crate::layers::chars(st, id)
                                .abilities
                                .into_iter()
                                .find(free)
                        })
                })
                .or_else(|| {
                    st.lasting
                        .iter()
                        .filter(|e| e.controller == p)
                        .find_map(|e| e.abilities.iter().copied().find(free))
                })
        }
        _ => None,
    }
}

/// May `p` play or cast `card` with face `face` up from where it is now: from their hand,
/// a card they sent on an Adventure (CR 716.3d: as itself, never as the Adventure again),
/// or where a rule lets them ([`may_play_face_from`]). (A commander in the command zone is
/// the casting rules' own business, CR 903.8.)
pub fn may_play_face(st: &GameState, p: PlayerId, card: ObjectId, face: u8) -> bool {
    let o = st.object(card);
    (o.zone == Zone::Hand && o.owner == p)
        || (o.zone == Zone::Exile
            && face == 0
            && (o.adventure == Some(p) || may_cast_prepared(st, p, card)))
        || may_play_face_from(st, p, card, face)
}

pub(crate) fn private_play(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
) -> Option<card_model::ExilePlay> {
    let o = st.object(card);
    match o.special_exile {
        Some(crate::objects::SpecialExile::PrivatePlay { player, permission })
            if player == p && o.zone == Zone::Exile =>
        {
            // CR 205.3m, 601.2e. This includes kindreds and uses
            // current control and subtypes, independent of who can look.
            if let Some(kind) = permission.requires_control {
                let board = crate::layers::view(st);
                if !st.zones.battlefield.iter().any(|id| {
                    board
                        .get(id)
                        .is_some_and(|c| c.controller == p && c.has_subtype(kind.name()))
                }) {
                    return None;
                }
            }
            Some(permission)
        }
        Some(crate::objects::SpecialExile::Linked { source, ability })
            if o.zone == Zone::Exile
                && o.exile_viewers.contains(&p)
                && !ability.granted
                && ability.gained_from.is_none()
                && about(st, p).any(|r| {
                    r.source == source
                        && matches!(r.rule, PlayerRule::ClassExile)
                        && r.printed.is_some_and(|id| {
                            st.catalog.printed_text(id) == st.catalog.printed_text(ability.card)
                        })
                }) =>
        {
            Some(card_model::ExilePlay {
                spend: card_model::ExileSpend::AnyColor,
                ..Default::default()
            })
        }
        _ => None,
    }
}

/// CR 118.14, 611.3. Recheck the card each time, before it
/// moves to the stack and loses the counter (CR 122.2).
fn marked_exile(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    kind: card_model::CounterKind,
) -> bool {
    let o = st.object(card);
    o.zone == Zone::Exile
        && o.owner != p
        && !o.spell_copy
        && o.face_down.is_none()
        && o.counters_of(kind) > 0
}

/// CR 400.7, 607.2a. The same printed pair governs the zone,
/// timing and spending permissions. Recheck the actual object in
/// exile. A later incarnation of either card has a different ID.
fn linked_spell(st: &GameState, r: &InForce<'_>, card: ObjectId) -> bool {
    let o = st.object(card);
    let Some(crate::objects::SpecialExile::Linked { source, ability }) = o.special_exile else {
        return false;
    };
    o.zone == Zone::Exile
        && !o.spell_copy
        && o.face_down.is_none()
        && source == r.source
        && !ability.granted
        && ability.gained_from.is_none()
        && r.printed.is_some_and(|printed| {
            st.catalog.printed_text(ability.card) == st.catalog.printed_text(printed)
        })
        && matches!(
            st.catalog.ability(ability),
            AbilityDef::Triggered {
                body: card_model::Body::Effect(card_model::Mode {
                    effect: card_model::Effect::Imprint(_),
                    ..
                }),
                ..
            }
        )
}

/// D-526. The permission and spending option apply to
/// exactly the same objects. Capture before moving to stack.
pub(crate) fn exile_any_type(st: &GameState, p: PlayerId, card: ObjectId) -> bool {
    private_play(st, p, card).is_some_and(|rule| rule.spend == card_model::ExileSpend::AnyType)
        || st.object(card).zone == Zone::Exile
            && about(st, p).any(|r| {
                if matches!(r.rule, PlayerRule::CastLinkedWithFlash) {
                    return linked_spell(st, &r, card);
                }
                if let PlayerRule::PlayOthersMarked(kind) = r.rule {
                    return marked_exile(st, p, card, *kind);
                }
                r.objects.contains(&card)
                    && matches!(
                        r.rule,
                        PlayerRule::PlayThose {
                            zone: PlayZone::Exile,
                            cards,
                            any_type: true,
                            ..
                        } if card_model::Selector::all_spells(cards)
                    )
            })
}

/// CR 114.4, 400.7. An emblem remembers the particular permanent
/// that entered. Control changes and departure do not move the grant.
/// Only face-up cards exiled by the printed abilities are covered.
fn emblem_exile(st: &GameState, emblem: ObjectId, card: ObjectId) -> bool {
    let o = st.object(card);
    let Some(crate::objects::SpecialExile::Linked { source, ability }) = o.special_exile else {
        return false;
    };
    o.zone == Zone::Exile
        && o.face_down.is_none()
        && !o.spell_copy
        && !ability.granted
        && ability.gained_from.is_none()
        && st.objects.get(&emblem).is_some_and(|e| {
            e.emblem.is_some()
                && e.linked_choices.iter().any(|link| {
                    link.matches(
                        st.catalog.printed_ability(ability),
                        crate::objects::LinkedValue::Permanent(source),
                    )
                })
        })
}

/// D-837, D-2428. Check only the spell being paid for, before
/// it moves from its permitted zone to the stack.
pub(crate) fn permission_any_color(st: &GameState, p: PlayerId, card: ObjectId) -> bool {
    let o = st.object(card);
    if o.zone == Zone::Library {
        return library_top(st, o.owner) == Some(card)
            && about(st, p).any(|r| {
                matches!(r.rule, PlayerRule::PlayAffectedLibraryTop)
                    && r.affected_player == Some(o.owner)
            });
    }
    st.object(card).zone == Zone::Exile
        && st.object(card).special_exile
            == Some(crate::objects::SpecialExile::CastAnyColor { player: p })
        || private_play(st, p, card)
            .is_some_and(|rule| rule.spend == card_model::ExileSpend::AnyColor)
        || st.object(card).zone == Zone::Exile
            && about(st, p).any(|r| {
                matches!(r.rule, PlayerRule::PlayEmblemExile) && emblem_exile(st, r.source, card)
                    || matches!(r.rule, PlayerRule::PlayLinkedAnyColor)
                        && linked_spell(st, &r, card)
                    || r.objects.contains(&card)
                        && matches!(
                            r.rule,
                            PlayerRule::PlayThose {
                                zone: PlayZone::Exile,
                                any_color: true,
                                ..
                            }
                        )
            })
}

/// D-1535. Retain the spending rule on the spell itself when it
/// becomes a new object on the stack. It ends with this cast.
pub(crate) fn exile_colorless_as_color(st: &GameState, p: PlayerId, card: ObjectId) -> bool {
    let Some(o) = st.objects.get(&card) else {
        return false;
    };
    match o.zone {
        Zone::Stack => {
            o.special_exile
                == Some(crate::objects::SpecialExile::CastColorlessAsColor { player: p })
        }
        Zone::Exile => about(st, p).any(|r| {
            r.objects.contains(&card)
                && matches!(
                    r.rule,
                    PlayerRule::PlayThose {
                        zone: PlayZone::Exile,
                        colorless_as_color: true,
                        ..
                    }
                )
        }),
        _ => false,
    }
}

fn may_play_with(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
    rules: &[InForce<'_>],
) -> bool {
    let Some(o) = st.objects.get(&card) else {
        return false;
    };
    if o.spell_copy {
        return false; // A copy isn't a card in exile (CR 723.3c).
    }
    let Some(zone) = play_zone(st, card) else {
        return false;
    };
    if zone == PlayZone::Exile
        && (o.special_exile == Some(crate::objects::SpecialExile::SearchGrant { player: p })
            || private_play(st, p, card).is_some_and(|rule| {
                if !rule.cast_only {
                    return true;
                }
                let proposed = crate::layers::chars_as(st, card, face);
                !proposed.is(card_model::CardType::Land)
                    && (!rule.creature_only || proposed.is(card_model::CardType::Creature))
                    && (!rule.permanent_only || proposed.is_permanent_type())
            }))
    {
        return true;
    }
    // D-103: "you may play those cards" — exactly the cards a lasting effect is about,
    // whoever owns them (CR 611.2c; a card that moved since is a new object, CR 400.7).
    let those = rules.iter().any(|r| match r.rule {
        // CR 400.7, 701.18b. An opposing spell with a surcharge
        // has an explicit ZoneCast route. Lands never use that route.
        PlayerRule::ZoneSpell(card_model::ZoneSpell::OwnedExile { opponent_more }) => {
            zone == PlayZone::Exile && o.owner == p && o.face_down.is_none()
                && r.objects.contains(&card)
                && (*opponent_more == 0 || r.controller == p
                    || crate::layers::chars_as(st,card,face).is(CardType::Land))
        }
        PlayerRule::PlayAffectedLibraryTop => {
            zone == PlayZone::LibraryTop && r.affected_player == Some(o.owner)
        }
        PlayerRule::PlayOthersMarked(kind) => marked_exile(st, p, card, *kind),
        // D-569. Control can change without breaking the link.
        PlayerRule::PlayLatestExile => zone == PlayZone::Exile && r.objects.contains(&card),
        PlayerRule::CastOneExiledSpell => {
            zone == PlayZone::Exile && r.objects.contains(&card) && {
                let proposed = crate::layers::chars_as(st, card, face);
                !proposed.is(CardType::Land)
                    && (proposed.is(CardType::Instant) || proposed.is(CardType::Sorcery))
            }
        }
        PlayerRule::PlayEmblemExile => emblem_exile(st,r.source,card),
        PlayerRule::PlayLinkedAnyColor => linked_spell(st,r,card),
        PlayerRule::CastLinkedWithFlash => linked_spell(st,r,card)
            && !crate::layers::chars_as(st,card,face).is(CardType::Land),
        PlayerRule::PlayLinked => {
            zone == PlayZone::Exile
                && matches!(o.special_exile,
                Some(crate::objects::SpecialExile::Linked { source, ability })
                    if source == r.source && Some(st.catalog.printed_text(ability.card)) == r.printed.map(|id| st.catalog.printed_text(id))
                        && !ability.granted && ability.gained_from.is_none())
        }
        // CR 702.185a–b. The exile turn itself is too early.
        // A different permission may still allow the card sooner.
        PlayerRule::PlayWarped => {
            zone == PlayZone::Exile
                && o.owner == p
                && o.arrived.turn != st.turn.turn_number
                && r.objects.contains(&card)
        }
        PlayerRule::PlayThose {
            zone: z,
            or_exile,
            cards,
            ..
        } => {
            (*z == zone || (*or_exile && zone == PlayZone::Exile))
                && r.objects.contains(&card)
                && (cards.is_empty()
                    || cards.iter().any(|s| {
                        let s = crate::chosen::bind_for(st, s, r.source);
                        crate::targeting::card_matches_as(st, card, face, &s)
                    }))
        }
        _ => false,
    });
    if those {
        return true;
    }
    // Every other rule is about the player's own zones.
    if o.owner != p {
        return false;
    }
    // CR 702.187c. Mayhem without a price permits a normal land play.
    // Check the current graveyard abilities after continuous effects.
    if zone == PlayZone::Graveyard
        && face == 0
        && o.arrived.discarded
        && o.arrived.turn == st.turn.turn_number
        && crate::layers::abilities(st, card)
            .into_iter()
            .any(|(_, ability)| matches!(ability, AbilityDef::MayhemPlay))
    {
        return true;
    }
    // CR 601.3e, 702.127a, 709.3a. Aftermath is a permission
    // for the indicated half, independent of alternative costs.
    // Apply any graveyard effects to the proposed half.
    if zone == PlayZone::Graveyard
        && face == 2
        && st.card_def(card).layout == card_model::Layout::Split
        && st
            .card_def(card)
            .abilities
            .iter()
            .any(|a| matches!(a, AbilityDef::Aftermath))
        && crate::layers::chars_as(st, card, face)
            .abilities
            .into_iter()
            .any(|a| matches!(st.catalog.ability(a), AbilityDef::Aftermath))
    {
        return true;
    }
    // What a rule would match: a card in that zone. (Cheap tests first.)
    let ruled = |st: &GameState| {
        rules.iter().any(|r| match r.rule {
            PlayerRule::PlayFrom { zone: z, cards } => {
                *z == zone
                    && cards.iter().any(|s| {
                        // "Creature spells of the chosen type" (CR 607.2d).
                        let s = crate::chosen::bind_for(st, s, r.source);
                        crate::targeting::card_matches_as(st, card, face, &s)
                    })
            }
            _ => false,
        })
    };
    // "You may cast this card from your graveyard": the card's own ability, which works
    // from that zone (CR 113.6f). D-2011. A resolving ability can
    // also grant this permission to a fixed set of graveyard cards.
    // CR 406.3a. A preview shows the prospective spell's characteristics
    // but it cannot give the face-down card itself a printed permission.
    let printed = !o
        .special_exile
        .is_some_and(crate::objects::SpecialExile::foretold)
        && st.card_def(card).abilities.iter().any(|a| {
            matches!(
                a,
                AbilityDef::PlayerRule {
                    rule: PlayerRule::PlayThisFrom(_),
                    ..
                }
            )
        });
    let granted =
        zone == PlayZone::Graveyard && st.continuous.iter().any(|e| e.affected.contains(&card));
    let own = (printed || granted)
        && abilities(st, card).into_iter().any(|(_, a)| match a {
            // CR 305.2, 712.9. The ordinary land timing and limits
            // are checked separately from this zone permission.
            AbilityDef::PlayerRule {
                rule: PlayerRule::PlayThisGraveyardCard,
                ..
            } => granted,
            AbilityDef::PlayerRule {
                rule: PlayerRule::PlayThisFrom(zones),
                only_if,
                ..
            } => {
                zones.contains(&zone)
                    && !crate::layers::chars_as(st, card, face).is(CardType::Land)
                    && crate::triggers::condition_holds(st, only_if.as_ref(), p, card)
            }
            _ => false,
        });
    own || ruled(st)
}

/// The cards outside `p`'s hand that a rule lets them play or cast now (whatever the
/// timing), in a stable order: graveyard (bottom up), exile, the top of their library.
pub fn playable_elsewhere(st: &GameState, p: PlayerId) -> Vec<ObjectId> {
    let rules: Vec<InForce<'_>> = about(st, p)
        .filter(|r| {
            matches!(
                r.rule,
                PlayerRule::LookAtTopCard
                    | PlayerRule::PlayAffectedLibraryTop
                    | PlayerRule::PlayFrom { .. }
                    | PlayerRule::PlayThose { .. }
                    | PlayerRule::PlayOthersMarked(_)
                    | PlayerRule::ZoneSpell(card_model::ZoneSpell::OwnedExile { .. })
                    | PlayerRule::PlayEmblemExile
                    | PlayerRule::PlayLinked
                    | PlayerRule::PlayLinkedAnyColor
                    | PlayerRule::CastLinkedWithFlash
                    | PlayerRule::PlayLatestExile
                    | PlayerRule::CastOneExiledSpell
                    | PlayerRule::PlayWarped
            )
        })
        .collect();
    let mut cards: Vec<ObjectId> = st.zones.graveyards[p.index()].clone();
    cards.extend(st.zones.exile.iter().copied());
    cards.extend(library_top(st, p));
    // D-2428. In timestamp order, include each authorized top card
    // at most once, even with several grants for the same player.
    for r in &rules {
        if matches!(r.rule, PlayerRule::PlayAffectedLibraryTop)
            && let Some(owner) = r.affected_player
            && let Some(card) = library_top(st, owner)
            && !cards.contains(&card)
        {
            cards.push(card);
        }
    }
    // Any face it may be played or cast with (CR 712.8b, 712.9).
    cards.retain(|&c| {
        core::iter::once(0)
            .chain(crate::frames::cast::castable_faces(st, c))
            .any(|f| {
                may_play_with(st, p, c, f, &rules)
                    || !exile_choices(st, p, c, f).is_empty()
                    || exiled_free_cost(st, p, c, f, false).is_some()
                    || linked_price(st, p, c, f).is_some()
            })
            || linked_life_cost(st, p, c).is_some()
            || (rules
                .iter()
                .any(|r| matches!(r.rule, PlayerRule::LookAtTopCard))
                && library_life_cost(st, p, c).is_some())
            || (!rules.is_empty()
                && crate::frames::cast::face_down_preview(st, c)
                    .is_some_and(|(_, down)| may_play_face_from(&down, p, c, 0)))
    });
    cards
}

/// Is `card` a land card (it is played, not cast)?
pub fn is_land(st: &GameState, card: ObjectId) -> bool {
    crate::layers::chars(st, card).is(CardType::Land)
}

/// CR 506.8a–g, 601.3, 602.5. Check when the action is offered.
/// A turn restriction still allows a response with a nonempty stack.
/// A phase restriction doesn't replace the normal timing of a spell.
pub(crate) fn within_restriction(st: &GameState, p: PlayerId, timing: card_model::Timing) -> bool {
    use crate::turn::Step;
    use card_model::{PhaseWindow as W, Timing};
    let (phase, yours) = match timing {
        Timing::DuringTurn { yours } => return st.active_turn_of(p, yours),
        Timing::DuringPhase { phase, yours } => (phase, yours),
        Timing::AnyPlayer
        | Timing::OpponentSorcery
        | Timing::Instant
        | Timing::Sorcery
        | Timing::Loyalty => return true,
    };
    if yours.is_some_and(|yours| !st.active_turn_of(p, yours)) {
        return false;
    }
    let step = st.turn.step;
    let before = |last| !st.turn.phases.combat_completed && (Step::Upkeep..=last).contains(&step);
    match phase {
        W::Upkeep => step == Step::Upkeep,
        W::EndStep => step == Step::End,
        W::Combat => (Step::BeginningOfCombat..=Step::EndOfCombat).contains(&step),
        W::CombatBeforeBlockers => matches!(step, Step::BeginningOfCombat | Step::DeclareAttackers),
        W::DeclareAttackers => step == Step::DeclareAttackers,
        W::DeclareBlockers => step == Step::DeclareBlockers,
        W::EndCombat => step == Step::EndOfCombat,
        W::BeforeAttackers => before(Step::BeginningOfCombat),
        W::BeforeBlockers => before(Step::DeclareAttackers),
        W::BeforeCombatDamage => before(Step::DeclareBlockers),
        W::BeforeCombatOrBeforeBlockers => {
            before(Step::PrecombatMain)
                || matches!(step, Step::BeginningOfCombat | Step::DeclareAttackers)
        }
    }
}

// ------------------------------------------------------------------ casting (D-109)

/// CR 702.61. A trigger or copy above the spell does not
/// suspend its restriction. Check the current spell characteristics,
/// including those of a copy, when an action could begin.
fn split_second(st: &GameState) -> bool {
    st.stack.iter().any(|item| {
        item.kind == crate::stack::StackKind::Spell
            && crate::layers::chars(st, item.id).has(card_model::Keyword::SplitSecond)
    })
}

/// When a player would begin to cast a spell (D-109).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastTime {
    /// With priority (CR 117.1a): the spell's timing applies.
    Priority,
    /// CR 702.190a. Priority during your declare blockers step.
    Sneak,
    /// While a spell or ability resolves and lets them cast it (CR 608.2g): timing doesn't
    /// apply, and nobody has priority — so nobody "could cast a sorcery" (CR 307.5).
    Resolving,
}

/// CR 601.3, 117.1a, 702.8a, 609.4, 101.2 (D-109): the one place that decides *when* `p`
/// may begin to cast face `face` of `card` and whether a rule forbids it — its timing
/// (instant, flash, or a permission to cast it as though it had flash) and every
/// prohibition in force ("can't cast …"), judged by the face being cast (601.3e) from the
/// zone it is in now. Where a card may be cast from at all is the permission side
/// ([`may_play_face`], a commander's command zone, an alternative cost such as flashback);
/// both are asked wherever a spell is offered, so a forbidden cast is never offered.
pub fn may_begin_to_cast(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
    when: CastTime,
) -> bool {
    cast_allowed(st, p, card, face, when, FlashCheck::IncludeConditional)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FlashCheck {
    UnconditionalOnly,
    IncludeConditional,
    GrantedByPermission,
}

/// CR 601.3b,e, 609.4. Evaluate the proposed spell, including
/// bestow. Ignore ordinary timing only for this one permission.
/// Explicit prohibitions still see the actual stack and phase.
pub(crate) fn may_cast_top_noncreature_as_flash(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
) -> bool {
    library_top(st, p) == Some(card)
        && !proposed_creature(st, p, card, face)
        && cast_allowed(
            st,
            p,
            card,
            face,
            CastTime::Priority,
            FlashCheck::GrantedByPermission,
        )
}

/// D-864, CR 601.3b. For a permitted cast with priority, is the
/// target-dependent exception the only applicable timing permission?
/// Ask while the card is still in the original zone.
pub(crate) fn needs_flash_target(st: &GameState, p: PlayerId, card: ObjectId, face: u8) -> bool {
    st.catalog
        .get(st.catalog.face(st.object(card).visible_card(), face))
        .abilities
        .iter()
        .any(|a| {
            matches!(
                a,
                AbilityDef::FlashTargetingCommander | AbilityDef::FlashTargetingControlledPermanent
            )
        })
        && !cast_allowed(
            st,
            p,
            card,
            face,
            CastTime::Priority,
            FlashCheck::UnconditionalOnly,
        )
}

/// CR 601.3b, 609.4. Use this additional cost only when no
/// unconditional timing permission allows the proposed cast.
pub(crate) fn required_flash_cost(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
) -> Option<&card_model::Cost> {
    let def = st
        .catalog
        .get(st.catalog.face(st.object(card).visible_card(), face));
    let cost = def.abilities.iter().find_map(|a| match a {
        AbilityDef::OptionalCost {
            kind: card_model::OptionalCostKind::PayForFlash,
            cost,
        } => Some(cost),
        _ => None,
    })?;
    (!cast_allowed(
        st,
        p,
        card,
        face,
        CastTime::Priority,
        FlashCheck::UnconditionalOnly,
    ))
    .then_some(cost)
}

/// CR 601.3, 702.48. Check ordinary timing in the original zone.
pub(crate) fn needs_offering(st: &GameState, p: PlayerId, card: ObjectId, face: u8) -> bool {
    st.catalog
        .get(st.catalog.face(st.object(card).visible_card(), face))
        .offering()
        .is_some()
        && !cast_allowed(
            st,
            p,
            card,
            face,
            CastTime::Priority,
            FlashCheck::UnconditionalOnly,
        )
}

fn cast_allowed(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
    when: CastTime,
    flash: FlashCheck,
) -> bool {
    if split_second(st) {
        return false;
    }
    let def = st
        .catalog
        .get(st.catalog.face(st.object(card).visible_card(), face));
    // CR 101.2, 702.127a. Even a free cast during resolution
    // cannot bypass the zone restriction of this half.
    if def.abilities.iter().any(|a| match a {
        // CR 109.5, 113.6f. Even when some other ability or effect
        // permits the cast, this must be the caster's own graveyard.
        AbilityDef::CastOnlyFromYourGraveyard => {
            let o = st.object(card);
            o.zone != Zone::Graveyard || o.owner != p
        }
        AbilityDef::Aftermath => st.object(card).zone != Zone::Graveyard,
        AbilityDef::CastTiming(t) => !within_restriction(st, p, *t),
        AbilityDef::CastIf(test) => !crate::layers::compare_players(st, p, *test),
        AbilityDef::CantCastIf(test) => crate::layers::compare_players(st, p, *test),
        _ => false,
    }) {
        return false;
    }
    let rules: Vec<InForce<'_>> = about(st, p)
        .filter(|r| {
            matches!(
                r.rule,
                PlayerRule::CantCast { .. }
                    | PlayerRule::CantCastLinkedName
                    | PlayerRule::CantCastNamed(_)
                    | PlayerRule::ChosenNameBan {
                        action: card_model::NamedAction::Cast,
                        ..
                    }
                    | PlayerRule::CastOnlyDuringOwnTurn
                    | PlayerRule::AdditionalSpellLimit(_)
                    | PlayerRule::CantCastAfterAttacking
                    | PlayerRule::ForbidManaValueAtMost(_)
                    | PlayerRule::ForbidChosenNoncreatureValue
                    | PlayerRule::NoncreatureManaLimit(_)
                    | PlayerRule::NoncreatureLandLimit
                    | PlayerRule::CastAsThoughFlash { .. }
                    | PlayerRule::CastLinkedWithFlash
            )
        })
        .collect();
    if when == CastTime::Sneak
        && (st.turn.active != p || st.turn.step != crate::turn::Step::DeclareBlockers)
    {
        return false;
    }
    let sorcery = when == CastTime::Priority && crate::frames::cast::sorcery_timing(st, p);
    // CR 117.1a / 702.8a / 609.4: a noninstant spell only at sorcery timing, unless it has
    // flash or a rule lets it be cast as though it had flash (CR 608.2g: no timing while
    // a resolving effect casts it).
    let c = crate::layers::chars_as(st, card, face);
    // A fixed mana value cannot escape a prohibition. For X spells,
    // the cast proposal checks targets and payment at a permitted value.
    if rules.iter().any(|r| {
        matches!(r.rule,PlayerRule::ForbidManaValueAtMost(max)
        if c.mana_value_with_x(0)<=*max && c.mana_value_with_x(1)==c.mana_value_with_x(0))
    }) {
        return false;
    }
    // D-2504. A variable mana value may escape the chosen value.
    // Enforce it on individual announcements below.
    if rules
        .iter()
        .any(|r| forbidden_value(st, r) == Some(c.mana_value_with_x(0)))
        && c.mana_value_with_x(1) == c.mana_value_with_x(0)
        && !proposed_creature(st, p, card, face)
    {
        return false;
    }
    // CR 601.3a. At minimum X is zero. The proposal will enforce
    // the upper bound on X, including when the minimum is higher.
    if rules
        .iter()
        .any(|r| noncreature_ceiling(st, p, r.rule).is_some_and(|max| c.mana_value_with_x(0) > max))
        && !proposed_creature(st, p, card, face)
    {
        return false;
    }
    if rules.iter().any(|r| {
        matches!(r.rule, PlayerRule::CantCastLinkedName)
            && r.printed.is_some_and(|printed| {
                st.linked_exile(r.source, printed).any(|id| {
                    combat_exile(st, id)
                        && printed_names(st.card_def(id)).any(|name| spell_has_name(def, &c, name))
                })
            })
    }) {
        return false;
    }
    // CR 201.2, 601.3, 709.3–4. The proposed face supplies its own
    // name. A fused spell has the names of both constituent spells.
    if rules.iter().any(|r| {
        matches!(
            r.rule,
            PlayerRule::CantCastNamed(_)
                | PlayerRule::ChosenNameBan {
                    action: card_model::NamedAction::Cast,
                    ..
                }
        ) && r
            .spell_name
            .is_some_and(|name| spell_has_name(def, &c, name))
    }) {
        return false;
    }
    if when == CastTime::Priority && !sorcery && flash != FlashCheck::GrantedByPermission {
        let instant = c.is(CardType::Instant)
            || c.has(card_model::Keyword::Flash)
            || (flash == FlashCheck::IncludeConditional
                && c.abilities.iter().any(|a| {
                    matches!(
                        st.catalog.ability(*a),
                        AbilityDef::FlashTargetingCommander
                            | AbilityDef::FlashTargetingControlledPermanent
                            | AbilityDef::OptionalCost {
                                kind: card_model::OptionalCostKind::PayForFlash,
                                ..
                            }
                            | AbilityDef::Offering(_)
                    )
                }))
            || c.abilities.iter().any(|a| {
                matches!(
                    st.catalog.ability(*a),
                    AbilityDef::FlashWithSacrifice { .. }
                )
            })
            || {
                let pending = &st.player(p).next_flash;
                !pending.is_empty() && {
                    let projected = type_preview(st, p, card, face)
                        .map(|(game, id)| crate::layers::chars(&game, id));
                    pending
                        .iter()
                        .any(|kind| kind.matches(projected.as_ref().unwrap_or(&c)))
                }
            }
            || rules.iter().any(|r| match r.rule {
                PlayerRule::CastLinkedWithFlash => linked_spell(st, r, card),
                PlayerRule::CastAsThoughFlash { spells } => {
                    spells_match(st, p, r, spells, card, face)
                }
                _ => false,
            });
        if !instant {
            return false;
        }
    }
    // D-726, CR 205.4e. This is a casting restriction on the
    // proposed spell. Ignoring the legend rule for permanents has
    // no bearing on it. Check before paying any costs.
    if (c.is(CardType::Instant) || c.is(CardType::Sorcery))
        && c.supertypes.contains(&card_model::Supertype::Legendary)
        && !st.zones.battlefield.iter().any(|&id| {
            let source = crate::layers::chars(st, id);
            source.controller == p
                && (source.is(CardType::Creature) || source.is(CardType::Planeswalker))
                && source
                    .supertypes
                    .contains(&card_model::Supertype::Legendary)
        })
    {
        return false;
    }
    // CR 601.3, 101.2: no prohibition may forbid it.
    !rules
        .iter()
        .any(|r| forbids_cast(st, p, r, card, face, sorcery))
}

/// Does a [`PlayerRule::CantCast`] in force forbid `p` to begin casting `card` as `face`?
fn forbids_cast(
    st: &GameState,
    p: PlayerId,
    r: &InForce<'_>,
    card: ObjectId,
    face: u8,
    sorcery: bool,
) -> bool {
    if matches!(r.rule, PlayerRule::AdditionalSpellLimit(_)) {
        return r.remaining_casts(st) == 0;
    }
    if matches!(r.rule, PlayerRule::CastOnlyDuringOwnTurn) {
        return !st.active_turn_of(p, true);
    }
    // CR 508.1k, 508.4. Count declarations, including earlier combats
    // before the source arrived. Entering attacking does not count.
    if matches!(r.rule, PlayerRule::CantCastAfterAttacking) {
        return !st.player(p).attackers_declared_this_turn.is_empty();
    }
    let PlayerRule::CantCast {
        spells,
        from,
        more_than,
        unless_sorcery_timing,
    } = r.rule
    else {
        return false;
    };
    // CR 307.5: "only any time they could cast a sorcery".
    if *unless_sorcery_timing && sorcery {
        return false;
    }
    // CR 601.3a. Only an odd number of X symbols can
    // make the mana value change parity during announcement.
    // The proposal will enforce the legal choices of X.
    if forbids_even(r.rule)
        && !crate::layers::chars_as(st, card, face)
            .mana_value_with_x(1)
            .is_multiple_of(2)
    {
        return false;
    }
    if !spells_match(st, p, r, spells, card, face) {
        return false;
    }
    // "From graveyards", "from anywhere other than their hands": where it is now.
    if !from.is_empty() && !from.contains(&st.object(card).zone.affect()) {
        return false;
    }
    // "Can't cast more than N [such] spells each turn": those they cast this turn, each as
    // it was cast (CR 608.2i), before this permanent arrived too (the notes); a copy was
    // never cast (CR 707.10) and isn't in the record.
    if let Some(n) = more_than {
        let cast = st
            .player(p)
            .cast_this_turn
            .iter()
            .filter(|l| {
                spells.is_empty()
                    || spells.iter().any(|s| {
                        let s = crate::chosen::bind_for(st, s, r.source);
                        crate::layers::matches_parts(
                            &s,
                            &l.chars,
                            crate::layers::Facts {
                                id: card,
                                controller: l.controller,
                                owner: l.owner,
                                is_token: l.is_token,
                                tapped: false,
                                attacking: false,
                                blocking: false,
                                arrival: crate::layers::Arrival::default(),
                            },
                            r.source,
                            r.controller,
                        )
                    })
            })
            .count();
        if (cast as u32) < *n {
            return false;
        }
    }
    true
}

pub(crate) fn lands_controlled(st: &GameState, p: PlayerId) -> u32 {
    let view = crate::layers::view(st);
    st.zones
        .battlefield
        .iter()
        .filter(|id| {
            let c = &view[id];
            c.controller == p && c.is(CardType::Land)
        })
        .count() as u32
}

fn noncreature_ceiling(st: &GameState, p: PlayerId, rule: &PlayerRule) -> Option<u32> {
    match rule {
        PlayerRule::NoncreatureLandLimit => Some(lands_controlled(st, p)),
        PlayerRule::NoncreatureManaLimit(n) => Some(*n),
        _ => None,
    }
}

pub(crate) fn noncreature_mana_limit(st: &GameState, p: PlayerId) -> Option<u32> {
    about(st, p)
        .filter_map(|r| noncreature_ceiling(st, p, r.rule))
        .min()
}

/// CR 601.3a, 601.3e. A proposed face can gain creature
/// types on the stack before legality is checked.
pub(crate) fn proposed_creature(st: &GameState, p: PlayerId, card: ObjectId, face: u8) -> bool {
    if st.object(card).zone != Zone::Stack
        && let Some((game, id)) = type_preview(st, p, card, face)
    {
        return crate::layers::chars_as(&game, id, face).is(CardType::Creature);
    }
    crate::layers::chars_as(st, card, face).is(CardType::Creature)
}

fn forbidden_value(st: &GameState, r: &InForce<'_>) -> Option<u32> {
    if !matches!(r.rule, PlayerRule::ForbidChosenNoncreatureValue) {
        return None;
    }
    st.objects
        .get(&r.source)?
        .chosen
        .iter()
        .find_map(|v| match v {
            card_model::Chosen::Number(n) => Some(*n),
            _ => None,
        })
}

fn forbids_even(rule: &PlayerRule) -> bool {
    matches!(rule,PlayerRule::CantCast{spells,from,more_than:None,unless_sorcery_timing:false}
        if from.is_empty() && matches!(spells.as_slice(),[s] if s.mana_test==Some(card_model::ManaTest::EvenValue)))
}

/// CR 601.3a. Intersect ranges, parity and individual prohibited
/// values. All apply to mana value before cost changes.
#[derive(Default)]
pub(crate) struct XRequirements {
    pub minimum: u32,
    pub parity: Option<u32>,
    pub excluded: Vec<u32>,
}
impl XRequirements {
    pub fn next(&self, start: u32) -> u32 {
        let mut n = self.minimum.max(start);
        while n < u32::MAX && !self.permits(n) {
            n += 1;
        }
        n
    }
    pub fn permits(&self, x: u32) -> bool {
        x >= self.minimum && self.parity.is_none_or(|p| x % 2 == p) && !self.excluded.contains(&x)
    }
}

pub(crate) fn x_requirements(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
) -> XRequirements {
    let mut limits = XRequirements::default();
    let Some(obj) = st.objects.get(&card) else {
        return limits;
    };
    let def = st.catalog.get(st.catalog.face(obj.visible_card(), face));
    if !def
        .mana_cost
        .as_ref()
        .is_some_and(card_model::ManaCost::has_x)
    {
        return limits;
    }
    // D-1471. A free-cast permission fixes the mana-cost X at
    // zero and therefore cannot satisfy a positive printed minimum.
    if def.abilities.contains(&card_model::AbilityDef::XMinimumOne) {
        limits.minimum = 1;
    }
    let c = crate::layers::chars_as(st, card, face);
    let base = c.mana_value_with_x(0);
    let step = c.mana_value_with_x(1).saturating_sub(base);
    if step == 0 {
        return limits;
    }
    for r in about(st, p) {
        if let PlayerRule::ForbidManaValueAtMost(max) = r.rule {
            if base <= *max {
                limits.minimum = limits.minimum.max(((max - base) / step).saturating_add(1));
            }
        } else if !step.is_multiple_of(2) && forbids_even(r.rule) {
            limits.parity = Some(u32::from(base.is_multiple_of(2)));
        } else if let Some(offset) = forbidden_value(st, &r).and_then(|n| n.checked_sub(base))
            && offset.is_multiple_of(step)
            && !proposed_creature(st, p, card, face)
        {
            limits.excluded.push(offset / step);
        }
    }
    limits
}

/// CR 601.3e. Preview a type change on the stack only when a
/// continuous effect can give the proposed spell different types.
fn type_preview(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
) -> Option<(GameState, ObjectId)> {
    crate::frames::cast::spell_type_changes(st, p, card, face)
        .then(|| crate::frames::cast::spell_preview(st, p, card, face, st.object(card).cast_with))
}

/// Is face `face` of `card` one of the spells a rule names (none named: any spell)?
fn spells_match(
    st: &GameState,
    p: PlayerId,
    r: &InForce<'_>,
    spells: &[card_model::Selector],
    card: ObjectId,
    face: u8,
) -> bool {
    if spells.is_empty() {
        return true;
    }
    // CR 601.3a–b. The spell's type can change during proposal.
    // Keep the real card in its origin for separate zone limits.
    let projected = type_preview(st, p, card, face);
    let (game, id) = projected
        .as_ref()
        .map_or((st, card), |(game, id)| (game, *id));
    spells.iter().any(|s| {
        let s = crate::chosen::bind_for(st, s, r.source);
        crate::targeting::card_matches_as(game, id, face, &s)
    })
}

// ------------------------------------------------------------------ activating (D-109)

/// What kind of activated ability is about to be activated (CR 602.5, 605.1a, 606).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivationKind {
    /// A mana ability (CR 605.1a), also a land's intrinsic one (CR 305.6).
    Mana,
    /// A loyalty ability (CR 606.3).
    Loyalty,
    /// Any other activated ability.
    Other,
}

/// The activation restrictions and permissions in force about `p`
/// (CR 602.5, 609.4). Read once for all their mana abilities.
pub fn activation_rules(st: &GameState, p: PlayerId) -> Vec<InForce<'_>> {
    about(st, p)
        .filter(|r| {
            // CR 800.4j. If the active player left, nobody in
            // the game is currently taking their own turn.
            if matches!(r.rule, PlayerRule::ActivateOnlyDuringOwnTurn) {
                return !st.active_turn_of(p, true);
            }
            matches!(
                r.rule,
                PlayerRule::CantActivate { .. }
                    | PlayerRule::ActivateAsThoughHaste { .. }
                    | PlayerRule::ChosenNameBan {
                        action: card_model::NamedAction::Activate { .. },
                        ..
                    }
            )
        })
        .collect()
}

/// CR 602.5, 605.3 (D-109): does one of `rules` (from [`activation_rules`]) forbid
/// activating an ability of kind `kind` of `source` from where it is now? Mana abilities
/// are activated abilities: forbidden unless the rule excepts them.
pub fn forbids_activation(
    st: &GameState,
    rules: &[InForce<'_>],
    source: ObjectId,
    kind: ActivationKind,
) -> bool {
    if kind != ActivationKind::Mana && split_second(st) {
        return true;
    }
    rules.iter().any(|r| {
        if matches!(r.rule, PlayerRule::ActivateOnlyDuringOwnTurn) {
            return true;
        }
        if let PlayerRule::ChosenNameBan {
            action: card_model::NamedAction::Activate { except_mana },
            ..
        } = r.rule
        {
            return (!except_mana || kind != ActivationKind::Mana)
                && st.objects.contains_key(&source)
                && r.spell_name.is_some_and(|name| {
                    crate::layers::chars(st, source)
                        .name
                        .split(" // ")
                        .any(|n| n == name)
                });
        }
        let PlayerRule::CantActivate {
            sources,
            zones,
            abilities,
        } = r.rule
        else {
            return false;
        };
        let which = match abilities {
            card_model::Activations::All => true,
            card_model::Activations::NotMana => kind != ActivationKind::Mana,
            card_model::Activations::Loyalty => kind == ActivationKind::Loyalty,
        };
        let Some(o) = st.objects.get(&source) else {
            return false;
        };
        which
            && (zones.is_empty() || zones.contains(&o.zone.affect()))
            && match sources {
                card_model::Affected::This => source == r.source,
                card_model::Affected::Pair => st
                    .paired_with(r.source)
                    .is_some_and(|other| source == r.source || source == other),
                card_model::Affected::Enchanted => {
                    st.objects.get(&r.source).and_then(|s| s.attached_to) == Some(source)
                }
                card_model::Affected::Remembered => r.about == Some(source),
                card_model::Affected::All(sel) => crate::layers::matches(
                    st,
                    sel,
                    &crate::layers::chars(st, source),
                    o,
                    r.source,
                    r.controller,
                ),
                // (card-db compiles none.)
                card_model::Affected::InZones { .. } | card_model::Affected::Qualified { .. } => {
                    false
                }
            }
    })
}

/// CR 602.5 (D-109): may `p` begin to activate an ability of kind `kind` of `source`, as far
/// as prohibitions go?
pub fn may_activate(st: &GameState, p: PlayerId, source: ObjectId, kind: ActivationKind) -> bool {
    let rules = activation_rules(st, p);
    !forbids_activation(st, &rules, source, kind)
}

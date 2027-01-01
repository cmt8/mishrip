//! Attach, detach and end attachment-dependent durations.

use super::*;

pub(super) fn attach(st: &mut GameState, aura: ObjectId, to: ObjectId) -> ActionResult {
    // CR 701.3b, 702.151b. A new attachment ends the
    // previous duration. Even an external attach action
    // starts the type change if reconfigure is present now.
    if st.object(aura).attached_to == Some(to) {
        return ActionResult::Done;
    }
    if st.object(aura).attached_to.is_some() {
        crate::triggers::detect_unattached(st, |id, _| id == aura);
    }
    let c = crate::layers::chars(st, aura);
    let reconfigure = crate::attach::reconfigure(st, &c);
    perform_attachment(st, aura, to, c.controller, reconfigure);
    ActionResult::Done
}

pub(super) fn attach_to_player(
    st: &mut GameState,
    aura: ObjectId,
    player: PlayerId,
) -> ActionResult {
    if st.object(aura).attached_to.is_some() {
        crate::triggers::detect_unattached(st, |id, _| id == aura);
    }
    st.layer_cache.invalidate();
    end_attachment(st, aura);
    st.object_mut(aura).attached_player = Some(player);
    st.emit(Event::AttachedToPlayer { aura, player });
    ActionResult::Done
}

pub(super) fn attach_group(
    st: &mut GameState,
    attachments: &[(ObjectId, ObjectId)],
    choices: Vec<(u32, PlayerId, crate::objects::LinkedChoice)>,
) {
    crate::triggers::detect_unattached(st, |id, host| {
        attachments
            .iter()
            .any(|&(aura, to)| aura == id && to != host)
    });
    // CR 702.151b. An earlier item in the group cannot
    // change whether another item has reconfigure.
    let prepared: Vec<_> = attachments
        .iter()
        .copied()
        .filter(|&(id, to)| st.object(id).attached_to != Some(to))
        .map(|(id, to)| {
            let c = crate::layers::chars(st, id);
            (id, to, c.controller, crate::attach::reconfigure(st, &c))
        })
        .collect();
    // CR 607.2d. Detect departures and freeze reconfigure using
    // the old links. Commit the new choices for this move only.
    for (index, player, choice) in choices {
        let source = attachments[index as usize].0;
        execute(
            st,
            GameAction::ChooseLinked {
                source,
                player,
                choice,
            },
        );
    }
    for (aura, to, controller, reconfigure) in prepared {
        perform_attachment(st, aura, to, controller, reconfigure);
        execute(st, GameAction::NewTimestamp { object: aura });
    }
    crate::protection::sync_attachments(st);
}

fn perform_attachment(
    st: &mut GameState,
    aura: ObjectId,
    to: ObjectId,
    controller: PlayerId,
    reconfigure: Option<CardDefId>,
) {
    st.layer_cache.invalidate();
    end_attachment(st, aura);
    st.object_mut(aura).attached_to = Some(to);
    // CR 303.4m. Moving the Aura rebinds a reference to
    // "enchanted creature". A past damage recipient stays fixed.
    for t in &mut st.pending_triggers {
        if t.source == aura
            && (st.catalog.ability(t.ability).host_deals_damage()
                || st.catalog.ability(t.ability).step_copies_host())
        {
            t.subject = Some(to);
            t.subject_lki = None;
        }
    }
    for so in &mut st.stack {
        if let StackKind::Ability {
            source,
            ability,
            triggered: true,
            ..
        } = so.kind
            && source == aura
            && (st.catalog.ability(ability).host_deals_damage()
                || st.catalog.ability(ability).step_copies_host())
        {
            so.subject = Some(to);
            so.subject_lki = None;
        }
    }
    st.emit(Event::Attached { aura, to });
    if let Some(card) = reconfigure {
        begin_continuous(
            st,
            aura,
            controller,
            alloc::vec![aura],
            alloc::vec![ContinuousEffect::RemoveTypes(alloc::vec![
                card_model::CardType::Creature
            ])],
            Duration::Until(Expiry::Attachment),
            card,
        );
    }
}

pub(super) fn end_bestow(st: &mut GameState, object: ObjectId) {
    st.continuous
        .retain(|ci| ci.expiry != Some(Expiry::Bestow) || ci.source != object);
}

pub(super) fn perform_unattachment(st: &mut GameState, object: ObjectId) {
    // CR 603.10c, 702.103f. Detecting detachment may have cached
    // the old Aura in this generation. The next SBA check must
    // see the permanent after the attachment and bestow both end.
    st.layer_cache.invalidate();
    end_attachment(st, object);
    end_bestow(st, object);
    st.emit(Event::Unattached { object });
}

/// CR 702.16p. An exception ends when the corresponding attachment
/// ends, even if the same object later returns to the same host.
pub(super) fn forget_attachment(st: &mut GameState, object: ObjectId) {
    if !st.protected_attachments.is_empty() {
        st.protected_attachments.remove(&object);
        for ids in st.protected_attachments.values_mut() {
            ids.retain(|&id| id != object);
        }
    }
}

pub(super) fn end_attachment(st: &mut GameState, object: ObjectId) {
    let o = st.object_mut(object);
    let on_player = o.attached_player.take().is_some();
    if o.attached_to.take().is_some() || on_player {
        forget_attachment(st, object);
        st.continuous
            .retain(|ci| ci.expiry != Some(Expiry::Attachment) || ci.source != object);
    }
}

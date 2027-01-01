//! CR 118, 608.2d,g. Optional actions, costs and their consequences.

use super::*;

impl ResolveFrame {
    pub(super) fn eval_extort(&mut self, k: usize) -> Vec<Proposed> {
        // CR 702.101a, 603.5. Each trigger offers its own
        // optional payment on resolution. The loss instruction
        // records the actual total after replacements.
        use card_model::{Color, Cost, ManaCost, ManaSymbol};
        self.work.push(Work::Pay {
            k,
            player: self.controller,
            cost: Box::new(Cost {
                mana: Some(ManaCost {
                    symbols: vec![ManaSymbol::Hybrid(Color::White, Color::Black)],
                }),
                ..Cost::default()
            }),
            paid: Box::new(Effect::Seq(vec![
                Effect::LoseLife {
                    who: PlayerRef::EachOpponent,
                    amount: Amount::Fixed(1),
                },
                Effect::GainLife {
                    who: PlayerRef::You,
                    amount: Amount::LifeLostThisWay,
                },
            ])),
            unpaid: Box::new(Effect::Seq(Vec::new())),
        });
        Vec::new()
    }

    pub(super) fn eval_may(
        &mut self,
        st: &mut GameState,
        k: usize,
        effect: Box<Effect>,
    ) -> Vec<Proposed> {
        // CR 608.2d. The card must still be in this controller's
        // graveyard. Only the Aura requires a legal host to return.
        if (effect.returns_equipment_to_entrant() && self.graveyard_attachment(st, k).is_none())
            || (matches!(effect.as_ref(), Effect::ReturnAuraOnEntrant)
                && self
                    .return_graveyard_aura(st, k, ObjRef::Triggering)
                    .is_none())
        {
            return Vec::new();
        }
        // CR 118.3. Even choosing X = 0 has a fixed price.
        if let Effect::PayManaForDraw(mana) = effect.as_ref()
            && !crate::frames::cast::can_pay_x(
                st,
                self.controller,
                self.source,
                &card_model::Cost {
                    mana: Some(mana.clone()),
                    ..Default::default()
                },
                0,
            )
        {
            return Vec::new();
        }
        if let Effect::ExchangeLifeTotals(rule) = effect.as_ref()
            && !self
                .life_pair(st, k, rule)
                .is_some_and(|pair| Self::can_exchange_totals(st, pair))
        {
            return Vec::new();
        }
        if matches!(effect.as_ref(), Effect::CopySpellTargetingSource)
            && self.spell_copy_targeting_source(st).is_none()
        {
            return Vec::new();
        }
        if matches!(effect.as_ref(), Effect::ExchangeAndRetargetSpell)
            && self.spell_exchange(st).is_none()
        {
            return Vec::new();
        }
        if matches!(
            effect.as_ref(),
            Effect::PlayNow {
                from: card_model::PlaySource::EncodedCopy,
                ..
            }
        ) && self.encoded_card(st).is_none()
        {
            return Vec::new();
        }
        // CR 608.2d. There must be a card to reveal.
        if matches!(
            effect.as_ref(),
            Effect::RevealAndCounterMatch
                | Effect::RevealTopForDraw(_)
                | Effect::RevealCreatureForLife
        ) && crate::players::library_top(st, self.controller).is_none()
        {
            return Vec::new();
        }
        // CR 603.3d, 608.2d. There is nothing to copy if
        // the original had no legal choices during announcement.
        if matches!(
            effect.as_ref(),
            Effect::CopySpell {
                what: ObjRef::Triggering,
                ..
            }
        ) && self.subject.is_none()
        {
            return Vec::new();
        }
        if matches!(effect.as_ref(), Effect::PutLinkedCreature)
            && self.linked_entry_choices(st).is_empty()
        {
            return Vec::new();
        }
        // CR 608.2d. A replacement or later move can leave no
        // card in the graveyard for this optional instruction.
        // CR 118.12. No card left to exile means no payment,
        // so the previous links remain in exile.
        if let Effect::IfDone { first, then } = effect.as_ref()
            && matches!(then.as_ref(), Effect::LinkedOthersToGraveyards)
            && matches!(first.as_ref(), Effect::Imprint(_))
            && self.obj(st, k, ObjRef::EventGraveyardCard).is_none()
        {
            return Vec::new();
        }
        if let Effect::PutInto {
            what: what @ ObjRef::EventGraveyardCard,
            ..
        } = effect.as_ref()
            && self.obj(st, k, *what).is_none()
        {
            return Vec::new();
        }
        if matches!(
            effect.as_ref(),
            Effect::PlayNow {
                from: card_model::PlaySource::ImprintedCopies,
                ..
            }
        ) && !st
            .linked_exile(self.source, self.card)
            .any(|id| st.object(id).face_down.is_none())
        {
            return Vec::new();
        }
        // CR 118.3, 118.12, 702.12b. A permanent that
        // can't be destroyed can't pay a destruction cost.
        if let Effect::Seq(parts) = effect.as_ref()
            && let [
                Effect::Destroy {
                    what: what @ ObjRef::Target(_),
                },
                Effect::Lasting { .. },
            ] = parts.as_slice()
            && self
                .obj(st, k, *what)
                .is_none_or(|id| crate::layers::chars(st, id).has(Keyword::Indestructible))
        {
            return Vec::new();
        }
        // CR 608.2b,d. A token copy needs only the model.
        // A permanent becoming a copy also needs the recipient.
        if let Effect::BecomeCopy {
            recipient: None,
            what: ObjRef::Target(_) | ObjRef::TriggeringCard,
            ..
        } = effect.as_ref()
            && self.obj(st, k, ObjRef::This).is_none()
        {
            return Vec::new();
        }
        if let Effect::BecomeCopy {
            what: what @ ObjRef::Target(_),
            ..
        }
        | Effect::CopyPermanent {
            what: card_model::CopyWhat::Obj(what @ ObjRef::Target(_)),
            ..
        } = effect.as_ref()
            && self.obj(st, k, *what).is_none()
        {
            return Vec::new();
        }
        // CR 608.2b,d. An unchosen or illegal target
        // cannot be moved by this optional instruction.
        if let Effect::Exile {
            what: what @ ObjRef::Target(_),
        }
        | Effect::ReturnToHand {
            what: what @ ObjRef::Target(_),
        } = effect.as_ref()
            && self.obj(st, k, *what).is_none()
        {
            return Vec::new();
        }
        // CR 608.2d: no "may fight" choice with a missing fighter.
        if let Effect::Fight { first, second } = *effect
            && (self.fighter(st, k, first).is_none() || self.fighter(st, k, second).is_none())
        {
            return Vec::new();
        }
        if let Effect::MoveCounters { route, kind, count } = effect.as_ref()
            && !self.counter_moves(st, k, route, *kind, *count).possible()
        {
            return Vec::new();
        }
        // D-985. A prohibited placement is not a possible
        // choice, even though the target may still be legal.
        if let Effect::PutCounters {
            what: what @ (ObjRef::This | ObjRef::Target(_)),
            kind,
            ..
        } = effect.as_ref()
            && self
                .obj(st, k, *what)
                .is_none_or(|id| !crate::layers::can_put_counters(st, id, *kind))
        {
            return Vec::new();
        }
        // CR 608.2d. Do not offer "you may remove a counter"
        // from a permanent with no such counter.
        if let Effect::RemoveCounters {
            from,
            kind,
            count: Some(Amount::Fixed(1)),
            up_to: false,
        } = effect.as_ref()
            && self
                .counter_recipients(st, k, from)
                .into_iter()
                .all(|t| removable(st, t, *kind).is_empty())
        {
            return Vec::new();
        }
        if let Effect::RemoveForResult { from, kind, .. } = effect.as_ref()
            && self
                .obj(st, k, *from)
                .is_none_or(|id| removable(st, Target::Object(id), Some(*kind)).is_empty())
        {
            return Vec::new();
        }
        // CR 603.12. The gate on a subsequent reflexive
        // ability doesn't make the initial action possible.
        let first = match effect.as_ref() {
            Effect::IfDone { first, .. } => first.as_ref(),
            other => other,
        };
        let inner = match first {
            Effect::Note(inner) => inner.as_ref(),
            other => other,
        };
        // CR 608.2d. An earlier trigger can already have
        // exiled and returned this permanent as a new object.
        if matches!(inner, Effect::Exile { what: ObjRef::This })
            && self.obj(st, k, ObjRef::This).is_none()
        {
            return Vec::new();
        }
        // D-454. CR 118.12, 608.2d. "You may have that
        // player lose life" requires a player able to lose it.
        let payment = match inner {
            Effect::Seq(parts) => parts.first(),
            e => Some(e),
        };
        if let Some(Effect::LoseLife {
            who: PlayerRef::TriggeringPlayer,
            amount: Amount::Fixed(1..),
        }) = payment
            && self
                .player(st, k, PlayerRef::TriggeringPlayer)
                .is_none_or(|p| !crate::players::can_lose_life(st, p))
        {
            return Vec::new();
        }
        // CR 701.17b, 608.2d. An optional mill needs the full
        // number at the time of the choice. Mandatory mills still
        // take as many as possible in top_cards.
        if let Some(Effect::Mill { who, amount }) = payment
            && self
                .amounts_for(st, k, amount, self.players(st, k, *who))
                .iter()
                .any(|(p, n)| !crate::players::has_library_cards(st, *p, *n as usize))
        {
            return Vec::new();
        }
        if matches!(inner, Effect::SacrificeThis)
            && self
                .obj(st, k, ObjRef::This)
                .is_none_or(|id| crate::layers::controller_of(st, id) != self.controller)
        {
            return Vec::new();
        }
        self.work.push(Work::May { k, effect });
        Vec::new()
    }

    pub(super) fn eval_pay_to_copy_host(
        &mut self,
        st: &mut GameState,
        k: usize,
        mana: card_model::ManaCost,
        token: alloc::string::String,
    ) -> Vec<Proposed> {
        let token = st.catalog.find(&token).expect("validated fallback");
        let cost = Box::new(card_model::Cost {
            mana: Some(mana),
            ..Default::default()
        });
        let p = self.controller;
        if let Some(host) = self.obj(st, k, ObjRef::Host)
            && st.in_game(p)
            && let c = chars(st, host)
            && c.controller == p
            && c.is(CardType::Creature)
            && crate::frames::cast::can_pay(st, p, self.payment_source(st, &cost), &cost)
        {
            self.work.push(Work::OfferHostCopy { host, cost, token });
        } else {
            self.work.push(Work::FallbackToken {
                token,
                tokens_from: st.next_card_instance,
            });
        }
        Vec::new()
    }

    pub(super) fn eval_repeated_payments(
        &mut self,
        st: &mut GameState,
        k: usize,
        life: u32,
        effect: Effect,
    ) -> Vec<Proposed> {
        let (who, remaining) = match effect {
            Effect::LossUnlessPayment { who, .. } => (who, 1),
            Effect::PaymentsPerCounter { kind, .. } => (
                PlayerRef::EachOpponent,
                self.amount(st, k, &Amount::CountersOnThis(kind)),
            ),
            _ => (PlayerRef::EachOpponent, self.x),
        };
        if remaining > 0 {
            self.begin_player_choices(
                PlayerChoice::PayOrLose { life, remaining },
                1,
                self.players_apnap(st, k, who),
            );
        }
        Vec::new()
    }

    pub(super) fn eval_pay_or_lose(
        &mut self,
        st: &mut GameState,
        k: usize,
        mana: card_model::ManaCost,
    ) -> Vec<Proposed> {
        // CR 118.3a, c, 118.12. The choice is whether to
        // activate mana abilities if the pool falls short.
        let player = self.controller;
        let req = crate::mana::ManaRequirement::from_cost(&mana, 0);
        let covered = crate::frames::mana::pool_price(st, player, None, req, false)
            .payable_from(&crate::frames::cast::usable_pool(st, player, None));
        let cost = Box::new(card_model::Cost {
            mana: Some(mana),
            ..Default::default()
        });
        if covered && st.in_game(player) {
            self.work.push(Work::PayAvailable { cost, x: None });
        } else {
            self.work.push(Work::Pay {
                k,
                player,
                cost,
                paid: Box::new(Effect::Seq(Vec::new())),
                unpaid: Box::new(Effect::LoseGame {
                    who: PlayerRef::You,
                    at_life: None,
                }),
            });
        }
        Vec::new()
    }

    pub(super) fn eval_pay(
        &mut self,
        st: &mut GameState,
        k: usize,
        who: PlayerRef,
        mut cost: card_model::Cost,
        paid: Box<Effect>,
        unpaid: Box<Effect>,
    ) -> Vec<Proposed> {
        // CR 118.12. This is a previously calculated amount,
        // never a new X for the payer to announce.
        if cost.life_x {
            cost.life_x = false;
            cost.life = self.x;
        }
        // Keep an {X} mana symbol for payment restrictions.
        // Work::Pay uses this resolution's previously determined X.
        match self.player(st, k, who) {
            Some(player) => self.work.push(Work::Pay {
                k,
                player,
                cost: Box::new(cost),
                paid,
                unpaid,
            }),
            // Nobody to pay: it isn't paid.
            None => self.work.push(Work::Eval { k, effect: unpaid }),
        }
        Vec::new()
    }
}

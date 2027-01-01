//! Linked objects, moves from exile and play permissions.

use super::super::{Chain, Rd, Tx, require_fields};
use super::Link;
use card_model::{Amount, CardDest, CardZone, Effect, ObjRef, PlayerRef, Selector, TargetFilter};

impl<'a> Tx<'a> {
    pub(super) fn linked_creature_for_x(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
    ) -> Option<Effect> {
        let rec = rd.rec;
        require_fields(
            rec,
            &[
                ("AB", "ChangeZone"),
                ("Cost", rec.get("Cost")?),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("Tapped", "True"),
                ("GainControl", "True"),
                ("ValidTgts", "Creature.ExiledWithSource+cmcEQX"),
            ],
        )?;
        for key in [
            "Origin",
            "Destination",
            "Tapped",
            "GainControl",
            "ValidTgts",
        ] {
            rd.get(key);
        }
        chain.targets.push(TargetFilter::LinkedCreatureAtX);
        Some(Effect::PutInto {
            what: ObjRef::Target(0),
            to: CardDest::Battlefield { tapped: true },
            shuffle: false,
            controller: Some(PlayerRef::You),
            counters: Vec::new(),
            transformed: false,
            below: 0,
            entering: Vec::new(),
        })
    }

    pub(super) fn linked_card_for_x(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let rec = rd.rec;
        let life = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("AB", "ChangeZone"),
                ("Cost", rec.get("Cost")?),
                ("Origin", "Exile"),
                ("Destination", "Graveyard"),
                ("ValidTgts", "Card.ExiledWithSource+cmcEQX"),
                ("SubAbility", life),
            ],
        )?;
        require_fields(
            self.sub(life)?,
            &[("DB", "GainLife"), ("Defined", "You"), ("LifeAmount", "X")],
        )?;
        for key in ["Origin", "Destination", "ValidTgts"] {
            rd.get(key);
        }
        chain.targets.push(TargetFilter::LinkedExiledAtX);
        Some(Effect::PutInto {
            what: ObjRef::Target(0),
            to: CardDest::Graveyard,
            shuffle: false,
            controller: None,
            counters: Vec::new(),
            transformed: false,
            below: 0,
            entering: Vec::new(),
        })
    }

    pub(super) fn return_auras_on_creatures(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let rec = rd.rec;
        require_fields(
            rec,
            &[
                ("SP", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("Defined", "ValidGraveyard Aura.YouOwn"),
                ("AttachedTo", "Creature"),
            ],
        )?;
        for key in ["Origin", "Destination", "Defined", "AttachedTo"] {
            rd.get(key);
        }
        Some(Effect::ReturnAurasOnCreatures)
    }

    pub(super) fn linked_cards_to_hands(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let rec = rd.rec;
        require_fields(
            rec,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "ExiledWith"),
                ("Origin", "Exile"),
                ("Destination", "Hand"),
            ],
        )?;
        for k in ["Defined", "Origin", "Destination"] {
            rd.get(k);
        }
        Some(Effect::LinkedGroupToHands)
    }

    pub(super) fn linked_card_to_hand(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let rec = rd.rec;
        require_fields(
            rec,
            &[
                ("AB", "ChangeZone"),
                ("Cost", rec.get("Cost")?),
                ("Defined", "ExiledWith"),
                ("Origin", "Exile"),
                ("Destination", "Hand"),
            ],
        )?;
        for k in ["Defined", "Origin", "Destination"] {
            rd.get(k);
        }
        Some(Effect::LinkedToHands)
    }

    pub(super) fn linked_creature_with_counters(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        if rd.get("ChangeType") != Some("Creature.ExiledWithSource")
            || rd.get("Origin") != Some("Exile")
            || rd.get("Destination") != Some("Battlefield")
            || rd.get("Hidden") != Some("True")
            || rd.get("Mandatory") != Some("True")
            || rd.get("GainControl") != Some("True")
        {
            self.block("ChangeZone:expected one mandatory linked creature");
            return None;
        }
        let counters = self.move_with_counters(rd, true)?;
        let [(kind, number)] = counters.as_slice() else {
            self.block("ChangeZone:expected one linked entry counter kind");
            return None;
        };
        Some(Effect::PutLinkedCreatureWithCounters {
            kind: *kind,
            number: *number,
        })
    }

    pub(super) fn put_linked_creature(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let rec = rd.rec;
        require_fields(
            rec,
            &[
                ("DB", "ChangeZone"),
                ("ChangeType", "Creature.ExiledWithSource"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("Hidden", "True"),
                ("GainControl", "True"),
            ],
        )?;
        for key in [
            "ChangeType",
            "Origin",
            "Destination",
            "Hidden",
            "GainControl",
        ] {
            rd.get(key);
        }
        Some(Effect::PutLinkedCreature)
    }

    pub(super) fn exile_top(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        rd.get("Defined");
        rd.get("Origin");
        rd.get("Destination");
        Some(Effect::ExileTop {
            who: PlayerRef::You,
            count: Amount::Fixed(1),
        })
    }

    pub(super) fn exile_top_face_down(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let rec = rd.rec;
        if rd.get("Origin") != Some("Library")
            || rd.get("Destination") != Some("Exile")
            || rec.get("RememberChanged") != Some("True")
            || !self.oracle_says("exile the top card of your library face down")
            || !self.oracle_says("at the beginning of your next end step")
            || self.oracle_says("look at")
        {
            self.block("ChangeZone:face-down top card needs a private delayed return");
            return None;
        }
        rd.get("Defined");
        rd.get("ExileFaceDown");
        Some(Effect::ExileTopFaceDown)
    }

    pub(super) fn put_exiled_lands(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        // D-906. The count and filter must designate the same
        // public pool, not only the preceding exiled cards.
        let owner = PlayerRef::Target(0);
        let number = rd.get("ChangeNum");
        let exiled_top = matches!(chain.effects.as_slice(),
        [Effect::ExileTop { who, count: Amount::Fixed(1..) }] if *who == owner);
        if !triggered
            || self.in_delayed
            || self.in_effect
            || self.granting != 0
            || chain.targets != [TargetFilter::Opponent]
            || !exiled_top
            || rd.get("Origin") != Some("Exile")
            || rd.get("ChangeType") != Some("Land.TargetedPlayerOwn")
            || rd.get("Destination") != Some("Battlefield")
            || rd.get("Hidden") != Some("True")
            || rd.get("GainControl") != Some("True")
            || rd.rec.get("SubAbility").is_some()
            || number.and_then(|n| self.svar(n)) != Some("Count$ValidExile Land.TargetedPlayerOwn")
            || !self.oracle_says(concat!(
                "you may put any number of land cards that player owns ",
                "from exile onto the battlefield under your control"
            ))
        {
            self.block("ChangeZone:unsupported ownership or choice from exile");
            return None;
        }
        Some(Effect::PutExiledLands { owner })
    }

    pub(super) fn exile_hand_or_permanent(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        if rd.get("DefinedPlayer") != Some("Player.Opponent")
            || rd.get("ChangeType") != Some("Card")
            || rd.get("ChangeNum") != Some("1")
            || rd.get("Mandatory") != Some("True")
        {
            self.block("ChangeZone:expected one mandatory opposing hand or permanent choice");
            return None;
        }
        rd.get("Origin");
        rd.get("Destination");
        Some(Effect::OpponentsExileHandOrPermanent)
    }

    pub(super) fn return_linked_cards_for_cost(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let rec = rd.rec;
        let mut fields = vec![
            ("AB", "ChangeZoneAll"),
            ("Cost", rec.get("Cost")?),
            ("Origin", "Exile"),
            ("Destination", "Hand"),
            ("ChangeType", "Card.ExiledWithSource"),
        ];
        if let Some(next) = rec.get("SubAbility") {
            fields.extend([("RememberChanged", "True"), ("SubAbility", next)]);
        }
        require_fields(rec, &fields)?;
        for field in ["Origin", "Destination", "ChangeType"] {
            rd.get(field);
        }
        Some(Effect::LinkedGroupToHands)
    }

    pub(super) fn play_linked_spell(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        link: Link<'_>,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let Link {
            kind,
            triggered,
            root,
        } = link;
        if kind != "DB"
            || root
            || !triggered
            || self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !chain.targets.is_empty()
            || !chain.groups.is_empty()
            || rd.get("Valid") != Some("Instant.ExiledWithSource,Sorcery.ExiledWithSource")
            || rd.get("ValidSA") != Some("Spell")
            || rd.get("ValidZone") != Some("Exile")
            || rd.get("ManaConversion") != Some("AnyType->AnyType")
            || rd.get("Optional") != Some("True")
            || rec.get("SubAbility").is_some()
        {
            self.block("Play:unsupported linked chapter cast");
            return None;
        }
        Some(Effect::PlayNow {
            from: card_model::PlaySource::LinkedChapterSpells,
            cast_only: true,
            spells: crate::validation::links::chapter_spell_cards(),
            free: false,
            optional: true,
            count: Some(1),
        })
    }

    pub(super) fn play_imprinted_card(
        &mut self,
        rd: &Rd<'a>,
        kind: &str,
        root: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        if kind != "AB"
            || !root
            || self.in_effect
            || self.in_trigger
            || rd.get("Valid") != Some("Card.IsImprinted+ExiledWithSource")
            || rd.get("ValidZone") != Some("Exile")
            || rd.get("CopyCard") != Some("True")
            || rd.get("Amount") != Some("All")
            || rd.get("WithoutManaCost") != Some("True")
            || rd.get("ValidSA") != Some("Spell")
            || rd.get("Optional") != Some("True")
            || rec.get("SubAbility").is_some()
        {
            self.block("Play:linked copy activation");
            return None;
        }
        Some(Effect::May(Box::new(Effect::PlayNow {
            from: card_model::PlaySource::ImprintedCopies,
            cast_only: true,
            spells: Vec::new(),
            free: true,
            optional: true,
            count: None,
        })))
    }

    pub(super) fn play_from_command(
        &mut self,
        rd: &Rd<'a>,
        kind: &str,
        root: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        if kind != "DB"
            || !root
            || !self.in_trigger
            || self.in_effect
            || rd.get("ValidZone") != Some("Command")
            || !matches!(
                rd.get("Valid"),
                Some("Card.IsCommander+YouOwn" | "Card.YouOwn+IsCommander")
            )
            || rd.get("Optional") != Some("True")
            || rd.get("WithoutManaCost") != Some("True")
            || rec.get("SubAbility").is_some()
        {
            self.block("Play:unsupported command zone cast");
            return None;
        }
        Some(Effect::PlayNow {
            from: card_model::PlaySource::Zone {
                zone: CardZone::Command,
                cards: vec![Selector {
                    commander: Some(true),
                    ..Selector::default()
                }],
            },
            cast_only: true,
            spells: Vec::new(),
            free: true,
            optional: true,
            count: Some(1),
        })
    }
}

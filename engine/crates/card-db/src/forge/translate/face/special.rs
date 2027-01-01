//! Deck construction, craft, ninjutsu and plot.

use super::super::{Tx, mana_cost, printed_keyword_cost};
use super::PrintedFace;
use card_model::{AbilityDef, AltCost, AltKind, CardType, Cost};

impl PrintedFace {
    pub(super) fn special_keyword<'a>(&mut self, tx: &mut Tx<'a>, k: &'a str) -> bool {
        let face = tx.face;
        // CR 702.124. Forge's optional short name is for display.
        // Both pairing and the enters trigger use the full name.
        let commander = {
            use card_model::CommanderRule::*;
            match k {
                "Partner" => Some(Partner),
                "Partner:Character select" => Some(CharacterSelect),
                "Partner:Father & Son" | "Partner:Father & son" => Some(FatherAndSon),
                "Partner:Friends forever" => Some(FriendsForever),
                "Partner:Survivors" => Some(Survivors),
                "Choose a Background" => Some(ChooseBackground),
                "Doctor's companion" => Some(DoctorsCompanion),
                // CR 702.139. The last field is display text. Only
                // these complete predicate forms have deck checks.
                _ if k.starts_with("Companion:") => k.strip_prefix("Companion:").and_then(|s| {
                    use card_model::deck::CompanionRequirement::*;
                    let (spec, display) = s.rsplit_once(':')?;
                    if display.trim().is_empty() {
                        return None;
                    }
                    Some(Companion(match spec {
                        "Permanent.cmcLE2,Instant,Sorcery" => PermanentsAtMostTwo,
                        "Permanent.hasAbility Activated,Instant,Sorcery" => ActivatedPermanents,
                        "Card.cmcM20" => EvenManaValues,
                        "Special:UniqueManaSymbols" => UniqueManaSymbols,
                        "Special:DeckSizePlus20" => TwentyExtraCards,
                        "Creature.Cat,Creature.Elemental,Creature.Nightmare,Creature.Dinosaur,Creature.Beast,Card.nonCreature" => ListedCreatureTypes,
                        "Card.cmcGE3,Land" => NonlandsAtLeastThree,
                        "Card.cmcM21,Land" => OddNonlands,
                        "Special:UniqueNames" => DistinctNonlandNames,
                        "Special:SharesCardType" => SharedNonlandType,
                        _ => return None,
                    }))
                }),
                "CARDNAME can be your commander." => Some(CanBeCommander),
                "A deck can have any number of cards named CARDNAME." => Some(DeckLimit(None)),
                _ if k.starts_with("DeckLimit:") => k.strip_prefix("DeckLimit:").and_then(|spec| {
                    let (value, wording) = spec.split_once(':')?;
                    let limit = value.parse::<u32>().ok()?;
                    (limit >= 2
                        && value == limit.to_string()
                        && wording
                            == card_model::describe::deck_limit_text(Some(limit), "CARDNAME"))
                    .then_some(DeckLimit(Some(limit)))
                }),
                _ => k.strip_prefix("Partner with:").and_then(|text| {
                    let mut parts = text.split(':');
                    let name = parts.next()?;
                    (!name.trim().is_empty()
                        && parts.next().is_none_or(|short| !short.trim().is_empty())
                        && parts.next().is_none())
                    .then(|| PartnerWith(name.to_owned()))
                }),
            }
        };
        if let Some(rule) = commander {
            if let card_model::CommanderRule::PartnerWith(name) = &rule {
                self.abilities.push((0, card_model::partner_search(name)));
            }
            self.abilities.push((0, AbilityDef::Commander(rule)));
            return true;
        }
        if let Some(raw) = k.strip_prefix("Craft:") {
            if let Some(ability) = tx.craft(raw) {
                self.abilities.push((0, ability));
            } else {
                tx.block("kw:Craft cost or materials");
            }
            return true;
        }
        // CR 702.49a,d. Only the two printed forms and a fixed
        // mana cost that independently matches the printed symbols.
        if let Some(raw) = k.strip_prefix("Ninjutsu:") {
            let (price, commander) = raw
                .strip_suffix(":Commander")
                .map_or((raw, false), |v| (v, true));
            let name = if commander {
                "Commander ninjutsu"
            } else {
                "Ninjutsu"
            };
            if let Ok(Some(mana)) = mana_cost(price)
                && !mana.symbols.is_empty()
                && !mana.has_x()
                && printed_keyword_cost(face.oracle.as_deref(), name).as_ref() == Some(&mana)
            {
                self.abilities
                    .push((0, AbilityDef::ninjutsu(mana, commander)));
            } else {
                tx.block("kw:Ninjutsu cost or form");
            }
            return true;
        }
        // CR 702.170a,d, 702.143a, 702.146a, 702.162a. Plot's mana
        // is for the special action. The others pay it to cast.
        if let Some((
            keyword @ ("Plot" | "Foretell" | "Disturb" | "More Than Meets the Eye"),
            text,
        )) = k.split_once(':')
        {
            if let Ok(Some(mana)) = mana_cost(text)
                && !mana.symbols.is_empty()
                && !mana.has_x()
                && printed_keyword_cost(face.oracle.as_deref(), keyword).as_ref() == Some(&mana)
            {
                let (kind, cost) = if keyword == "Plot" {
                    (AltKind::Plot { mana }, Cost::default())
                } else {
                    (
                        match keyword {
                            "Foretell" => AltKind::Foretell,
                            "Disturb" => AltKind::Disturb,
                            _ => AltKind::MoreThanMeetsTheEye,
                        },
                        Cost {
                            mana: Some(mana),
                            ..Cost::default()
                        },
                    )
                };
                self.abilities.push((
                    0,
                    AbilityDef::AlternativeCost(AltCost {
                        kind,
                        cost,
                        only_if: None,
                        own_mana: false,
                    }),
                ));
            } else {
                tx.block(format!("kw:{keyword}"));
            }
            return true;
        }
        false
    }

    pub(super) fn suspend_keyword<'a>(&mut self, tx: &mut Tx<'a>, k: &'a str) -> bool {
        let face = tx.face;
        // CR 702.62a. No variable counts or extra costs here.
        if let Some(text) = k.strip_prefix("Suspend:") {
            if let Some((n, price)) = text.split_once(':')
                && let Ok(n) = n.parse::<u32>()
                && n > 0
                && let Ok(Some(mana)) = mana_cost(price)
                && !mana.symbols.is_empty()
                && !mana.has_x()
                && !face.types.iter().any(|t| t == "Land")
                && !self
                    .abilities
                    .iter()
                    .any(|(_, a)| matches!(a, AbilityDef::Suspend { .. }))
            {
                let upkeep = tx.granted.len() as u16;
                tx.granted.push(card_model::suspend_trigger(false));
                let last = tx.granted.len() as u16;
                tx.granted.push(card_model::suspend_trigger(true));
                self.abilities.push((
                    0,
                    AbilityDef::Suspend {
                        n,
                        mana,
                        upkeep,
                        last,
                    },
                ));
            } else {
                tx.block("kw:Suspend");
            }
            return true;
        }
        if let Some(price) = k.strip_prefix("Emerge:") {
            let (keyword, quality, price) = match price.strip_suffix(":Artifact") {
                Some(mana) => ("Emerge from artifact", CardType::Artifact, mana),
                None => ("Emerge", CardType::Creature, price),
            };
            if let Ok(Some(mana)) = mana_cost(price)
                && !mana.symbols.is_empty()
                && !mana.has_x()
                && printed_keyword_cost(face.oracle.as_deref(), keyword).as_ref() == Some(&mana)
            {
                self.abilities.push((
                    0,
                    AbilityDef::AlternativeCost(AltCost {
                        kind: AltKind::Emerge(quality),
                        cost: Cost {
                            mana: Some(mana),
                            ..Cost::default()
                        },
                        only_if: None,
                        own_mana: false,
                    }),
                ));
            } else {
                tx.block("kw:Emerge quality or price");
            }
            return true;
        }
        if let Some(name) = k.strip_prefix("Offering:") {
            let kind = if name == "Artifact" {
                Some(card_model::Offering::Artifact)
            } else {
                card_model::CreatureType::named(name).map(card_model::Offering::CreatureType)
            };
            if let Some(kind) = kind {
                self.abilities.push((0, AbilityDef::Offering(kind)));
            } else {
                tx.block("kw:Offering quality");
            }
            return true;
        }
        // D-359. A timing-only permission, independent of the
        // object's zone permissions and of actual Flash.
        if k == "MayFlashSac" {
            if !self.def.has_type(CardType::Enchantment) {
                tx.block("kw:MayFlashSac card type");
            } else {
                let cleanup = tx.granted.len() as u16;
                tx.granted.push(card_model::cleanup_sacrifice());
                self.abilities
                    .push((0, AbilityDef::FlashWithSacrifice { cleanup }));
            }
            return true;
        }
        // D-483. Fuse is checked and assembled on the combined card.
        if k == "Fuse" {
            return true;
        }
        if k == "Mayhem" {
            if face.types.iter().any(|t| t == "Land") {
                self.abilities.push((0, AbilityDef::MayhemPlay));
            } else {
                tx.block("kw:Mayhem needs a cost on a spell");
            }
            return true;
        }
        false
    }
}

//! CR 123.6. Bind a name sticker to its own immediate instruction.
//! A reflexive trigger has different timing and cannot use this path.

use super::{Record, Tx, require_fields};
use card_model::{AbilityDef, ManaType, NameStickerReward};

impl<'a> Tx<'a> {
    pub(super) fn name_sticker_trigger(&mut self, rec: &Record, exec: &str) -> Option<AbilityDef> {
        if self.granting != 0 {
            return None;
        }
        require_fields(
            rec,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Card.Self"),
                ("OptionalDecider", "You"),
                ("Execute", exec),
            ],
        )?;
        let placement = self.sub(exec)?;
        let next = placement.get("SubAbility")?;
        require_fields(
            placement,
            &[
                ("DB", "PutSticker"),
                ("Defined", "Self"),
                ("Kind", "Name"),
                ("SubAbility", next),
            ],
        )?;
        let action = self.sub(next)?;
        const N: &str = "StickerUniqueVowels";
        let reward = match action.get("DB")? {
            "Mana" => {
                let symbol = action.get("Produced")?;
                require_fields(
                    action,
                    &[("DB", "Mana"), ("Produced", symbol), ("Amount", N)],
                )?;
                let mana = ManaType::ALL
                    .into_iter()
                    .find(|m| &m.symbol()[1..2] == symbol)?;
                NameStickerReward::Mana(mana)
            }
            "GainLife" => {
                require_fields(
                    action,
                    &[("DB", "GainLife"), ("Defined", "You"), ("LifeAmount", N)],
                )?;
                NameStickerReward::Life
            }
            "PutCounter" => {
                require_fields(
                    action,
                    &[
                        ("DB", "PutCounter"),
                        ("Defined", "Self"),
                        ("CounterType", "P1P1"),
                        ("CounterNum", N),
                    ],
                )?;
                NameStickerReward::PlusOneCounters
            }
            "Dig" => {
                require_fields(
                    action,
                    &[
                        ("DB", "Dig"),
                        ("DigNum", N),
                        ("ChangeNum", "1"),
                        ("DestinationZone2", "Library"),
                        ("LibraryPosition2", "-1"),
                    ],
                )?;
                NameStickerReward::LookAndTakeOne
            }
            _ => return None,
        };
        Some(reward.trigger())
    }
}

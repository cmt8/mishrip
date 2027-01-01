//! Read only the name slots of a sheet. A sheet stays outside the
//! playable card catalog, and compiling a card still checks all its rules.
use super::{Record, Script};
use card_model::NameStickerSheet;
use std::collections::BTreeSet;

pub(super) fn names(script: &Script) -> Option<NameStickerSheet> {
    let [f] = script.faces.as_slice() else {
        return None;
    };
    if f.types != ["Stickers"] || script.alternate_mode.is_some() || script.meld_pair.is_some() {
        return None;
    }
    let [keyword] = f.keywords.as_slice() else {
        return None;
    };
    let mut seen = BTreeSet::new();
    let mut slots = Vec::new();
    for key in keyword.strip_prefix("StickerSheet:")?.split(',') {
        if !seen.insert(key) {
            return None;
        }
        let raw = f.svars.get(key)?;
        let r = Record::parse(raw);
        if r.get("Kind")? == "Name" {
            if r.params.len() != 2 || raw.split('|').count() != 2 {
                return None;
            }
            slots.push(r.get("Word")?.to_owned());
        }
    }
    let sheet = NameStickerSheet {
        names: slots.try_into().ok()?,
    };
    (sheet.well_formed() && f.name == sheet.names.join(" ")).then_some(sheet)
}

#[cfg(test)]
mod tests {
    use super::super::Library;
    const SHEET: &str = "Name:Lake Hidden Path Gate
ManaCost:no cost
Types:Stickers
K:StickerSheet:One,Two,Art,Three
SVar:One:Kind$ Name | Word$ Lake
SVar:Two:Kind$ Name | Word$ Hidden Path
SVar:Art:Kind$ Art
SVar:Three:Kind$ Name | Word$ Gate";

    fn read(sheet: &str) -> Library {
        Library::build(&[("example".into(), sheet.into())], &[], None)
    }

    #[test]
    fn ordered_name_slots_are_setup_data_only() {
        let lib = read(SHEET);
        assert!(lib.cards.is_empty() && lib.tokens.is_empty());
        assert_eq!(
            lib.name_sticker_sheets["Lake Hidden Path Gate"].names,
            ["Lake", "Hidden Path", "Gate"]
        );
        for (old, new) in [
            ("One,Two", "Two,One"),
            ("One,Two", "One,One"),
            ("Two,Art", "Missing,Art"),
            ("Word$ Gate", "Word$ Gate | TicketCost$ 1"),
            ("Name | Word$ Lake", "Art | Word$ Lake"),
            ("Types:Stickers", "Types:Creature"),
        ] {
            assert!(
                read(&SHEET.replace(old, new))
                    .name_sticker_sheets
                    .is_empty()
            );
        }
    }
}

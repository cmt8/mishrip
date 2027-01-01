//! Compile a face in script order, including the keywords that add abilities.
//! Each handler writes to the same definition and uses the same translation
//! context. A recognized keyword consumes exactly one printed line.

mod abilities;
mod additional;
mod attachments;
mod counters;
mod intrinsic;
mod links;
mod prices;
mod printed;
mod records;
mod special;
mod upkeep;
mod zones;

use super::{
    Blockers, Compiled, Face, Known, LineOrder, Raised, TrigCtx, Tx, ability_records,
    chosen_blockers, keyword_blocker, keywords, optional_path, oracle_words_missing,
    paired_cast_copy, trigger_zone_missing, without_token_quote,
};
use card_model::{AbilityDef, ActivationZone, CardDef, CardType, Keyword};
use std::collections::BTreeSet;

/// Compile one face of a script as a card of its own.
pub(super) fn compile_face(face: &Face, known: &Known) -> Result<Compiled, Blockers> {
    let merged = paired_cast_copy(face);
    let face = merged.as_ref().unwrap_or(face);
    let early = Blockers::new();
    let parsed = ability_records(face);
    // D-565. Specialize only spells whose target bounds branch
    // on the payment. Numeric kicker amounts remain ordinary effects.
    let kicker_targets = face.keywords.iter().any(|k| k.starts_with("Kicker:"))
        && face
            .abilities
            .iter()
            .chain(parsed.iter().map(|(_, r)| r))
            .any(|r| {
                r.get("TargetMin")
                    .and_then(|var| face.svars.get(var))
                    .is_some_and(|v| v.starts_with("Count$Kicked."))
            });
    let instant_gift = face.keywords.iter().any(|k| k == "Gift")
        && face.types.iter().any(|t| t == "Instant" || t == "Sorcery");
    let paths = if kicker_targets || instant_gift {
        let paths = optional_path(face, &parsed, false).zip(optional_path(face, &parsed, true));
        Some(paths.ok_or_else(|| {
            Blockers::from([if kicker_targets {
                "kw:kicker target shape"
            } else {
                "kw:Gift spell shape"
            }
            .into()])
        })?)
    } else {
        None
    };
    let mut tx = Tx {
        face,
        blockers: Raised {
            raised: early.len(),
            set: early,
        },
        pending_is: None,
        entry_payment: None,
        entry_others: None,
        outcome: None,
        other_die: None,
        used_svars: BTreeSet::new(),
        tokens: BTreeSet::new(),
        has_x_cost: false,
        spell_cost: false,
        in_trigger: false,
        self_props: false,
        distinct_player_mode: None,
        zone_defaulted: false,
        from_zone: ActivationZone::Battlefield,
        trig: TrigCtx::default(),
        cast_kinds: None,
        optional_trigger: false,
        in_spell: false,
        additional: Vec::new(),
        enchant: None,
        equipment: face.types.iter().any(|t| t == "Equipment"),
        records: &parsed,
        known,
        granted: Vec::new(),
        granting: 0,
        grant_path: [None; 3],
        lone_grant: false,
        in_effect: false,
        chain_targets: None,
        damage_parent: None,
        read_target: false,
        it_is_you: BTreeSet::new(),
        took_it_for_this: false,
        player_is_you: BTreeSet::new(),
        took_player_for_you: false,
        nothing: false,
        counted_mana_value: false,
        memory: false,
        delayed_noted: None,
        in_delayed: false,
        each: None,
        each_memory: false,
    };

    let mut card = PrintedFace::printed(&mut tx);
    card.keywords(&mut tx, instant_gift, paths.is_some());
    let named_cast = card.actions(&mut tx, paths.as_ref());
    card.other_records(&mut tx, named_cast);
    let def = card.finish(&mut tx);
    // A variable holding an ability that nothing refers to means part of the card was
    // not understood.
    // (Only reported for a card that is otherwise understood: when something else is
    // blocked, the abilities it would have used are unused as a consequence.)
    if tx.blockers.is_empty() {
        for (name, record) in &parsed {
            // D-467. An AI hint can itself contain a pipe between
            // preferred cost filters (script-format.md §8). Never
            // exempt an actual ability merely because of its name.
            let preferences = name == "AIPreference"
                && !record.params.is_empty()
                && record
                    .params
                    .iter()
                    .all(|(key, _)| matches!(key.as_str(), "SacCost" | "DiscardCost"));
            if !preferences && !tx.used_svars.contains(name) {
                tx.block("svar:unused-ability");
            }
        }
    }
    for b in chosen_blockers(&def) {
        tx.block(b);
    }
    // Forge scripts leave out some things the card says where its AI would never choose
    // otherwise ("you may put a counter", "another target creature" on an ability that
    // sacrifices its source). The card as compiled is read back against its Oracle text
    // for those words.
    if tx.blockers.is_empty()
        && let Some(oracle) = &face.oracle
    {
        let checked = without_token_quote(oracle, &def, tx.known);
        for word in oracle_words_missing(&checked, &def) {
            tx.block(format!("oracle:{word}"));
        }
        if tx.zone_defaulted && trigger_zone_missing(oracle, &face.name, &def) {
            tx.block("oracle:a trigger names another zone");
        }
    }
    if tx.blockers.is_empty() {
        Ok(Compiled {
            def,
            tokens: tx.tokens,
        })
    } else {
        Err(tx.blockers.set)
    }
}

/// Keep printed order separate from the order of parsing. The engine
/// assigns ability IDs from the final order, including granted abilities.
struct PrintedFace {
    def: CardDef,
    abilities: Vec<(usize, AbilityDef)>,
    equips: Vec<AbilityDef>,
    starred: (bool, bool),
    station: Option<u32>,
    next_class_level: u8,
    order: LineOrder,
    pair_choice: bool,
}

impl PrintedFace {
    fn keywords(&mut self, tx: &mut Tx<'_>, instant_gift: bool, has_paths: bool) {
        let face = tx.face;
        // CR 702.11. Together these cover all targeting abilities,
        // regardless of the type or zone of the source.
        const FROM_ABILITIES: [&str; 2] = [
            "Hexproof:Activated:activated abilities",
            "Hexproof:Triggered:triggered abilities",
        ];
        let both = FROM_ABILITIES
            .iter()
            .all(|q| face.keywords.iter().any(|k| k == q));
        for (index, k) in face.keywords.iter().enumerate() {
            if let Some(name) = k.strip_prefix("ETBReplacement:Other:")
                && tx.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "GenericChoice"))
                        && r.get("SetChosenMode").is_none()
                })
            {
                if tx
                    .keyword_pair_entry(name, &mut self.abilities, &self.order)
                    .is_some()
                {
                    self.pair_choice = true;
                } else {
                    tx.block("kw:ETBReplacement:unsupported keyword pairs");
                }
                continue;
            }
            if let Some(text) = k.strip_prefix("Backup:") {
                let before = tx.blockers.len();
                if self.def.has_type(CardType::Creature)
                    && let Some(ability) = tx.backup(index, text)
                {
                    self.abilities.push((0, ability));
                } else {
                    tx.explained(before, "kw:Backup printed abilities");
                }
                continue;
            }
            if both && FROM_ABILITIES.contains(&k.as_str()) {
                if k == FROM_ABILITIES[0] {
                    self.def.keywords.push(Keyword::HexproofFromAbilities);
                }
                continue;
            }
            if k == "Gift" {
                if !instant_gift {
                    if tx.permanent()
                        && !has_paths
                        && let Some(gift) = tx.gift()
                    {
                        self.abilities.push((0, gift.entry_trigger()));
                    } else {
                        tx.block("kw:Gift permanent shape");
                    }
                }
                continue;
            }

            // Stop at the first recognized form, including malformed forms.
            if self.intrinsic_keyword(tx, k)
                || self.creature_keyword(tx, k)
                || self.attachment_keyword(tx, k)
                || self.ability_keyword(tx, k)
                || self.hand_keyword(tx, k)
                || self.additional_keyword(tx, k)
                || self.special_keyword(tx, k)
                || self.suspend_keyword(tx, k)
                || self.zone_keyword(tx, k)
                || self.upkeep_keyword(tx, k)
                || self.price_keyword(tx, k)
                || self.counter_keyword(tx, k)
            {
                continue;
            }
            match keywords(k) {
                Some(k) => self.def.keywords.extend(k),
                None if k.starts_with("Protection") => tx.block(keyword_blocker(k)),
                None => {
                    let name = k.split(':').next().unwrap_or(k);
                    let name = name
                        .split(|c: char| c.is_ascii_digit())
                        .next()
                        .unwrap_or(name);
                    tx.block(format!("kw:{}", name.trim()));
                }
            }
        }
    }
}

//! Printed characteristics, intrinsic entry rules and the first abilities of a permanent.

use super::super::{
    Tx, card_type, color, combat_charm, line_order, read_mana_cost, spell_blight_x,
    spell_waterbend_x,
};
use super::PrintedFace;
use card_model::{
    AbilityDef, Amount, BasicLandType, CardDef, CardType, CounterKind, ManaCost, ReplaceWith,
    Replaces, Supertype,
};

impl PrintedFace {
    pub(super) fn printed(tx: &mut Tx<'_>) -> Self {
        let face = tx.face;
        let mut def = CardDef {
            name: face.name.clone(),
            ..CardDef::default()
        };
        for line in &face.unknown {
            tx.block(format!("line:{}", line.split(':').next().unwrap_or("?")));
        }
        // Comments (D-078): reviewed ones are ignored, as Forge does; one that says the script
        // is incomplete, or one nobody has read, blocks.
        for b in super::super::super::comments::blockers(&face.comments) {
            tx.block(b);
        }
        // Printed characteristics.
        match read_mana_cost(face.mana_cost.as_deref().unwrap_or("no cost"), true) {
            Ok(c) => {
                tx.has_x_cost = c.as_ref().is_some_and(ManaCost::has_x)
                    || spell_waterbend_x(face)
                    || spell_blight_x(face);
                // {X} in the cost is announced by the caster — unless the script defines X
                // as something else ("X is the target's mana value": the cost then follows
                // from the target). That isn't an announced X: not compiled.
                if tx.has_x_cost && face.svars.get("X").is_some_and(|v| v != "Count$xPaid") {
                    tx.block("cost:X defined by the script");
                }
                def.mana_cost = c;
            }
            Err(b) => tx.block(b),
        }
        for word in &face.types {
            if let Some(t) = card_type(word) {
                def.card_types.push(t);
                continue;
            }
            match word.as_str() {
                "Basic" => def.supertypes.push(Supertype::Basic),
                "Legendary" => def.supertypes.push(Supertype::Legendary),
                "Snow" => def.supertypes.push(Supertype::Snow),
                "World" => def.supertypes.push(Supertype::World),
                // Basic land types on a land carry its mana ability (CR 305.6); every other
                // subtype, a land's included ("Desert", "Gate"), is kept by name.
                "Plains" | "Island" | "Swamp" | "Mountain" | "Forest"
                    if def.card_types.contains(&CardType::Land) =>
                {
                    def.land_types.push(match word.as_str() {
                        "Plains" => BasicLandType::Plains,
                        "Island" => BasicLandType::Island,
                        "Swamp" => BasicLandType::Swamp,
                        "Mountain" => BasicLandType::Mountain,
                        _ => BasicLandType::Forest,
                    })
                }
                "Ongoing" => def.supertypes.push(Supertype::Ongoing),
                other => def.creature_types.push(other.to_string()),
            }
        }
        // "*" (also "1+*"): defined by a characteristic-defining ability, checked once the
        // abilities are compiled. Until then — and in a zone-less context — it is 0 (CR 208.2a).
        let mut starred = (false, false);
        if let Some((p, t)) = &face.pt {
            let value = |text: &str, starred: &mut bool| match text.parse::<i32>() {
                Ok(n) => Some(n),
                Err(_) if text.contains('*') => {
                    *starred = true;
                    Some(0)
                }
                Err(_) => None,
            };
            match (value(p, &mut starred.0), value(t, &mut starred.1)) {
                (Some(p), Some(t)) => {
                    def.power = Some(p);
                    def.toughness = Some(t);
                }
                _ => tx.block("pt:variable"),
            }
        }
        if let Some(colors) = &face.colors {
            let mut cs = Vec::new();
            for c in colors.split(',') {
                // `Colors:colorless`: no color, said outright (CR 105.2c) — a token's script says
                // so where its mana cost ("no cost") has none to derive.
                if c.trim() == "colorless" && colors.trim() == "colorless" {
                    continue;
                }
                let mut w = c.trim().to_string();
                if let Some(f) = w.get_mut(0..1) {
                    f.make_ascii_uppercase();
                }
                match color(&w) {
                    Some(c) => cs.push(c),
                    None => tx.block(format!("colors:{c}")),
                }
            }
            cs.sort();
            def.colors = Some(cs);
        }
        // Abilities, in the order the engine's own scripts use: as written, line kind by line
        // kind (the order within a kind is the script's).
        let mut abilities: Vec<(usize, AbilityDef)> = Vec::new();
        let station = None;
        // CR 715.3a–b, 702.155c. Read ahead replaces the single
        // counter. Multiple instances give the same intrinsic ability.
        if face.types.iter().any(|t| t == "Saga") {
            let with = if face.keywords.iter().any(|k| k == "Read ahead") {
                ReplaceWith::ReadAhead
            } else {
                ReplaceWith::EntersWithCounters {
                    kind: CounterKind::LORE,
                    n: 1,
                }
            };
            abilities.push((
                0,
                AbilityDef::Replacement {
                    replaces: Replaces::ThisEnters,
                    with,
                },
            ));
        }
        // CR 310.4b, 310.12b. Printed defense is an entry replacement.
        // Reaching zero is separate from removing the last counter.
        if def.has_type(CardType::Battle) {
            match face
                .defense
                .as_deref()
                .and_then(|s| s.trim().parse::<u32>().ok())
            {
                Some(n) if def.creature_types == ["Siege"] => {
                    def.defense = Some(n);
                    abilities.push((
                        0,
                        AbilityDef::Replacement {
                            replaces: Replaces::ThisEnters,
                            with: ReplaceWith::EntersWithCounters {
                                kind: CounterKind::DEFENSE,
                                n,
                            },
                        },
                    ));
                    abilities.push((0, card_model::siege_defeated()));
                }
                _ => tx.block("battle:expected a Siege with printed defense"),
            }
        } else if face.defense.is_some() {
            tx.block("line:Defense on a card that isn't a battle");
        }
        // CR 306.5a–b: a planeswalker's printed loyalty, and its intrinsic ability "This
        // permanent enters with a number of loyalty counters on it equal to its printed loyalty
        // number" (a replacement effect, CR 614.1c).
        if let Some(l) = &face.loyalty {
            let planeswalker = def.card_types.contains(&CardType::Planeswalker);
            match l.trim().parse::<u32>() {
                Ok(n) if planeswalker => {
                    def.loyalty = Some(n);
                    abilities.push((
                        0,
                        AbilityDef::Replacement {
                            replaces: Replaces::ThisEnters,
                            with: ReplaceWith::EntersWithCounters {
                                kind: CounterKind::LOYALTY,
                                n,
                            },
                        },
                    ));
                }
                Err(_)
                    if planeswalker
                        && l.trim() == "X"
                        && def.mana_cost.as_ref().is_some_and(ManaCost::has_x)
                        && tx.svar("X") == Some("Count$xPaid") =>
                {
                    abilities.push((
                        0,
                        AbilityDef::Replacement {
                            replaces: Replaces::ThisEnters,
                            with: ReplaceWith::EntersWithCounted {
                                kind: CounterKind::LOYALTY,
                                amount: Amount::X,
                            },
                        },
                    ));
                }
                Ok(_) => tx.block("line:Loyalty on a card that isn't a planeswalker"),
                Err(_) => tx.block("line:Loyalty not a number"),
            }
        }
        // CR 903.3a. Forge also encodes this permission as
        // plain text. Only this exact line represents an ability.
        if let Some(text) = face.text.as_deref() {
            if text == "CARDNAME can be your commander."
                && def.supertypes.contains(&Supertype::Legendary)
                && def.card_types.contains(&CardType::Planeswalker)
                && !face.keywords.iter().any(|k| k == text)
            {
                abilities.push((
                    0,
                    AbilityDef::Commander(card_model::CommanderRule::CanBeCommander),
                ));
            } else if !(text == "Cast this spell only during your turn and only during combat."
                && combat_charm(face)
                && face.abilities[0].get("PlayerTurn") == Some("True")
                && face.abilities[0].get("OpponentTurn").is_none()
                && face.abilities[0].get("ActivationFirstCombat").is_none()
                && matches!(face.abilities[0].get("Cost"), None | Some("0")))
            {
                tx.block("line:Text");
            }
        }
        // Equip abilities are printed last.
        let equips: Vec<AbilityDef> = Vec::new();
        let next_class_level = 2;

        Self {
            def,
            abilities,
            equips,
            starred,
            station,
            next_class_level,
            order: line_order(face),
            pair_choice: false,
        }
    }
}

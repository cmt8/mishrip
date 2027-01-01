//! Parse Forge card properties and combine alternatives into selectors.
//! Preserve per-branch restrictions when alternatives overlap.

use super::{
    Alt, Chain, Rd, Record, Tx, card_type, cast_test, color, keyword, landwalk, merge, merge_bare,
    narrow, owned, require_fields, shape, spell_cast_test,
};
use card_model::{
    AffectZone, Amount, AttachmentFilter, CardType, CastTarget, Color, ContinuousEffect, Effect,
    Entered, Keyword, ObjFilter, OfChosen, Selector, Supertype, TargetFilter, Who,
};

impl<'a> Tx<'a> {
    // ------------------------------------------------------------------ filters

    /// D-190, D-383. Mark only filters with a binding supplied by
    /// the resolving instruction or the cast event.
    pub(super) fn resolving_filter<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Option<T>,
    ) -> Option<T> {
        let old = core::mem::replace(&mut self.counted_mana_value, true);
        let result = read(self);
        self.counted_mana_value = old;
        result
    }

    /// One alternative of a filter. `None` (with a blocker recorded) if not understood.
    pub(super) fn alt(&mut self, text: &str) -> Option<Alt> {
        let mut parts = text.split('.');
        let head = parts.next().unwrap_or("").trim();
        let props: Vec<&str> = parts
            .flat_map(|p| p.split('+'))
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        let mut s = Selector::default();
        match head {
            "Card" | "Permanent" => {}
            // D-1044. A type word can itself be a supertype.
            "Legendary" => s.supertypes.push(Supertype::Legendary),
            "Snow" => s.supertypes.push(Supertype::Snow),
            "Basic" => s.supertypes.push(Supertype::Basic),
            _ => match card_type(head) {
                Some(t) => s.types.push(t),
                None if self.known.subtypes.contains(head) => s.subtypes.push(head.to_string()),
                None => {
                    self.block(format!("filter:{head}"));
                    return None;
                }
            },
        }
        let mut this = false;
        let mut ok = true;
        let about_this = props.contains(&"Self");
        for p in props {
            match p {
                "Self" => this = true,
                // D-462. Forge's CardProperty uses these escapes to avoid
                // separating alternatives or splitting a multiword name.
                word if word.starts_with("named") || word.starts_with("!named") => {
                    let (exclude, word) =
                        word.strip_prefix('!').map_or((false, word), |w| (true, w));
                    let name = word[5..].replace(';', ",").replace('_', " ");
                    if name.trim().is_empty()
                        || name.trim() != name
                        || matches!(name.as_str(), "CARDNAME" | "NICKNAME")
                        || !s.names.is_empty()
                        || s.not_name.is_some()
                        || name.contains(" // ")
                    {
                        self.block("filter:invalid or repeated specified name");
                        return None;
                    }
                    if exclude {
                        s.not_name = Some(name);
                    } else {
                        s.names.push(name);
                    }
                }
                // D-297. Card.Permanent tests for a permanent card
                // even when the card is in a hand, graveyard or library.
                "Permanent" if head == "Card" => {
                    for ty in [CardType::Instant, CardType::Sorcery] {
                        if !s.not_types.contains(&ty) {
                            s.not_types.push(ty);
                        }
                    }
                }
                p if head == "Creature"
                    && (p.starts_with("basePowerEQ") || p.starts_with("baseToughnessEQ")) =>
                {
                    let (slot, value) = if let Some(raw) = p.strip_prefix("basePowerEQ") {
                        (&mut s.base_power, raw)
                    } else {
                        (&mut s.base_toughness, p.strip_prefix("baseToughnessEQ")?)
                    };
                    if let Ok(n) = value.parse::<i32>()
                        && slot.is_none()
                    {
                        *slot = Some(n);
                    } else {
                        self.block("filter:invalid or repeated base stat");
                        ok = false;
                    }
                }
                "powerGTbasePower" if head == "Creature" => s.above_base_power = true,
                "powerLTtoughness" if head == "Creature" => s.toughness_above_power = true,
                "equalPT" if head == "Creature" => s.equal_pt = true,
                "equipped" | "!equipped" | "enchanted" | "!enchanted" | "modified" => {
                    let status = match p {
                        "equipped" | "!equipped" => AttachmentFilter::Equipped(p == "equipped"),
                        "enchanted" | "!enchanted" => AttachmentFilter::Enchanted(p == "enchanted"),
                        _ => AttachmentFilter::Modified,
                    };
                    if s.attachment.replace(status).is_some() {
                        self.block("filter:multiple attachment relationships");
                        ok = false;
                    }
                }
                // "If you cast it", "if it was cast from your hand" (CR 400.7d): only of this
                // card entering (D-111).
                p if about_this && self.self_props && cast_test(p).is_some() => {
                    if s.cast.is_some() {
                        self.block("filter:two wasCast");
                        ok = false;
                    }
                    s.cast = cast_test(p);
                }
                // Forge's `Other` compares the card (the same card that left and came back
                // is not "other"); `StrictlyOther` compares the object as it is now
                // (`equalsWithGameTimestamp`, CardProperty.java). An object is one
                // incarnation here (CR 400.7: a card that changed zones is a new object,
                // with a new id), so a selector's `other` is already the strict one (D-097).
                "Other" | "StrictlyOther" => s.other = true,
                // CR 102.4 (2026-11-06). In all supported games
                // your team consists of you alone.
                "YouCtrl" | "YourTeamCtrl" if s.controller == Who::Any => s.controller = Who::You,
                "OppCtrl" if s.controller == Who::Any => s.controller = Who::Opponent,
                // "You don't control": every other player is an opponent in the games the
                // engine plays (no teams, CR 102.3), so the same set (D-072).
                "YouDontCtrl" if s.controller == Who::Any => s.controller = Who::Opponent,
                // Whose card it is, whoever controls it (CR 108.3). For cards outside
                // the battlefield see `owned`.
                // D-659. CardProperty compares the card's owner with you,
                // independently of who controls it. In a free-for-all all
                // other players are opponents (CR 102.3, 108.3).
                "YouOwn" | "OppOwn" | "YouDontOwn" => {
                    let owner = if p == "YouOwn" {
                        Who::You
                    } else {
                        Who::Opponent
                    };
                    if s.owner != Who::Any && owner != s.owner {
                        self.block("filter:contradictory owners");
                        ok = false;
                    }
                    s.owner = owner;
                }
                // CR 702.112b. Renowned is a designation of a permanent.
                "IsRenowned" if matches!(head, "Creature" | "Card") && s.renowned.is_none() => {
                    s.renowned = Some(true);
                }
                "hasXCost" if s.mana_test.is_none() => {
                    s.mana_test = Some(card_model::ManaTest::CostContainsX)
                }
                // D-1570. Only permanent filters here. Restrictions on
                // casting a spell need the proposed value of X (D-784).
                "cmcOdd" | "cmcEven"
                    if head == "Permanent"
                        && self.in_spell
                        && !self.in_effect
                        && s.mana_test.is_none() =>
                {
                    s.mana_test = Some(if p == "cmcOdd" {
                        card_model::ManaTest::OddValue
                    } else {
                        card_model::ManaTest::EvenValue
                    })
                }
                // D-1238. Mana value modulo two, remainder zero.
                "cmcM20" if s.mana_test.is_none() => {
                    s.mana_test = Some(card_model::ManaTest::EvenValue)
                }
                // CR 716.2a: "that has an Adventure".
                "AdventureCard" => s.has_adventure = Some(true),
                // D-126: CardProperty checks the card's designation (CR 903.3)
                // and the presence of counters of any kind (CR 122.1).
                "HasCounters" | "!HasCounters" | "IsCommander" | "!IsCommander" => {
                    let slot = if p.ends_with("IsCommander") {
                        &mut s.commander
                    } else {
                        &mut s.has_counters
                    };
                    let yes = !p.starts_with('!');
                    if slot.replace(yes).is_some_and(|prev| prev != yes) {
                        self.block(format!("filter:conflicting {p}"));
                        ok = false;
                    }
                }
                "attackedThisTurn" | "!attackedThisTurn" | "blockedThisTurn"
                | "!blockedThisTurn" => {
                    use card_model::DeclarationTest::*;
                    let yes = !p.starts_with('!');
                    let test = if p.ends_with("attackedThisTurn") {
                        Attacked(yes)
                    } else {
                        Blocked(yes)
                    };
                    if s.declared.replace(test).is_some() {
                        self.block("filter:multiple declaration tests");
                        ok = false;
                    }
                }
                "wasDealtDamageThisTurn"
                | "!wasDealtDamageThisTurn"
                | "dealtDamageThisTurn"
                | "dealtDamageToYouThisTurn"
                | "dealtCombatDamageThisTurn You"
                | "dealtDamageToOppThisTurn"
                | "dealtDamagetoAny"
                | "!dealtDamagetoAny" => {
                    use card_model::DamageTest::*;
                    let test = match p {
                        "wasDealtDamageThisTurn" => ReceivedThisTurn,
                        "!wasDealtDamageThisTurn" => NotReceivedThisTurn,
                        "dealtDamageThisTurn" => DealtThisTurn,
                        "dealtDamageToYouThisTurn" => DealtToYouThisTurn,
                        "dealtCombatDamageThisTurn You" => DealtCombatToYouThisTurn,
                        "dealtDamageToOppThisTurn" => DealtToOpponentThisTurn,
                        "dealtDamagetoAny" => EverDealt,
                        _ => NeverDealt,
                    };
                    if s.damage.replace(test).is_some() {
                        self.block("filter:multiple damage tests");
                        ok = false;
                    }
                }
                "!token" | "nonToken" => s.token = Some(false),
                "token" => s.token = Some(true),
                // Forge `tokenCreated`: a token, not a copied spell (CardProperty: "copied
                // spell don't count"; CR 608.3f).
                "tokenCreated" => {
                    s.token = Some(true);
                    s.created = true;
                }
                "Basic" => s.supertypes.push(Supertype::Basic),
                // "With a basic land type" (Forge's `hasABasicLandType`): at least one of
                // the five (CR 205.3i); a selector's subtypes are "any of these".
                "hasABasicLandType" if s.subtypes.is_empty() => {
                    s.subtypes = ["Plains", "Island", "Swamp", "Mountain", "Forest"]
                        .iter()
                        .map(|t| t.to_string())
                        .collect();
                }
                // CR 700.12. A single "any of" or "none of" group,
                // independent of the object's required card types.
                "Outlaw" | "!Outlaw" => {
                    if !s.subtypes.is_empty()
                        || !s.not_subtypes.is_empty()
                        || matches!(s.chosen, Some(OfChosen::Type | OfChosen::NotType))
                    {
                        self.block("filter:Outlaw with another subtype restriction");
                        return None;
                    }
                    let kinds = card_model::OUTLAW_TYPES
                        .iter()
                        .map(|t| t.to_string())
                        .collect();
                    if p == "Outlaw" {
                        s.subtypes = kinds;
                    } else {
                        s.not_subtypes = kinds;
                    }
                }
                "Historic" | "!Historic" => {
                    if s.historic.replace(p == "Historic").is_some() {
                        self.block("filter:multiple historic tests");
                        return None;
                    }
                }
                "Legendary" => s.supertypes.push(Supertype::Legendary),
                // D-1375, CR 700.16. One inclusive color test plus two
                // independent restrictions on current characteristics.
                "Worthy"
                    if head == "Creature"
                        && s.colors.is_empty()
                        && s.chosen != Some(OfChosen::Color) =>
                {
                    s.supertypes.push(Supertype::Legendary);
                    s.not_subtypes.push("Villain".into());
                    s.colors = vec![Color::Red, Color::White];
                }
                "!Legendary" => s.not_supertypes.push(Supertype::Legendary),
                "Snow" => s.supertypes.push(Supertype::Snow),
                "MultiColor" | "MonoColor" | "nonColorless" | "AllColors" => {
                    use card_model::ColorCount;
                    if s.color_count.is_some() || s.not_colors.len() == 5 {
                        self.block("filter:two color counts");
                        return None;
                    }
                    s.color_count = Some(match p {
                        "MultiColor" => ColorCount::Multicolored,
                        "MonoColor" => ColorCount::Monocolored,
                        "AllColors" => ColorCount::All,
                        _ => ColorCount::Colored,
                    });
                }
                // Colorless (CR 105.2c): none of the five colors.
                "Colorless" => {
                    if s.color_count.is_some() {
                        self.block("filter:two color counts");
                        return None;
                    }
                    s.not_colors = vec![
                        Color::White,
                        Color::Blue,
                        Color::Black,
                        Color::Red,
                        Color::Green,
                    ]
                }
                "tapped" | "untapped" if s.tapped.is_none() => s.tapped = Some(p == "tapped"),
                "faceDown" | "faceUp" if s.face_down.is_none() => {
                    s.face_down = Some(p == "faceDown")
                }
                // "Those cards" of the chain being compiled (D-069) — not the memory of an
                // effect object, which `in_effect` reads.
                "IsRemembered" if self.memory && !self.in_effect => s.noted = Some(true),
                "!IsRemembered" if self.memory && !self.in_effect => s.noted = Some(false),
                "attacking" | "!attacking" if s.attacking.is_none() => {
                    s.attacking = Some(p == "attacking")
                }
                "blocking" | "!blocking" if s.blocking.is_none() => {
                    s.blocking = Some(p == "blocking")
                }
                // "Of the chosen type", "that aren't of the chosen type", "of the chosen
                // color" (CR 607.2d). One reference to a choice, and no subtype or color of
                // its own beside it (`Selector::chosen`).
                "ChosenType" | "IsNotChosenType" | "ChosenColor" => {
                    let of = match p {
                        "ChosenType" => OfChosen::Type,
                        "IsNotChosenType" => OfChosen::NotType,
                        _ => OfChosen::Color,
                    };
                    let clash = s.chosen.is_some()
                        || (of == OfChosen::Type && !s.subtypes.is_empty())
                        || (of == OfChosen::Color && !s.colors.is_empty());
                    if clash {
                        self.block(format!("filter:.{p} with another"));
                        ok = false;
                    }
                    s.chosen = Some(of);
                }
                _ => {
                    if let Some(c) = color(p) {
                        // Forge's `+` is "and": "Card.Red+White" is red and white, which
                        // `colors` (at least one of them) can't say.
                        if !s.colors.is_empty() {
                            self.block("filter:two colors");
                            ok = false;
                        }
                        s.colors.push(c);
                    } else if let Some(cmp) = p.strip_prefix("totalPT_") {
                        if head != "Creature"
                            || narrow(cmp, &mut s.total_pt_min, &mut s.total_pt_max).is_none()
                        {
                            self.block("filter:unsupported total power and toughness");
                            ok = false;
                        }
                    } else if let Some(cmp) = p.strip_prefix("power") {
                        if narrow(cmp, &mut s.power_min, &mut s.power_max).is_none() {
                            self.block(format!("filter:.{p}"));
                            ok = false;
                        }
                    } else if let Some(cmp) = p.strip_prefix("toughness") {
                        if narrow(cmp, &mut s.toughness_min, &mut s.toughness_max).is_none() {
                            self.block(format!("filter:.{p}"));
                            ok = false;
                        }
                    // D-190. Work this out on reaching this instruction.
                    } else if self.counted_mana_value
                        && let Some((op, name)) = ["cmcLE", "cmcEQ", "cmcLT"]
                            .into_iter()
                            .find_map(|op| p.strip_prefix(op).map(|name| (op, name)))
                        && name.parse::<u32>().is_err()
                        && self.face.svars.contains_key(name)
                    {
                        use card_model::ManaValueTest;
                        if s.mana_value_min.is_some() || s.mana_value_max.is_some() {
                            self.block("filter:constant and variable mana values");
                            return None;
                        }
                        if s.resolving_mana_value().is_some() {
                            self.block("filter:multiple variable mana values");
                            return None;
                        }
                        self.counted_mana_value = false;
                        let amount = self.expr(name);
                        self.counted_mana_value = true;
                        let a = amount?;
                        match op {
                            "cmcEQ" => {
                                s.mana_value_test = Some(Box::new(ManaValueTest::Exactly(a)))
                            }
                            "cmcLT" => {
                                s.mana_value_test = Some(Box::new(ManaValueTest::LessThan(a)))
                            }
                            _ => s.mana_value_at_most = Some(Box::new(a)),
                        }
                    // "With mana cost {N}" (Forge `ManaCost<N>`: the cost's short string
                    // equals `N` — a generic cost only; D-111).
                    } else if let Some(n) = p
                        .strip_prefix("ManaCost")
                        .and_then(|n| n.parse::<u32>().ok())
                        && s.mana_costs.is_empty()
                    {
                        s.mana_costs.push(
                            card_model::ManaCost::parse(&format!("{{{n}}}"))
                                .expect("a generic mana cost"),
                        );
                    } else if let Some(cmp) = p.strip_prefix("cmc") {
                        if s.resolving_mana_value().is_some() {
                            self.block("filter:constant and variable mana values");
                            return None;
                        }
                        if narrow(cmp, &mut s.mana_value_min, &mut s.mana_value_max).is_none() {
                            self.block(format!("filter:.{p}"));
                            ok = false;
                        }
                    } else if p == "hasKeywordFlash" {
                        s.keywords.push(Keyword::Flash);
                    } else if p == "!hasKeywordFlash" {
                        s.not_keywords.push(Keyword::Flash);
                    } else if let Some(k) = p.strip_prefix("!hasKeyword").and_then(landwalk) {
                        s.not_keywords.push(k);
                    } else if let Some(k) = p.strip_prefix("hasKeyword").and_then(landwalk) {
                        s.keywords.push(k);
                    } else if matches!(p, "NoAbilities" | "!NoAbilities") {
                        if s.with_abilities.replace(p == "!NoAbilities").is_some() {
                            self.block("filter:multiple ability checks");
                            ok = false;
                        }
                    } else if matches!(p, "withProtection" | "withoutProtection") {
                        if s.with_protection.replace(p == "withProtection").is_some() {
                            self.block("filter:multiple protection checks");
                            ok = false;
                        }
                    } else if matches!(p, "withToxic" | "withoutToxic") {
                        if s.with_toxic.replace(p == "withToxic").is_some() {
                            self.block("filter:multiple toxic checks");
                            ok = false;
                        }
                    } else if let Some(k) = p.strip_prefix("without").and_then(keyword) {
                        s.not_keywords.push(k);
                    } else if let Some(k) = p.strip_prefix("with").and_then(keyword) {
                        s.keywords.push(k);
                    // A card type after the head: the object must also have that type (Forge
                    // `hasStringType`, CardStateProperty). After a head that names no type
                    // (`Card`, `Permanent`, a subtype) it is the selector's type; after one
                    // that does ("Creature.Artifact": an artifact creature, both at once) it
                    // goes to `all_types` (D-100).
                    } else if let Some(t) = card_type(p) {
                        if s.types.is_empty() {
                            s.types.push(t);
                        } else if s.types != [t] && !s.all_types.contains(&t) {
                            s.all_types.push(t);
                        }
                    } else if let Some(x) = p.strip_prefix("non") {
                        match card_type(x) {
                            Some(t) => s.not_types.push(t),
                            None if color(x).is_some() => {
                                s.not_colors.extend(color(x));
                            }
                            None if x == "Basic" => s.not_supertypes.push(Supertype::Basic),
                            None if x == "Legendary" => s.not_supertypes.push(Supertype::Legendary),
                            None if x == "Snow" => s.not_supertypes.push(Supertype::Snow),
                            // Aura is a built-in enchantment subtype even
                            // in a catalog without any printed Auras.
                            None if x == "Aura" || self.known.subtypes.contains(x) => {
                                s.not_subtypes.push(x.to_string())
                            }
                            None => {
                                self.block(format!("filter:.{p}"));
                                ok = false;
                            }
                        }
                    // "Entered its current zone this turn" (Forge `Card.enteredThisTurn`, set
                    // by every zone change): needs to know which objects entered a zone
                    // since the turn began. The engine records no such thing (a summoning-
                    // sick permanent is not it: that lasts until its controller's next turn,
                    // and a change of control sets it too), and a new record changes every
                    // golden hash. A named blocker until then (D-097).
                    // "With N or more counters of a kind on it" (Forge `counters_<cmp><n>_<KIND>`:
                    // `Expressions.compare(card.getCounters(kind), cmp, n)`, D-105). A number
                    // written as a variable, and `NE`, stay blocked.
                    } else if let Some(rest) = p.strip_prefix("counters_") {
                        let parsed = rest.split_once('_').and_then(|(test, kind)| {
                            let (cmp, n) = test.split_at_checked(2)?;
                            Some((cmp, n.parse::<u32>().ok()?, kind))
                        });
                        match parsed {
                            Some((cmp, n, kind)) => {
                                let range = match cmp {
                                    "GE" => Some((n, None)),
                                    "LE" => Some((0, Some(n))),
                                    "EQ" => Some((n, Some(n))),
                                    "GT" => n.checked_add(1).map(|m| (m, None)),
                                    "LT" => n.checked_sub(1).map(|m| (0, Some(m))),
                                    _ => None,
                                };
                                let kind = self.counter_kind(Some(kind));
                                match (range, kind) {
                                    (Some((min, max)), Some(kind)) => {
                                        s.counters.push(card_model::CounterTest { kind, min, max })
                                    }
                                    (None, _) => {
                                        self.block(format!(
                                            "filter:.counters_{cmp}<n> (this comparison)"
                                        ));
                                        ok = false;
                                    }
                                    (_, None) => ok = false,
                                }
                            }
                            None => {
                                let shape: String = p
                                    .chars()
                                    .map(|c| if c.is_ascii_digit() { 'N' } else { c })
                                    .collect();
                                self.block(format!("filter:.{shape}"));
                                ok = false;
                            }
                        }
                    } else if p == "ThisTurnEntered" || p == "!ThisTurnEntered" {
                        s.entered = Some(if p.starts_with('!') {
                            Entered::NotThisTurn
                        } else {
                            Entered::ThisTurn
                        });
                    } else if let Some(z) = p.strip_prefix("ThisTurnEnteredFrom_") {
                        // Judged on the zone the object is in now (`Zone.isCardAddedThisTurn`).
                        match z {
                            "Battlefield" | "Graveyard" | "Hand" | "Library" | "Exile" => {
                                s.entered = Some(Entered::ThisTurnFrom(match z {
                                    "Battlefield" => AffectZone::Battlefield,
                                    "Graveyard" => AffectZone::Graveyard,
                                    "Hand" => AffectZone::Hand,
                                    "Library" => AffectZone::Library,
                                    _ => AffectZone::Exile,
                                }));
                            }
                            _ => {
                                self.block(format!("filter:.ThisTurnEnteredFrom_{z}"));
                                ok = false;
                            }
                        }
                    } else if p.trim_start_matches('!').starts_with("ThisTurnEntered") {
                        // `ThisTurnEntered_<zone>`, `…Your…`, `!…From_…`: a card that came
                        // into a particular player's zone; not built.
                        self.block(format!(
                            "filter:.{}ThisTurnEntered<zone> (an entry into a particular zone)",
                            if p.starts_with('!') { "!" } else { "" }
                        ));
                        ok = false;
                    } else if self.known.subtypes.contains(p) && s.subtypes.is_empty() {
                        // "Creature.Zombie": a subtype as a restriction.
                        s.subtypes.push(p.to_string());
                    } else {
                        let shape: String = p
                            .chars()
                            .map(|c| if c.is_ascii_digit() { 'N' } else { c })
                            .collect();
                        self.block(format!("filter:.{shape}"));
                        ok = false;
                    }
                }
            }
        }
        if !ok {
            return None;
        }
        if s.equal_pt && s.toughness_above_power {
            self.block("filter:conflicting power and toughness comparisons");
            return None;
        }
        if s.other && s.not_name.is_some() {
            // A renamed source need not have the excluded name.
            self.block("filter:other plus a specified name exclusion");
            return None;
        }
        if this {
            // `Card.Self` and nothing else.
            if head == "Card" && s == Selector::default() {
                return Some(Alt::This);
            }
            // "When this land enters untapped", "when this enters, if you cast it", "… if
            // it isn't a token" (D-111): judged as it enters (CR 603.10); what it is, or how
            // it was cast (CR 400.7d), stays what it was then.
            let mut rest = s.clone();
            rest.cast = None;
            if rest.tapped == Some(false) {
                rest.tapped = None;
            }
            if rest.token == Some(false) {
                rest.token = None;
            }
            if self.self_props && head == "Card" && rest == Selector::default() {
                return Some(Alt::ThisWith(s));
            }
            self.block("filter:.Self+");
            return None;
        }
        Some(Alt::Sel(s))
    }

    /// D-140. Only these call sites can see both sides of an attachment.
    /// In particular, a dot after "AttachedTo Creature" qualifies the host,
    /// not the Aura. Never strip an unrecognized host restriction.
    pub(super) fn attachment_alt(&mut self, text: &str) -> Option<Alt> {
        if !text.contains("Attached")
            && !text.contains("EquippedBy")
            && !text.contains("EnchantedBy")
        {
            return self.alt(text);
        }
        let mut parts = text.split(['.', '+']);
        let head = parts.next()?;
        let mut bare = String::from(head);
        let mut relation = None;
        while let Some(word) = parts.next() {
            let next = match word {
                "Attached" if self.permanent() && !self.in_effect => AttachmentFilter::OnSource,
                "AttachedBy" if (self.equipment || self.enchant.is_some()) && !self.in_effect => {
                    AttachmentFilter::Host
                }
                // A grant can change which permanent is the source. Only
                // accept the host aliases on the attachment itself.
                "EquippedBy" | "EnchantedBy"
                    if self.granting == 0
                        && !self.in_effect
                        && ((word == "EquippedBy" && self.equipment)
                            || (word == "EnchantedBy" && self.enchant.is_some())) =>
                {
                    AttachmentFilter::Host
                }
                "AttachedTo Creature" | "AttachedTo Land" => {
                    let kind = if word == "AttachedTo Creature" {
                        CardType::Creature
                    } else {
                        CardType::Land
                    };
                    let who = match parts.next() {
                        None => Who::Any,
                        Some("YouCtrl") if text.ends_with(".YouCtrl") => Who::You,
                        _ => return self.alt(text),
                    };
                    AttachmentFilter::OnType(kind, who)
                }
                _ => {
                    bare.push('.');
                    bare.push_str(word);
                    continue;
                }
            };
            if relation.replace(next).is_some() {
                self.block("filter:multiple attachment relationships");
                return None;
            }
        }
        let Some(relation) = relation else {
            return self.alt(text);
        };
        let Alt::Sel(mut sel) = self.alt(&bare)? else {
            self.block("filter:Self with attachment");
            return None;
        };
        if sel.attachment.replace(relation).is_some() {
            self.block("filter:multiple attachment relationships");
            return None;
        }
        Some(Alt::Sel(sel))
    }

    /// A battlefield count, including a static ability's condition. If a
    /// source leaves, its LKI keeps counts of Aura, Equipment and their
    /// union. A more selective count would require more information.
    pub(super) fn count_selector(&mut self, text: &str) -> Option<Selector> {
        if !text.contains("Attached")
            && !text.contains("EquippedBy")
            && !text.contains("EnchantedBy")
        {
            return self.permanent_selector(text);
        }
        let mut selectors = Vec::new();
        for alt in text.split(',') {
            let Alt::Sel(s) = self.attachment_alt(alt.trim())? else {
                self.block("filter:Self-in-selector");
                return None;
            };
            if s.attachment == Some(AttachmentFilter::OnSource)
                && !matches!(alt.trim(), "Equipment.Attached" | "Aura.Attached")
            {
                self.block("filter:qualified source attachment count");
                return None;
            }
            selectors.push(s);
        }
        merge(&selectors).or_else(|| {
            self.block("filter:alternatives");
            None
        })
    }

    /// D-202, D-213. Only battlefield targets and the resolving
    /// instructions that bind an event player or combat relationship.
    pub(super) fn battlefield_relation(&mut self, text: &str) -> Option<Option<Selector>> {
        use card_model::CombatRelation::*;
        let Some((plain, property)) = text.rsplit_once(['+', '.']) else {
            return Some(None);
        };
        let relation = match property {
            // Forge CardProperty asks about the source's attack
            // for DefenderCtrl, but the event's attacker for ControlledBy.
            "ControlledBy TriggeredDefendingPlayer" | "DefenderCtrl"
                if self.in_trigger
                    && self.trig.is_player("TriggeredDefendingPlayer")
                    && (property != "DefenderCtrl" || self.trig.it_is_this) =>
            {
                ControlledByDefender
            }
            name if self.in_trigger
                && name
                    .strip_prefix("ControlledBy ")
                    .is_some_and(|p| self.trig.is_player(p)) =>
            {
                ControlledByTriggeringPlayer
            }
            "blockingTriggeredAttacker"
                if self.in_trigger
                    && self.trig.it.contains(&"TriggeredAttacker")
                    && self.trig.is_player("TriggeredDefendingPlayer") =>
            {
                BlockingTriggeredAttacker
            }
            "CrewedThisTurn" if self.in_trigger && self.permanent() && plain == "Creature" => {
                CrewedSource
            }
            "SaddledThisTurn" if self.in_trigger && self.permanent() && plain == "Creature" => {
                SaddledSource
            }
            "blockingSource" => BlockingSource,
            "blockedBySource" => BlockedBySource,
            "blockedBySourceLKI" if self.permanent() => BlockedBySourceLki,
            "attackingYou" => AttackingYou,
            "attackingYouOrYourPW" => AttackingYouOrWalker,
            _ => return Some(None),
        };
        // The final qualifier is part of one alternative. Never let
        // it spill across a comma, e.g. onto every other creature.
        if plain.contains(',')
            || plain.split(['+', '.']).any(|p| p.trim().is_empty())
            || (!plain.contains('.') && text.as_bytes()[plain.len()] == b'+')
        {
            self.block("filter:combat qualifier syntax");
            return None;
        }
        let Alt::Sel(mut s) = self.alt(plain)? else {
            self.block("filter:combat Self");
            return None;
        };
        if !s.simple_branch()
            || s.controller != Who::Any
            || s.attacking.is_some()
            || s.blocking.is_some()
        {
            self.block("filter:combat qualifiers");
            return None;
        }
        if relation == ControlledByTriggeringPlayer && self.trig.player_is_you {
            self.took_player_for_you = true;
            s.controller = Who::You;
        } else {
            s.combat_relation = Some(relation);
        }
        Some(Some(s))
    }

    pub(super) fn alts(&mut self, text: &str) -> Option<Vec<Alt>> {
        text.split(',').map(|a| self.alt(a.trim())).collect()
    }

    /// A filter that must be a single selector. Alternatives that are just different card
    /// types ("Artifact,Enchantment") are one selector with several types.
    pub(super) fn selector(&mut self, text: &str) -> Option<Selector> {
        self.merged_selector(text, false)
    }

    /// D-1792, D-2518. A second creature type after a type head
    /// requires both subtypes, including on kindred noncreatures.
    pub(super) fn paired_subtypes(text: &str) -> Option<Selector> {
        let (a, b) = text.split_once('.')?;
        (card_model::is_creature_type(a) && card_model::is_creature_type(b)).then(|| Selector {
            subtypes: vec![a.to_string(), b.to_string()],
            require_all_subtypes: true,
            ..Selector::default()
        })
    }

    /// D-186. Only for callers comparing a complete filter against
    /// each permanent in one view. Other APIs inspect individual
    /// fields or supply facts such as ownership themselves.
    pub(super) fn permanent_selector(&mut self, text: &str) -> Option<Selector> {
        self.merged_selector(text, true)
    }

    // CR 303.4. Bind only to abilities printed on a player Aura.
    pub(super) fn enchanted_controller(&self, text: &str) -> Option<Selector> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !matches!(
                self.enchant,
                Some("Player" | "Opponent" | "Player.Opponent")
            )
        {
            return None;
        }
        let kind = match text {
            "Creature.EnchantedPlayerCtrl" => CardType::Creature,
            "Land.EnchantedPlayerCtrl" => CardType::Land,
            _ => return None,
        };
        Some(Selector {
            types: vec![kind],
            attachment: Some(card_model::AttachmentFilter::ControlledByEnchantedPlayer),
            ..Default::default()
        })
    }

    /// CR 605.1–2. These callers judge a permanent with its
    /// current abilities. Do not apply this test to cast history
    /// or filters that only compare printed characteristics.
    pub(super) fn mana_creature_filter(text: &str) -> Option<Selector> {
        let controller = match text {
            "Creature.YouCtrl+hasManaAbility" => Who::You,
            "Creature.hasManaAbility" => Who::Any,
            _ => return None,
        };
        Some(Selector {
            types: vec![CardType::Creature],
            controller,
            mana_test: Some(card_model::ManaTest::HasManaAbility),
            ..Selector::default()
        })
    }

    // D-2222. An alternative can lack "+Other" even when an explicit
    // common subject excludes the source from the entire union. Require
    // both texts and every named subtype to agree before repairing it.
    pub(super) fn other_creature_anthem(&self, rec: &Record, filters: &str) -> Option<Selector> {
        if self.in_effect || self.granting > 0 || self.in_delayed || !self.permanent() {
            return None;
        }
        let mut types = Vec::new();
        let mut other = 0;
        for f in filters.split(',') {
            let word = f.strip_prefix("Creature.")?.strip_suffix("+YouCtrl")?;
            let name = if let Some(t) = word.strip_suffix("+Other") {
                other += 1;
                t
            } else {
                word
            };
            if !card_model::is_creature_type(name) || types.contains(&name) {
                return None;
            }
            types.push(name);
        }
        if types.len() < 3 || other == 0 || other == types.len() {
            return None;
        }
        let (last, rest) = types.split_last()?;
        let names = format!("{}, or {last}", rest.join(", "));
        let words = format!(
            "Each other creature you control that's a {names} gets +1/+1 and has vigilance."
        );
        require_fields(
            rec,
            &[
                ("Mode", "Continuous"),
                ("Affected", filters),
                ("AddPower", "1"),
                ("AddToughness", "1"),
                ("AddKeyword", "Vigilance"),
            ],
        )?;
        if rec.get("Description") != Some(words.as_str())
            || !self
                .face
                .oracle
                .as_deref()?
                .split("\\n")
                .any(|line| line.trim() == words)
        {
            return None;
        }
        Some(Selector {
            types: vec![CardType::Creature],
            controller: Who::You,
            other: true,
            subtypes: types.into_iter().map(String::from).collect(),
            ..Default::default()
        })
    }

    /// CR 201.5. Include this exact source, whether or not it
    /// qualifies for the other branch. Bind only on the battlefield.
    pub(super) fn affected_permanents(&mut self, text: &str) -> Option<Selector> {
        if self.permanent()
            && !self.in_effect
            && let Some(rest) = text.strip_prefix("Card.Self,")
        {
            let group = self.selector(rest)?;
            if !group.simple_branch() {
                self.block("filter:complex source union");
                return None;
            }
            return Some(Selector {
                one_of: vec![
                    Selector {
                        only_source: true,
                        ..Selector::default()
                    },
                    group,
                ],
                ..Selector::default()
            });
        }
        self.permanent_selector(text)
    }

    fn merged_selector(&mut self, text: &str, union: bool) -> Option<Selector> {
        let alts = self.alts(text)?;
        let sels: Vec<Selector> = alts
            .into_iter()
            .map(|a| match a {
                Alt::Sel(s) => Some(s),
                Alt::This | Alt::ThisWith(_) => None,
            })
            .collect::<Option<_>>()
            .or_else(|| {
                self.block("filter:Self-in-selector");
                None
            })?;
        if let Some(s) = merge(&sels) {
            return Some(s);
        }
        if union && sels.len() > 1 && sels.iter().all(Selector::simple_branch) {
            // Share "you control" when every alternative says it.
            // Keep relative restrictions like "other" on their
            // own branch ("other Zombies and Skeletons").
            let mut one_of = sels;
            let common = one_of[0].controller;
            let controller = if one_of.iter().all(|s| s.controller == common) {
                for s in &mut one_of {
                    s.controller = Who::Any;
                }
                common
            } else {
                Who::Any
            };
            // The combat-role predicate already has this union.
            if let [a, b] = one_of.as_slice()
                && matches!(
                    (a.attacking, a.blocking, b.attacking, b.blocking),
                    (Some(true), None, None, Some(true)) | (None, Some(true), Some(true), None)
                )
                && (Selector {
                    attacking: b.attacking,
                    blocking: b.blocking,
                    ..a.clone()
                }) == *b
            {
                return Some(Selector {
                    attacking: Some(true),
                    blocking: Some(true),
                    controller,
                    ..a.clone()
                });
            }
            return Some(Selector {
                controller,
                one_of,
                ..Selector::default()
            });
        }
        self.block("filter:alternatives");
        None
    }

    /// CR 115.9b. This is a condition on a stack object's own
    /// targets, not additional targets of this instruction.
    pub(super) fn targeting_filter(
        &mut self,
        rd: &Rd<'a>,
        base: TargetFilter,
    ) -> Option<TargetFilter> {
        let Some(text) = rd.get("TargetValidTargeting") else {
            return Some(base);
        };
        if !matches!(
            base,
            TargetFilter::Spell
                | TargetFilter::SpellMatching(_)
                | TargetFilter::OnStack {
                    abilities: true,
                    single_target: false
                }
        ) {
            self.block("filter:TargetValidTargeting stack kind");
            return None;
        }
        let mut targets = Vec::new();
        for branch in text.split(',').map(str::trim) {
            targets.push(match branch {
                "You" | "Player" | "Opponent" => self.cast_target(branch)?,
                "Card.StrictlySelf"
                    if rd.rec.head().is_some_and(|(head, _)| head == "AB")
                        && self.permanent()
                        && !self.in_effect =>
                {
                    CastTarget::This
                }
                _ => {
                    let Some(filter) = branch
                        .strip_suffix(".inRealZoneBattlefield")
                        .or_else(|| branch.strip_suffix("+inRealZoneBattlefield"))
                    else {
                        self.block("filter:TargetValidTargeting zone");
                        return None;
                    };
                    let sel = self.selector(filter)?;
                    if !sel.simple_branch() || sel.other || filter.is_empty() {
                        self.block("filter:TargetValidTargeting permanent");
                        return None;
                    }
                    CastTarget::Permanent(Box::new(sel))
                }
            });
        }
        Some(TargetFilter::Targeting {
            base: Box::new(base),
            targets,
        })
    }

    // D-571. A target restriction, not a number fixed when the
    // card is cast. The target may have changed controllers later.
    pub(super) fn graveyard_limit(
        &mut self,
        rd: &Rd<'a>,
        base: TargetFilter,
    ) -> Option<TargetFilter> {
        let Some(property) = rd.get("TargetsWithControllerProperty") else {
            return Some(base);
        };
        if property != "cmcLECardsInGraveyard" {
            self.block("target:unsupported controller property");
            return None;
        }
        let mut selector = Selector {
            mana_value_test: Some(Box::new(
                card_model::ManaValueTest::AtMostControllerGraveyard,
            )),
            ..Selector::default()
        };
        match base {
            TargetFilter::Spell => Some(TargetFilter::SpellMatching(selector)),
            TargetFilter::Creature => {
                selector.types.push(CardType::Creature);
                Some(TargetFilter::Permanent(vec![selector]))
            }
            _ => {
                self.block("target:controller property filter");
                None
            }
        }
    }

    /// "Target spell", by type, color, mana value or how it was cast. A copy is
    /// on the stack but was not cast (CR 707.10). In particular, keep
    /// "!wasCast" distinct from "was cast from outside your hand".
    pub(super) fn spell_target(
        &mut self,
        text: &str,
        api: &str,
        allow_yours: bool,
    ) -> Option<TargetFilter> {
        // CR 405.3. The restriction concerns control of the spell
        // on the stack, independently of the card's owner.
        if api == "Counter" && matches!(text, "Card.YouDontCtrl" | "Card.OppCtrl") {
            return Some(TargetFilter::SpellMatching(Selector {
                controller: Who::Opponent,
                ..Selector::default()
            }));
        }
        if self.in_trigger
            && api == "Counter"
            && text == "Card.cmcLEX"
            && let Some(filter) = self.svar("X").and_then(|v| v.strip_prefix("Count$Valid "))
        {
            let s = self.selector(filter)?;
            if s.subtypes.len() != 1
                || s != (Selector {
                    controller: Who::You,
                    subtypes: s.subtypes.clone(),
                    ..Selector::default()
                })
            {
                self.block("Counter:unsupported mana value count");
                return None;
            }
            return Some(TargetFilter::SpellMatching(Selector {
                mana_value_test: Some(Box::new(
                    card_model::ManaValueTest::AtMostControlledSubtype(s.subtypes[0].clone()),
                )),
                ..Selector::default()
            }));
        }
        if let Some(property) = text.strip_prefix("Card.") {
            let (controller, property) = match property.strip_prefix("YouCtrl+") {
                Some(p) if allow_yours => (Who::You, p),
                _ => (Who::Any, property),
            };
            if let Some(test) = spell_cast_test(property)
                && test.by == Who::Any
            {
                return Some(TargetFilter::SpellMatching(Selector {
                    controller,
                    cast: Some(test),
                    ..Selector::default()
                }));
            }
        }
        let s = self.card_selector(text)?;
        let asked = Selector {
            types: s.types.clone(),
            not_types: s.not_types.clone(),
            subtypes: s.subtypes.clone(),
            not_subtypes: s.not_subtypes.clone(),
            colors: s.colors.clone(),
            color_count: s.color_count,
            not_colors: s.not_colors.clone(),
            mana_value_min: s.mana_value_min,
            mana_value_max: s.mana_value_max,
            mana_test: s.mana_test,
            controller: if allow_yours && s.controller == Who::You {
                Who::You
            } else {
                Who::Any
            },
            ..Selector::default()
        };
        if asked != s {
            self.block(format!("{api}:filter"));
            return None;
        }
        Some(TargetFilter::SpellMatching(s))
    }

    /// A filter for cards that aren't on the battlefield (in a graveyard, a hand…). There
    /// "Permanent" is not "anything": it is a *permanent card* — not an instant or sorcery
    /// (CR 110.4a).
    pub(super) fn card_selector(&mut self, text: &str) -> Option<Selector> {
        let mut s = owned(self.selector(text)?);
        if s.equal_pt || s.toughness_above_power || s.checks_total_pt() {
            self.block("filter:relative toughness outside battlefield");
            return None;
        }
        if s.above_base_power || s.looks_at_base_pt() {
            self.block("filter:base power outside battlefield");
            return None;
        }
        let heads: Vec<&str> = text
            .split(',')
            .map(|a| a.trim().split('.').next().unwrap_or(""))
            .collect();
        if heads.contains(&"Permanent") {
            if heads.iter().any(|h| *h != "Permanent") {
                self.block("filter:Permanent-card-alternatives");
                return None;
            }
            for t in [CardType::Instant, CardType::Sorcery] {
                if !s.not_types.contains(&t) {
                    s.not_types.push(t);
                }
            }
        }
        Some(s)
    }

    /// The filter of a creature that attacks, blocks or is blocked: only a creature does
    /// (CR 508.1a, 509.1a), so Forge's `Creature.Self` is this permanent (D-111).
    pub(super) fn combatant_filter(&mut self, text: &str) -> Option<ObjFilter> {
        let text: Vec<&str> = text
            .split(',')
            .map(|a| match a.trim() {
                "Creature.Self" => "Card.Self",
                a => a,
            })
            .collect();
        // CR 603.2c. One permanent per combatant event.
        // Test all branches together, including its attachments.
        self.obj_filter_parts(&text.join(","), true)
    }

    pub(super) fn obj_filter(&mut self, text: &str) -> Option<ObjFilter> {
        self.obj_filter_parts(text, false)
    }

    /// Keep distinct branches only where the event judges a permanent.
    /// Card-zone and token filters can need normalization of a single selector.
    pub(super) fn obj_filter_parts(&mut self, text: &str, allow_any: bool) -> Option<ObjFilter> {
        if self.in_effect {
            // In what an effect object carries, "Self" is that effect object (Forge's host
            // card), never the card that made it ("EffectSource" is): an ability of no
            // object about itself means nothing here.
            if text
                .split([',', '.', '+'])
                .any(|w| w == "Self" || w == "StrictlySelf")
            {
                self.block("filter:Self in an effect");
                return None;
            }
            match text.split_once('.') {
                Some(("Card" | "Creature" | "Permanent", "IsRemembered")) => {
                    return Some(ObjFilter::Remembered);
                }
                Some(("Card" | "Creature" | "Permanent", "EffectSource")) => {
                    return Some(ObjFilter::This);
                }
                _ => {}
            }
        }
        // "Enchanted creature", "equipped creature": what this is attached to. The type
        // word says nothing more where it is what the card attaches to anyway.
        if let Some((kind, "EquippedBy" | "EnchantedBy" | "AttachedBy")) = text.split_once('.') {
            let implied = match kind {
                "Card" | "Permanent" => true,
                "Creature" => {
                    self.equipment || matches!(self.enchant, Some("Creature" | "Creature.YouCtrl"))
                }
                _ => false,
            };
            if implied {
                return Some(ObjFilter::Host);
            }
        }
        let alts = self.alts(text)?;
        match alts.as_slice() {
            [Alt::This] => return Some(ObjFilter::This),
            [Alt::ThisWith(s)] => return Some(ObjFilter::ThisMatching(s.clone())),
            [Alt::Sel(s)] => return Some(ObjFilter::Matching(s.clone())),
            _ => {}
        }
        // D-131, CR 603.2c: one object's filter, so overlapping alternatives
        // must be tested as a union, never as separate triggers. When Self is
        // an unconditional alternative, Other cannot change the answer.
        let this = alts.iter().any(|a| matches!(a, Alt::This));
        let mut choices = Vec::new();
        for alt in alts {
            match alt {
                Alt::This => {}
                Alt::Sel(mut s) => {
                    if this {
                        s.other = false;
                    }
                    choices.push(s);
                }
                Alt::ThisWith(_) => {
                    self.block("filter:trigger-alternatives");
                    return None;
                }
            }
        }
        if choices.is_empty() {
            return Some(ObjFilter::This);
        }
        let Some(s) = merge(&choices) else {
            if allow_any && !this {
                return Some(ObjFilter::AnyOf(choices));
            }
            if allow_any && this && choices.iter().all(Selector::simple_branch) {
                return Some(ObjFilter::ThisOr(Selector {
                    one_of: choices,
                    ..Default::default()
                }));
            }
            self.block("filter:trigger-alternatives");
            return None;
        };
        Some(if this {
            ObjFilter::ThisOr(s)
        } else {
            ObjFilter::Matching(s)
        })
    }

    /// `ValidCards$` of an "all" effect. Forge's default when it is missing differs from
    /// effect to effect, so it must be there.
    pub(super) fn valid_cards(&mut self, rd: &Rd<'a>, api: &str) -> Option<Selector> {
        // D-1846. Partner is represented by commander-rule abilities.
        // Resolve this property only in a live battlefield selection.
        if api == "PumpAll"
            && let Some(valid) = rd.rec.get("ValidCards")
            && let Some(base) = valid
                .strip_suffix("+withPartner")
                .or_else(|| valid.strip_suffix(".withPartner"))
            && !base.contains(',')
        {
            rd.get("ValidCards");
            let mut sel = self.selector(base)?;
            sel.with_partner = true;
            return Some(sel);
        }
        // CR 508.4. A battle can have an opposing protector
        // without being either of the named destinations.
        if api == "PumpAll"
            && rd.rec.get("ValidCards")
                == Some("Creature.attacking Opponent,Creature.attacking Valid Planeswalker.OppCtrl")
        {
            rd.get("ValidCards");
            return Some(Selector {
                types: vec![CardType::Creature],
                combat_relation: Some(card_model::CombatRelation::AttackingOpponentOrWalker),
                ..Selector::default()
            });
        }
        // D-2110. AbilityUtils.filterListByType uses the attacker
        // as the filter's source. These properties inspect only the
        // candidate's type and the event's defending player.
        if api == "PumpAll"
            && self.in_trigger
            && self.trig.it.contains(&"TriggeredAttacker")
            && self.trig.is_player("TriggeredDefendingPlayer")
            && rd.rec.get("ValidCards")
                == Some("TriggeredAttacker.Creature+ControlledBy TriggeredDefendingPlayer")
        {
            rd.get("ValidCards");
            return self.battlefield_relation("Creature.ControlledBy TriggeredDefendingPlayer")?;
        }
        // D-1135. The triggering attacker can differ from the
        // ability's source, including for an attached Aura.
        if api == "PumpAll"
            && self.in_trigger
            && self.trig.it.contains(&"TriggeredAttacker")
            && self.trig.is_player("TriggeredDefendingPlayer")
            && rd.rec.get("ValidCards") == Some("Creature.!TriggeredAttacker+attacking Opponent")
        {
            rd.get("ValidCards");
            return Some(Selector {
                types: vec![CardType::Creature],
                combat_relation: Some(card_model::CombatRelation::OtherAttackingOpponent),
                ..Selector::default()
            });
        }
        if matches!(api, "DamageAll" | "PumpAll" | "TapAll" | "UntapAll")
            && let Some(f) = rd.get("ValidCards")
            && let Some(s) = self.battlefield_relation(f)?
        {
            return Some(s);
        }
        match rd.get("ValidCards") {
            Some(f)
                if matches!(
                    api,
                    "DamageAll" | "PumpAll" | "PutCounterAll" | "AnimateAll"
                ) =>
            {
                if api == "PumpAll" {
                    self.affected_permanents(f)
                } else {
                    self.permanent_selector(f)
                }
            }
            Some(f) => self.selector(f),
            None => {
                self.block(format!("{api}:no-ValidCards"));
                None
            }
        }
    }

    /// D-395. Both PumpAll and AnimateAll can first limit
    /// ValidCards to the permanents of a single player.
    pub(super) fn apply_to_all(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        affected: Selector,
        effects: Vec<ContinuousEffect>,
        until_end_of_turn: bool,
    ) -> Option<Effect> {
        if rd.rec.get("ValidTgts").is_none() {
            return Some(Effect::ApplyAll {
                affected,
                effects,
                until_end_of_turn,
            });
        }
        if rd.rec.get("TargetMin").unwrap_or("1") != "1"
            || rd.rec.get("TargetMax").unwrap_or("1") != "1"
            || !matches!(rd.rec.get("ValidCards"), Some("Creature" | "Land"))
        {
            self.block("targeted modifier:expected one player and a permanent type");
            return None;
        }
        let target = self.target(rd, chain, false)?;
        if !matches!(
            chain.targets[target as usize],
            TargetFilter::Player | TargetFilter::Opponent
        ) {
            self.block("targeted modifier:expected player target");
            return None;
        }
        Some(Effect::ApplyControlled {
            target,
            affected,
            effects,
            until_end_of_turn,
        })
    }

    fn other_cast_count(mut filter: Selector) -> Amount {
        filter.other = true;
        Amount::CastThisTurn {
            by: Who::You,
            spells: vec![filter],
            from_your_hand: false,
            card_types: false,
        }
    }

    pub(super) fn other_instant_sorcery_count() -> Amount {
        Self::other_cast_count(Selector {
            types: vec![CardType::Instant, CardType::Sorcery],
            ..Selector::default()
        })
    }

    /// D-2405. Forge may put the exclusion on only the branch for
    /// this spell's type. Require that branch to match the source.
    fn other_casts(&self, filter: &str) -> Option<Amount> {
        let on_spell = if self.in_trigger {
            self.trig.cast_this
        } else {
            self.in_spell
        };
        if !on_spell || self.permanent() || self.in_effect || self.in_delayed {
            return None;
        }
        match filter {
            "Instant.YouCtrl,Sorcery.YouCtrl+!CastSaSource"
                if self.face.types.iter().any(|t| t == "Sorcery") =>
            {
                Some(Self::other_instant_sorcery_count())
            }
            "Instant.YouCtrl+!CastSaSource,Sorcery.YouCtrl"
                if self.face.types.iter().any(|t| t == "Instant") =>
            {
                Some(Self::other_instant_sorcery_count())
            }
            "Card.!CastSaSource+Instant+YouCtrl,Card.!CastSaSource+Sorcery+YouCtrl" => {
                Some(Self::other_instant_sorcery_count())
            }
            "Card.YouCtrl+!CastSaSource" => Some(Self::other_cast_count(Selector::default())),
            _ => {
                let name = filter
                    .strip_prefix("Card.")?
                    .strip_suffix("+!CastSaSource+YouCtrl")?;
                Some(Self::other_cast_count(Selector {
                    colors: vec![color(name)?],
                    ..Selector::default()
                }))
            }
        }
    }

    /// Forge keeps a snapshot of each spell as it was cast. Restrict
    /// filters to the caster and characteristics of that snapshot.
    pub(super) fn cast_this_turn(&mut self, rest: &str) -> Option<Amount> {
        // CR 601.2i, 608.2h. Exclude this cast alone. A copy
        // placed on the stack has no corresponding cast to remove.
        if rest == "Card.YouCtrl+!CastSaSource$CardManaCost"
            && self.in_spell
            && !self.in_trigger
            && !self.in_effect
            && !self.permanent()
        {
            return Some(Amount::OtherSpellManaValue);
        }
        if rest.contains("!CastSaSource") {
            let count = self.other_casts(rest);
            if count.is_none() {
                self.block("expr:ThisTurnCast other spell");
            }
            return count;
        }
        let (valid, card_types) = match rest.split_once('$') {
            None => (rest, false),
            Some((valid, "CardTypes")) => (valid, true),
            _ => {
                self.block("expr:ThisTurnCast property");
                return None;
            }
        };
        // CR 601.2i, 608.2i. A spell cast from outside your
        // hand counts itself. A copy made on the stack adds no cast.
        if !card_types && let Some(origin) = Self::origin_filter(valid, "Card.YouCtrl+") {
            return Some(Amount::CastThisTurnFrom(origin));
        }
        let from_your_hand = valid == "Card.wasCastFromYourHandByYou";
        if valid.split(',').any(|a| {
            let mut props = a.trim().split(['.', '+']);
            matches!(props.next(), Some("" | "Permanent"))
                || props.clone().any(|p| p.trim().is_empty())
                || props
                    .filter(|p| matches!(p.trim(), "YouCtrl" | "OppCtrl" | "YouDontCtrl"))
                    .count()
                    > 1
        }) {
            self.block("expr:ThisTurnCast filter");
            return None;
        }
        let mut spells = if from_your_hand {
            Vec::new()
        } else {
            self.card_alts(valid, false)?
        };
        let by = if from_your_hand {
            Who::You
        } else {
            spells.first().map_or(Who::Any, |s| s.controller)
        };
        for s in &mut spells {
            if !crate::validation::targets::cast_history_filter(s, by) {
                self.block("expr:ThisTurnCast filter");
                return None;
            }
            s.controller = Who::Any;
        }
        Some(Amount::CastThisTurn {
            by,
            spells,
            from_your_hand,
            card_types,
        })
    }

    /// What `Count$ThisTurnEntered_<rest>` counts: `<to>[_from_<from>]_<filter>`.
    pub(super) fn entered_this_turn(&mut self, rest: &str, whole: &str) -> Option<Amount> {
        let zone = |z: &str| match z {
            "Battlefield" => Some(AffectZone::Battlefield),
            "Graveyard" => Some(AffectZone::Graveyard),
            "Hand" => Some(AffectZone::Hand),
            "Library" => Some(AffectZone::Library),
            "Exile" => Some(AffectZone::Exile),
            _ => None,
        };
        let parsed = rest.split_once('_').and_then(|(to, tail)| {
            let (from, filter) = match tail.strip_prefix("from_") {
                Some(t) => {
                    let (f, flt) = t.split_once('_')?;
                    (Some(zone(f)?), flt)
                }
                None => (None, tail),
            };
            Some((zone(to)?, from, filter))
        });
        let Some((to, from, filter)) = parsed else {
            // The stack (copies of spells are not recorded) and the command zone.
            self.block(format!("expr:{}", shape(whole)));
            return None;
        };
        if filter.contains('$') {
            self.block(format!("expr:{}", shape(whole)));
            return None;
        }
        let mut what = Vec::new();
        if filter.trim() != "Card" {
            for alt in filter.split(',') {
                let alt = alt.trim();
                match self.alt(alt)? {
                    Alt::Sel(mut s) => {
                        // A permanent card is neither an instant nor a sorcery (CR 110.4a):
                        // it matters where the object came from somewhere else.
                        if alt.split('.').next() == Some("Permanent")
                            && to != AffectZone::Battlefield
                            && from != Some(AffectZone::Battlefield)
                        {
                            s.not_types.extend([CardType::Instant, CardType::Sorcery]);
                        }
                        if s.entered.is_some() {
                            self.block("filter:ThisTurnEntered inside a count of what entered");
                            return None;
                        }
                        what.push(s);
                    }
                    Alt::This | Alt::ThisWith(_) => {
                        self.block("filter:Self-among-cards");
                        return None;
                    }
                }
            }
        }
        Some(Amount::EnteredThisTurn {
            to,
            from,
            what: merge_bare(what),
        })
    }

    /// Predicates whose right-hand side is a named quantity. Numeric
    /// bounds stay in the ordinary selector.
    pub(super) fn stat_term(
        term: &str,
    ) -> Option<(card_model::CreatureStat, card_model::StatRelation, &str)> {
        use card_model::{CreatureStat, StatRelation};
        let (stat, rest) = if let Some(rest) = term.strip_prefix("power") {
            (CreatureStat::Power, rest)
        } else {
            (CreatureStat::Toughness, term.strip_prefix("toughness")?)
        };
        [
            ("LE", StatRelation::AtMost),
            ("LT", StatRelation::LessThan),
            ("GT", StatRelation::GreaterThan),
        ]
        .into_iter()
        .find_map(|(op, rel)| rest.strip_prefix(op).map(|name| (stat, rel, name)))
        .filter(|(_, _, name)| name.parse::<i32>().is_err())
    }

    /// D-1018. A single creature alternative may compare its current
    /// power or toughness to a count. Keep all other predicates, such as
    /// OppCtrl, in the ordinary permanent filter. Numeric bounds use the
    /// existing selector with no separate comparison.
    pub(super) fn battlefield_move_filter(
        &mut self,
        text: &str,
    ) -> Option<(Vec<Selector>, Option<Box<card_model::StatComparison>>)> {
        use card_model::StatComparison;
        if text == "Creature.CrewedThisTurn" {
            return Some((vec![self.battlefield_relation(text)??], None));
        }
        if let Some(props) = text
            .strip_prefix("Creature.")
            .filter(|_| !text.contains(','))
        {
            let mut terms: Vec<_> = props.split('+').collect();
            for (index, term) in terms.iter().enumerate() {
                let Some((stat, relation, name)) = Self::stat_term(term)
                    .filter(|(_, _, name)| self.face.svars.contains_key(*name))
                else {
                    continue;
                };
                let count = self.expr(name)?;
                if !matches!(
                    count,
                    Amount::Count(_) | Amount::CardsIn { .. } | Amount::HandSize
                ) {
                    self.block("ChangeZoneAll:stat comparison needs an independent count");
                    return None;
                }
                terms.remove(index);
                let base = if terms.is_empty() {
                    "Creature".to_owned()
                } else {
                    format!("Creature.{}", terms.join("+"))
                };
                let cards = self.card_alts(&base, false)?;
                return Some((
                    cards,
                    Some(Box::new(StatComparison {
                        stat,
                        relation,
                        count,
                    })),
                ));
            }
        }
        self.resolving_filter(|tx| tx.card_alts(text, false))
            .map(|cards| (cards, None))
    }

    /// The alternatives of a filter as selectors (a card qualifies if it matches any).
    /// `Card` alone is "anything": no selectors. Off the battlefield `Permanent` is a
    /// permanent card (CR 110.4a).
    pub(super) fn card_alts(&mut self, text: &str, off_battlefield: bool) -> Option<Vec<Selector>> {
        if text.trim() == "Card" {
            return Some(Vec::new());
        }
        let mut out = Vec::new();
        for alt in text.split(',') {
            let alt = alt.trim();
            match self.alt(alt)? {
                Alt::Sel(mut s) => {
                    if off_battlefield {
                        if s.equal_pt || s.toughness_above_power || s.checks_total_pt() {
                            self.block("filter:relative toughness outside battlefield");
                            return None;
                        }
                        if s.above_base_power || s.looks_at_base_pt() {
                            self.block("filter:base power outside battlefield");
                            return None;
                        }
                        s = owned(s);
                    }
                    if off_battlefield && alt.split('.').next() == Some("Permanent") {
                        s.not_types.extend([CardType::Instant, CardType::Sorcery]);
                    }
                    out.push(s);
                }
                Alt::This | Alt::ThisWith(_) => {
                    self.block("filter:Self-among-cards");
                    return None;
                }
            }
        }
        Some(out)
    }
}

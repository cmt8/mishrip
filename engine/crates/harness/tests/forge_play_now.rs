//! Casting or playing cards as an effect resolves (D-103, Forge's `Play`): CR 608.2g, 118.9,
//! 107.3b, 305.2a–305.3. Invented cards in Forge's format. Rules text:
//! docs/rules-notes/d103-play-permission.md.

use engine_core::client::{EventView, Seat};
use engine_core::events::Event;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, cost: &str, types: &str, body: &str, oracle: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:{oracle}")
}

/// "Draw a card. You may cast a spell with mana value 2 or less from your hand without
/// paying its mana cost." (an instant, so it can be cast in another player's turn)
fn expertise() -> String {
    card(
        "Test Expertise",
        "1 U",
        "Instant",
        "A:SP$ Draw | NumCards$ 1 | SubAbility$ DBPlay | SpellDescription$ Text.\n\
         SVar:DBPlay:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True",
        "Draw a card. You may cast a spell with mana value 2 or less from your hand without paying its mana cost.",
    )
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(cards, &[]), 67);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc
}

fn options_named(s: &Script) -> Vec<String> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Card { card } => Some(s.name(*card)),
            _ => None,
        })
        .collect()
}

fn pick_card(s: &mut Script, id: ObjectId) {
    s.pick("the card", |_, o| *o == OptionDesc::Card { card: id });
}

// CR 608.2g (2026-11-06): "If an effect specifically instructs or allows a player to cast a
// spell during resolution, they do so by following the steps in rules 601.2a–i, except no
// player receives priority after it's cast" — whatever its timing (a sorcery, in another
// player's turn); CR 118.9, 118.9d: without paying its mana cost is an alternative cost,
// additional costs are still paid; CR 107.3b: X is 0. Only the spells the effect names are
// offered (mana value 2 or less), and the opponent learns nothing of the hand but the cast.
#[test]
fn cr_608_2g_cast_from_hand_without_paying() {
    let sorcery = card(
        "Test Blood Price",
        "B",
        "Sorcery",
        "A:SP$ Draw | Cost$ B PayLife<2> | NumCards$ 2 | SpellDescription$ Text.",
        "As an additional cost to cast this spell, pay 2 life.\\nDraw two cards.",
    );
    let xbolt = card(
        "Test X Bolt",
        "X R",
        "Sorcery",
        "A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid",
        "Test X Bolt deals X damage to any target.",
    );
    let big = card(
        "Test Big Spell",
        "3 U U",
        "Sorcery",
        "A:SP$ Draw | NumCards$ 3 | SpellDescription$ Text.",
        "Draw three cards.",
    );
    let mut sc = scenario(&[&expertise(), &sorcery, &xbolt, &big]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Island", "Island", "Swamp", "Swamp"],
    );
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Expertise",
            "Test Blood Price",
            "Test X Bolt",
            "Test Big Spell",
        ],
    );
    // P1's turn: P0 casts the instant when P1 passes.
    sc.turn(P1, Step::PrecombatMain);
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    s.pass();
    assert_eq!(s.who(), P0);
    s.cast("Test Expertise").pay().pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::PlayNow {
            object: s.st.stack.last().unwrap().id,
            free: true
        }
    );
    assert!(matches!(
        s.decision().prim,
        Primitive::PickN { min: 0, max: 1 }
    ));
    let mut names = options_named(&s);
    names.sort();
    assert_eq!(
        names,
        ["Test Blood Price", "Test X Bolt"],
        "mana value 2 or less"
    );
    let price = s.find(P0, Zone::Hand, "Test Blood Price").unwrap();
    pick_card(&mut s, price);
    // The sorcery is on the stack (above the resolving instant until it finishes), its
    // additional cost paid, no mana.
    assert_eq!(s.st.player(P0).life, 38, "2 life paid");
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&l| s.name(l) == "Swamp")
            .all(|&l| !s.st.object(l).tapped),
        "no mana paid for it"
    );
    assert!(
        s.st.stack
            .iter()
            .any(|o| s.name(o.id) == "Test Blood Price")
    );
    // No priority until the instant has finished: the next decision is a priority pass
    // with the instant gone and the sorcery on top.
    while s.kind() != ChoiceKind::Priority {
        s.respond(Response::Pick(vec![0]));
    }
    assert!(s.st.stack.iter().all(|o| s.name(o.id) != "Test Expertise"));
    assert_eq!(s.name(s.st.stack.last().unwrap().id), "Test Blood Price");
    // The opponent and a spectator: told the spell is cast as the instant resolves, without
    // paying its mana cost (just before its `SpellCast`, which names no alternative cost of
    // the card), and nothing else of the hand.
    // (The instant is the first spell cast.)
    let resolving = s
        .events
        .iter()
        .find_map(|e| match e {
            Event::SpellCast { spell, .. } => Some(*spell),
            _ => None,
        })
        .unwrap();
    for seat in [Seat::Player(P1), Seat::Spectator] {
        let seen = EventView::new(&st0, seat).redact(&s.events);
        let at = seen
            .iter()
            .position(|e| {
                matches!(e, Event::CastWhileResolving { by, free: true, .. } if *by == resolving)
            })
            .unwrap_or_else(|| panic!("{seat:?} is told of the free cast"));
        let Event::CastWhileResolving { spell, .. } = seen[at] else {
            unreachable!()
        };
        assert!(
            matches!(seen[at + 1], Event::SpellCast { spell: s2, alt: None, .. } if s2 == spell),
            "{seat:?}: {:?}",
            &seen[at..]
        );
        assert!(
            seen.iter().any(|e| matches!(
                e,
                Event::Identified { object, .. } if *object == spell
            )),
            "{seat:?} sees the spell"
        );
        // The cards left in the hand stay hidden.
        let hand: Vec<ObjectId> = s.st.zones.list(Zone::Hand, P0).clone();
        assert!(
            !seen.iter().any(|e| matches!(
                e,
                Event::Identified { object, .. } if hand.contains(object)
            )),
            "{seat:?} learns nothing of the hand"
        );
    }
    // A spell cast at a time it has priority is not one of these.
    assert_eq!(
        s.events
            .iter()
            .filter(|e| matches!(e, Event::CastWhileResolving { .. }))
            .count(),
        1
    );
    let theirs = player_view(&s.st, P1);
    assert!(theirs.hand.is_empty());
    // X is 0: the X spell deals no damage.
    let mut sc = scenario(&[&expertise(), &xbolt]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Island", "Island", "Mountain", "Mountain"],
    );
    sc.cards(P0, Zone::Hand, &["Test Expertise", "Test X Bolt"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Expertise").pay().pass_all();
    let bolt = s.find(P0, Zone::Hand, "Test X Bolt").unwrap();
    pick_card(&mut s, bolt);
    s.target_player(P1);
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e, Event::XChosen { x: 0, .. }))
            || s.st.stack.last().is_some_and(|o| o.x == 0)
    );
    s.pass_all();
    assert_eq!(s.st.player(P1).life, 40, "X was 0");
}

// CR 608.2g with "may": declined, the cards stay where the effect put them. "Any number":
// each in turn. Spells only (`ValidSA$ Spell`): a land among them isn't played.
#[test]
fn cr_608_2g_any_number_or_none_of_those_cards() {
    let storm = card(
        "Test Storm Caller",
        "4 R",
        "Sorcery",
        "A:SP$ Dig | DigNum$ 2 | ChangeNum$ All | Defined$ You | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ DBPlay | SpellDescription$ Text.\n\
         SVar:DBPlay:DB$ Play | Valid$ Card.IsRemembered | ValidSA$ Spell | ValidZone$ Exile | Controller$ You | WithoutManaCost$ True | Optional$ True | Amount$ All | SubAbility$ DBCleanup\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True",
        "Exile the top two cards of your library, then you may cast any number of spells from among those cards without paying their mana costs.",
    );
    let study = card(
        "Test Spark Study",
        "1 R",
        "Sorcery",
        "A:SP$ Draw | NumCards$ 1 | SpellDescription$ Draw a card.",
        "Draw a card.",
    );
    for take in [false, true] {
        let mut sc = scenario(&[&storm, &study]);
        sc.card(P0, Zone::Library, "Test Spark Study");
        sc.card(P0, Zone::Library, "Test Spark Study");
        sc.cards(P0, Zone::Battlefield, &["Mountain"; 5]);
        sc.card(P0, Zone::Hand, "Test Storm Caller");
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        s.cast("Test Storm Caller").pay().pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(options_named(&s), ["Test Spark Study", "Test Spark Study"]);
        if !take {
            s.respond(Response::Pick(vec![]));
            assert_eq!(
                s.st.zones
                    .exile
                    .iter()
                    .filter(|&&c| s.name(c) == "Test Spark Study")
                    .count(),
                2,
                "declined: they stay in exile"
            );
            continue;
        }
        let first = match s.options()[0] {
            OptionDesc::Card { card } => card,
            _ => unreachable!(),
        };
        pick_card(&mut s, first);
        // Asked again for the other one.
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
        assert_eq!(s.options().len(), 1);
        s.respond(Response::Pick(vec![0]));
        assert_eq!(
            s.st.stack
                .iter()
                .filter(|o| s.name(o.id) == "Test Spark Study")
                .count(),
            2
        );
    }
}

// CR 305.2a / 305.3: "play" — a land may be played this way only on the player's turn, if
// they have a land play left, and it is that land play.
#[test]
fn cr_305_3_a_land_played_as_an_effect_resolves() {
    let unearth = card(
        "Test Earth Call",
        "G",
        "Instant",
        "A:SP$ Dig | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ DBPlay | SpellDescription$ Text.\n\
         SVar:DBPlay:DB$ Play | Defined$ Remembered | Controller$ You | Optional$ True | SubAbility$ DBCleanup\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True",
        "Exile the top card of your library. You may play it this turn.",
    );
    let unearth = unearth.replace(
        "Exile the top card of your library. You may play it this turn.",
        "Exile the top card of your library. You may play that card now.",
    );
    // P0's turn, a land play left.
    let mut sc = scenario(&[&unearth]);
    sc.card(P0, Zone::Library, "Mountain");
    sc.cards(P0, Zone::Battlefield, &["Forest"]);
    sc.card(P0, Zone::Hand, "Test Earth Call");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Earth Call").pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(P0, Zone::Battlefield, "Mountain").is_some());
    assert_eq!(s.st.player(P0).lands_played_this_turn, 1, "the land play");
    // P1's turn: not offered.
    let mut sc = scenario(&[&unearth]);
    sc.card(P0, Zone::Library, "Mountain");
    sc.cards(P0, Zone::Battlefield, &["Forest"]);
    sc.card(P0, Zone::Hand, "Test Earth Call");
    sc.turn(P1, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.pass();
    s.cast("Test Earth Call").pay().pass_all();
    assert_ne!(
        s.kind(),
        ChoiceKind::PlayNow {
            object: ObjectId(0),
            free: false
        }
    );
    assert!(!matches!(s.kind(), ChoiceKind::PlayNow { .. }));
    assert!(s.find(P0, Zone::Exile, "Mountain").is_some());
    // A spell cast this way, paying its mana cost: every seat is told it is cast as the
    // instant resolves, and that the mana cost is paid (`free: false`, no alternative cost).
    let growth = card(
        "Test Small Growth",
        "G",
        "Sorcery",
        "A:SP$ Draw | NumCards$ 1 | SpellDescription$ Draw a card.",
        "Draw a card.",
    );
    let mut sc = scenario(&[&unearth, &growth]);
    sc.card(P0, Zone::Library, "Test Small Growth");
    sc.cards(P0, Zone::Battlefield, &["Forest", "Forest"]);
    sc.card(P0, Zone::Hand, "Test Earth Call");
    sc.turn(P0, Step::PrecombatMain);
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    s.cast("Test Earth Call").pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    s.respond(Response::Pick(vec![0]));
    s.pay();
    let growth =
        s.st.stack
            .iter()
            .find(|o| s.name(o.id) == "Test Small Growth")
            .expect("cast")
            .id;
    for seat in [Seat::Player(P0), Seat::Player(P1), Seat::Spectator] {
        let seen = EventView::new(&st0, seat).redact(&s.events);
        let at = seen
            .iter()
            .position(|e| {
                matches!(e, Event::CastWhileResolving { spell, free: false, .. } if *spell == growth)
            })
            .unwrap_or_else(|| panic!("{seat:?}"));
        assert!(matches!(
            seen[at + 1],
            Event::SpellCast { spell, alt: None, .. } if spell == growth
        ));
    }
}

// Invariant 15: what stays blocked, by name.
#[test]
fn play_shapes_left_blocked() {
    let blocked = |body: &str, what: &str| {
        let c = card("Test Odd Play", "U", "Sorcery", body, "Text.");
        let b = forge_test_blockers(&c);
        assert!(b.iter().any(|x| x.contains(what)), "{what}: {b:?}");
    };
    blocked(
        "A:SP$ Play | Defined$ ExiledWith | Controller$ You | WithoutManaCost$ True | SpellDescription$ Text.",
        "param:Play.which",
    );
    blocked(
        "A:SP$ Play | Valid$ Card.YouOwn | ValidZone$ Hand | Controller$ Opponent | SpellDescription$ Text.",
        "param:Play.Controller other than you",
    );
    blocked(
        "A:SP$ Play | Valid$ Card.YouOwn | ValidZone$ Hand | WithoutManaCost$ True | ReplaceGraveyard$ Exile | SpellDescription$ Text.",
        "ReplaceGraveyard",
    );
}

// D-153, CR 608.2g. A finite "up to" instruction names its limit in
// generated text and stops offering spells after that many are cast.
#[test]
fn up_to_two_of_the_exiled_cards() {
    let spell = card(
        "Test Measured Storm",
        "0",
        "Sorcery",
        "A:SP$ Dig | DigNum$ 3 | ChangeNum$ All | Defined$ You | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ DBPlay | SpellDescription$ Text.\n\
         SVar:DBPlay:DB$ Play | Valid$ Card.IsRemembered | ValidSA$ Spell | ValidZone$ Exile | WithoutManaCost$ True | Optional$ True | Amount$ 2 | SubAbility$ DBCleanup\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True",
        "Exile three cards. You may cast up to two of those cards without paying their mana costs.",
    );
    let mut sc = scenario(&[&spell]);
    sc.cards(P0, Zone::Library, &["Test Measured Storm"; 3]);
    let id = sc.card(P0, Zone::Hand, "Test Measured Storm");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    assert!(
        card_model::describe::rules_text(s.st.card_def(id))
            .join(" ")
            .contains("cast up to two of those cards")
    );
    s.cast("Test Measured Storm").pay().pass_all();
    for options in [3, 2] {
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
        assert_eq!(s.options().len(), options);
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.zones.exile.len(), 1);
}

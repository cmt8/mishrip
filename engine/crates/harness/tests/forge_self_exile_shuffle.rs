//! D-2426. The resolving spell has already left the stack when players shuffle.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library, Stack},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WHEEL: &str = "Name:Test Hollow Tide\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChangeZoneAll | ChangeType$ Card | Origin$ Hand,Graveyard | Destination$ Library | Shuffle$ True | UseAllOriginZones$ True | SubAbility$ Refill | SpellDescription$ Text.\n\
SVar:Refill:DB$ Draw | NumCards$ 2 | Defined$ Player | SubAbility$ Leave\n\
SVar:Leave:DB$ ChangeZone | Origin$ Stack | Destination$ Exile | SubAbility$ Ready\n\
SVar:Ready:DB$ Untap | UntapUpTo$ True | UntapType$ Land | Amount$ 1\n\
Oracle:Exile Test Hollow Tide. Each player shuffles their hand and graveyard into their library, then draws two cards. You untap up to one land.";
const ECHO: &str = "Name:Test Hollow Echo\nManaCost:0\nTypes:Instant\n\
A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Hollow Stop\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn game(wheel: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[wheel, ECHO, STOP], &[]),
        2426,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(B, Step::PrecombatMain);
    sc.card(B, Hand, "Test Hollow Tide");
    sc.card(A, Hand, "Mountain");
    sc.card(C, Graveyard, "Island");
    sc
}

// CR 608.2c,m, 121.2c. Resolve from exile and pause for untap choices
// after all shuffles and draws. B has neither a hand nor a graveyard.
#[test]
fn exile_precedes_every_move_and_the_spell_continues_after_reload() {
    let mut sc = game(WHEEL);
    let own = sc.card(B, Battlefield, "Swamp");
    let other = sc.card(C, Battlefield, "Forest");
    let creature = sc.card(A, Battlefield, "Test Golem");
    for id in [own, other, creature] {
        sc.tapped(id);
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Hollow Tide");
    let spell = s.st.stack[0].id;
    s.pass_all();
    let pos = |test: fn(&Event) -> bool| s.events.iter().position(test).unwrap();
    let exile = pos(|e| {
        matches!(
            e,
            Event::ZoneChange {
                from: Stack,
                to: Exile,
                ..
            }
        )
    });
    let shuffle = pos(|e| matches!(e, Event::Shuffled { .. }));
    for zone in [Hand, Graveyard] {
        let mv = s
            .events
            .iter()
            .position(|e| matches!(e,Event::ZoneChange{from,to:Library,..} if *from==zone))
            .unwrap();
        assert!(exile < mv && mv < shuffle);
    }
    let mut shuffled = Vec::new();
    let mut drawn = Vec::new();
    for event in &s.events {
        match event {
            Event::Shuffled { player } => {
                assert!(drawn.is_empty());
                shuffled.push(*player);
            }
            Event::Drew { player, .. } => drawn.push(*player),
            _ => {}
        }
    }
    assert_eq!(shuffled, [B, C, A]);
    assert_eq!(drawn, [B, B, C, C, A, A]);
    assert!(s.find(B, Exile, "Test Hollow Tide").is_some());
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Untap);
    assert_eq!(s.who(), B);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options().len(), 2);
    for card in [own, other] {
        assert!(s.options().contains(&OptionDesc::Card { card }));
    }
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut loaded] {
        game.pick("other player's land", |_, o| {
            *o == OptionDesc::Card { card: other }
        });
        assert!(game.st.object(own).tapped);
        assert!(!game.st.object(other).tapped);
        assert!(game.st.object(creature).tapped);
        assert!(game.find(B, Graveyard, "Test Hollow Tide").is_none());
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    assert_eq!(
        s.count(|e| matches!(e,Event::Resolved{spell:id} if *id==spell)),
        1
    );
}

// CR 707.10, 704.5e. The copy exiles itself and disappears, while
// the original remains to resolve and can decline the final untap.
#[test]
fn copies_leave_the_original_alone() {
    let mut sc = game(WHEEL);
    sc.card(B, Hand, "Test Hollow Echo");
    let land = sc.card(B, Battlefield, "Forest");
    sc.tapped(land);
    let mut s = Script::new(sc.build());
    s.cast("Test Hollow Tide");
    let original = s.st.stack[0].id;
    s.cast("Test Hollow Echo")
        .target_object(original)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Untap);
    assert!(s.st.stack_object(original).is_some());
    s.respond(Response::Pick(vec![]));
    assert!(s.find(B, Exile, "Test Hollow Tide").is_none());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().respond(Response::Pick(vec![]));
    assert!(s.st.object(land).tapped);
    assert!(s.find(B, Exile, "Test Hollow Tide").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 6);
}

#[test]
fn a_countered_spell_neither_exiles_itself_nor_shuffles() {
    let mut sc = game(WHEEL);
    sc.card(B, Hand, "Test Hollow Stop");
    let mut s = Script::new(sc.build());
    s.cast("Test Hollow Tide")
        .cast("Test Hollow Stop")
        .target("Test Hollow Tide")
        .pass_all();
    assert!(s.find(B, Graveyard, "Test Hollow Tide").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
}

#[test]
fn lesser_draws_and_no_followup_use_the_same_order() {
    let small = WHEEL
        .replace("NumCards$ 2", "NumCards$ 1")
        .replace("two cards", "a card")
        .replace(" | SubAbility$ Ready", "")
        .replace(" You untap up to one land.", "")
        .lines()
        .filter(|s| !s.starts_with("SVar:Ready:"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut s = Script::new(game(&small).build());
    s.cast("Test Hollow Tide").pass_all();
    assert!(s.find(B, Exile, "Test Hollow Tide").is_some());
    assert_eq!(s.st.zones.hands[B.index()].len(), 1);
}

#[test]
fn mismatched_destination_timing_count_or_optional_tail_stay_blocked() {
    for bad in [
        WHEEL.replace("Exile Test Hollow Tide.", "Exile another spell."),
        WHEEL.replace("Destination$ Exile", "Destination$ Hand"),
        WHEEL.replace("NumCards$ 2", "NumCards$ 3"),
        WHEEL.replace("Amount$ 1", "Amount$ 2"),
        WHEEL.replace(
            "Origin$ Stack",
            "Origin$ Stack | ConditionPresent$ Creature",
        ),
        WHEEL.replace("UntapUpTo$ True", "UntapExactly$ True"),
        WHEEL.replace("Defined$ Player", "Defined$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

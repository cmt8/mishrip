//! D-2236. See docs/rules-notes/d2236-entry-emblem-exile.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    actions::move_object,
    mana::ManaType,
    testing::Scenario,
    turn::Step,
    zones::{LibraryPosition, Zone::*},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sunset Traveler";
const HOST:&str="Name:Test Sunset Traveler
ManaCost:0
Types:Planeswalker
Loyalty:6
K:ETBReplacement:Other:Create
SVar:Create:DB$ Effect | Name$ Emblem — Test Sunset Traveler | Image$ emblem_test | StaticAbilities$ Permission | Duration$ Permanent
SVar:Permission:Mode$ Continuous | MayPlayIgnoreType$ True | MayPlayIgnoreColor$ True | MayPlay$ True | Affected$ Card.ExiledWithEffectSource | AffectedZone$ Exile
A:AB$ Dig | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | Defined$ Player | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile
A:AB$ ChangeZone | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | ValidTgts$ Creature,Artifact | Origin$ Battlefield | Destination$ Exile
A:AB$ ChangeZoneAll | Cost$ SubCounter<6/LOYALTY> | Planeswalker$ True | Ultimate$ True | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card | SubAbility$ Reward
SVar:Reward:DB$ Mana | Produced$ R | Amount$ 2
Oracle:You get an emblem with \"You may spend mana as though it were mana of any color to cast those spells.\"";
const FOX: &str = "Name:Test Evening Fox\nManaCost:U\nTypes:Creature Fox\nPT:2/1\nOracle:";
const STONE: &str = "Name:Test Glass Stone\nManaCost:C\nTypes:Artifact\nOracle:";
const BREAK: &str = "Name:Test Twilight\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Planeswalker\nOracle:Text.";

fn scene() -> Scenario {
    assert_eq!(forge_test_blockers(HOST), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, FOX, STONE, BREAK, TAKE], &[]),
        2236,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Test Twilight"]);
    sc
}
#[test]
fn entry_gives_one_emblem() {
    let sc = scene();
    let mut s = Script::new(sc.build());
    let id = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("an emblem") && text.contains("mana of any color"),
        "{text}"
    );
    s.cast(NAME).pass_all();
    while matches!(s.kind(), ChoiceKind::ChooseReplacement) {
        s.respond(Response::Pick(vec![0]));
    }
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.count(|e| matches!(e, Event::EmblemCreated { player: A, .. })),
        1
    );
}

const TAKE: &str = "Name:Test Borrow Sun\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent\nOracle:Text.";

fn finish(s: &mut Script) {
    while s.kind() == ChoiceKind::ChooseReplacement {
        s.respond(Response::Pick(vec![0]));
    }
}
fn enter(sc: Scenario) -> (Script, ObjectId) {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    finish(&mut s);
    let host = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(s.st.object(host).counters_of(CounterKind::LOYALTY), 6);
    (s, host)
}
fn activate(s: &mut Script, host: ObjectId, delta: i32) {
    s.pick("loyalty", |game, o| {
        let OptionDesc::ActivateAbility { source, ability } = o else {
            return false;
        };
        let card_model::AbilityDef::Activated { cost, .. } = game.st.catalog.ability(*ability)
        else {
            return false;
        };
        host == *source
            && if delta > 0 {
                cost.add_counters == Some((CounterKind::LOYALTY, delta as u32))
            } else {
                cost.remove_counters == Some((CounterKind::LOYALTY, delta.unsigned_abs()))
            }
    });
}
#[test]
fn either_entry_order_restores_before_and_after_the_replacement() {
    let mut s = Script::new(scene().build());
    s.cast(NAME).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    for pick in 0..2 {
        let mut game = Script::new(load_json(&save_json(&s.st)).unwrap());
        game.respond(Response::Pick(vec![pick]));
        assert_eq!(game.kind(), ChoiceKind::Priority);
        let host = game.find(A, Battlefield, NAME).unwrap();
        let restored = load_json(&save_json(&game.st)).unwrap();
        assert_eq!(game.st.state_hash(), restored.state_hash());
        assert_eq!(game.st.object(host).counters_of(CounterKind::LOYALTY), 6);
        assert_eq!(game.count(|e| matches!(e, Event::EmblemCreated { .. })), 1);
    }
}
#[test]
fn play_a_land_and_pay_for_an_opponents_spell_after_the_source_leaves() {
    let mut sc = scene();
    sc.library(A, "Forest", 1);
    sc.library(B, "Test Evening Fox", 1);
    sc.card(A, Hand, "Forest");
    let unrelated = sc.card(B, Exile, "Test Evening Fox");
    let (mut s, host) = enter(sc);
    activate(&mut s, host, 1);
    s.cast("Test Twilight")
        .target_object(host)
        .pass_all()
        .pass_all();
    assert!(!s.st.objects.contains_key(&host));
    let forest = s.find(A, Exile, "Forest").unwrap();
    assert!(!engine_core::players::may_play_face(&s.st, A, unrelated, 0));
    assert!(!s.can_cast("Test Evening Fox"));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pick(
            "land from exile",
            |_, o| matches!(o,OptionDesc::PlayLand{card} if *card==forest),
        );
        assert!(!game.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
        game.cast("Test Evening Fox").pay().pass_all();
        assert!(game.find(B, Battlefield, "Test Evening Fox").is_some());
        assert_eq!(game.st.object(unrelated).zone, Exile);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn last_loyalty_leaves_before_resolution_graveyards_exile_then_mana_is_added() {
    let mut sc = scene();
    sc.card(A, Graveyard, "Forest");
    sc.cards(B, Graveyard, &["Test Evening Fox", "Test Glass Stone"]);
    let (mut s, host) = enter(sc);
    activate(&mut s, host, -6);
    assert!(s.find(A, Graveyard, NAME).is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        assert_eq!(game.st.zones.exile.len(), 4);
        assert_eq!(
            game.st.player(A).mana_pool.amounts[ManaType::Red.index()],
            2
        );
        assert!(game.can_cast(NAME));
        assert!(
            !game.can_cast("Test Glass Stone"),
            "colorless remains a distinct cost"
        );
        game.cast("Test Evening Fox").pay().pass_all();
        assert_eq!(
            game.st.player(A).mana_pool.amounts[ManaType::Red.index()],
            1
        );
        assert!(game.find(B, Battlefield, "Test Evening Fox").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn stolen_walker_exiles_for_original_emblem_owner_then_reentry_breaks_the_link() {
    let mut sc = scene();
    sc.card(B, Hand, "Test Borrow Sun");
    let fox = sc.card(B, Battlefield, "Test Evening Fox");
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    let (mut s, host) = enter(sc);
    s.pass()
        .cast("Test Borrow Sun")
        .target_object(host)
        .pass_all();
    for _ in 0..95 {
        if s.st.turn.active == B && s.st.turn.step == Step::PrecombatMain {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("{kind:?}"),
        };
    }
    assert_eq!(s.st.turn.active, B);
    activate(&mut s, host, -2);
    s.target_object(fox).pass_all();
    let old = s.find(B, Exile, "Test Evening Fox").unwrap();
    assert!(engine_core::players::may_play_face(&s.st, A, old, 0));
    assert!(!engine_core::players::may_play_face(&s.st, B, old, 0));
    let moved = move_object(&mut s.st, old, Graveyard, LibraryPosition::Top, None);
    let new = move_object(&mut s.st, moved, Exile, LibraryPosition::Top, None);
    assert!(!engine_core::players::may_play_face(&s.st, A, new, 0));
}
#[test]
fn same_named_host_without_a_matching_emblem_grants_nothing() {
    let mut sc = scene();
    let other = sc.card(A, Battlefield, NAME);
    sc.counters(other, CounterKind::LOYALTY, 6);
    let fox = sc.card(B, Battlefield, "Test Evening Fox");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    finish(&mut s);
    activate(&mut s, other, -2);
    s.target_object(fox).pass_all();
    let card = s.find(B, Exile, "Test Evening Fox").unwrap();
    assert!(!engine_core::players::may_play_face(&s.st, A, card, 0));
}
#[test]
fn empty_graveyards_still_add_mana() {
    let host = HOST.replace("Loyalty:6", "Loyalty:7");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&host], &[]),
        2237,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    finish(&mut s);
    let host = s.find(A, Battlefield, NAME).unwrap();
    activate(&mut s, host, -6);
    s.pass_all();
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.st.player(A).mana_pool.amounts[ManaType::Red.index()], 2);
}
#[test]
fn unsupported_emblem_rules_and_mismatched_exile_abilities_stay_blocked() {
    for (from, to) in [
        ("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        ("AffectedZone$ Exile", "AffectedZone$ Graveyard"),
        ("Card.ExiledWithEffectSource", "Card.IsRemembered"),
        ("MayPlay$ True", "MayPlay$ False"),
        ("mana of any color", "mana of any type"),
        ("ChangeType$ Card", "ChangeType$ Creature"),
        ("DestinationZone$ Exile", "DestinationZone$ Hand"),
        ("Destination$ Exile", "Destination$ Graveyard"),
    ] {
        assert!(
            !forge_test_blockers(&HOST.replace(from, to)).is_empty(),
            "{from} => {to}"
        );
    }
}

#[test]
fn a_modal_back_keeps_the_source_of_the_link_after_leaving() {
    let walker = format!(
        "Name:Test Daylight\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\n{HOST}"
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&walker, FOX], &[]),
        2238,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Daylight");
    sc.card(B, Graveyard, "Test Evening Fox");
    let mut s = Script::new(sc.build());
    s.cast_face(NAME).pass_all();
    finish(&mut s);
    let host = s.st.zones.battlefield[0];
    activate(&mut s, host, -6);
    s.pass_all();
    assert!(s.find(A, Exile, "Test Daylight").is_some());
    s.cast("Test Evening Fox").pay().pass_all();
    assert!(s.find(B, Battlefield, "Test Evening Fox").is_some());
}
#[test]
fn an_emblem_cannot_cover_a_separate_spending_clause() {
    let card = format!(
        "{HOST} You may spend mana as though it were mana of any color to cast those spells."
    );
    assert!(
        forge_test_blockers(&card)
            .iter()
            .any(|s| s.contains("spend mana as though"))
    );
}

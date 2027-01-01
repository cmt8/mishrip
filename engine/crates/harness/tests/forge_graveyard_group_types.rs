//! D-2268. A group remembers its graveyard members between the
//! event and resolution, even during the remainder of an unlock ability.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, rooms::Door,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HOST: &str = "Test Dust Eye";
const FOX: &str = "Test Dust Fox";
const OWL: &str = "Test Dust Owl";
const MILL: &str = "Test Dust Fall";
const WATCH:&str="Name:Test Dust Eye
ManaCost:0
Types:Enchantment
T:Mode$ ChangesZoneAll | ValidCards$ Card.YouOwn | Origin$ Library | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ Count | TriggerDescription$ Text about cards.
SVar:Count:DB$ LoseLife | Defined$ Player.Opponent | LifeAmount$ Types
SVar:Types:TriggerObjectsCards$CardTypes
Oracle:Whenever one or more cards are put into your graveyard from your library, each opponent loses life.";
const DOOR: &str = "Test Dust Eye // Test Dust Vault";
const RIGHT:&str="Name:Test Dust Vault
ManaCost:0
Types:Enchantment Room
T:Mode$ UnlockDoor | ValidPlayer$ You | ValidCard$ Card.Self | ThisDoor$ True | Execute$ Drop | TriggerDescription$ Text.
SVar:Drop:DB$ Mill | Defined$ You | NumCards$ 3 | SubAbility$ Retrieve
SVar:Retrieve:DB$ ChangeZone | ChangeType$ Creature.YouOwn | Mandatory$ True | Origin$ Graveyard | Destination$ Battlefield | Hidden$ True | ChangeNum$ 1
Oracle:Text.";
const PAIR: &str = "Name:Test Dust Fox\nManaCost:2\nTypes:Artifact Creature Fox\nPT:2/2\nOracle:";
const BIRD: &str = "Name:Test Dust Owl\nManaCost:2\nTypes:Snow Creature Bird\nPT:1/3\nOracle:";
const DROP: &str = "Name:Test Dust Fall\nManaCost:0\nTypes:Instant\nA:SP$ Mill | ValidTgts$ Player | NumCards$ 3 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Dust Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const LOSE: &str = "Name:Test Dust End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Dust Sky\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouOwn | AffectedZone$ Graveyard | AddType$ Enchantment | Description$ Text.\nOracle:Text.";
const REDIRECT: &str = "Name:Test Dust Veil\nManaCost:2\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.\nSVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const COPY: &str = "Name:Test Dust Lens\nManaCost:2\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target triggered ability.";

fn scene(room: bool, library: &[&str]) -> Scenario {
    let left = WATCH
        .replace("Types:Enchantment", "Types:Enchantment Room")
        .replace("Oracle:", "AlternateMode:Split\nOracle:");
    let split = format!("{left}\n\nALTERNATE\n\n{RIGHT}");
    let eye = if room { split.as_str() } else { WATCH };
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[eye, PAIR, BIRD, DROP, TAKE, LOSE, EXTRA, REDIRECT, COPY],
            &[],
        ),
        2268,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Library, library);
    for p in [B, C] {
        sc.library(p, "Forest", 8);
    }
    if room {
        sc.card(A, Hand, DOOR);
    } else {
        sc.card(A, Battlefield, HOST);
    }
    sc.cards(A, Hand, &[MILL, MILL, "Test Dust Lift", "Test Dust End"]);
    sc
}
fn order(s: &mut Script) {
    if s.kind() == ChoiceKind::OrderGraveyard {
        let n = s.options().len();
        s.respond(Response::Order((0..n).rev().collect()));
    }
}
fn mill(s: &mut Script, p: PlayerId) {
    s.cast(MILL).target_player(p).pass_all();
    order(s);
}
fn expect_loss(s: &Script, loss: i32) {
    assert_eq!(s.st.player(A).life, 40);
    for p in [B, C] {
        assert_eq!(s.st.player(p).life, 40 - loss);
    }
}

#[test]
fn cr_205_2_count_each_type_once_per_group_and_exclude_older_cards() {
    let mut sc = scene(false, &[FOX, OWL, "Island"]);
    sc.card(A, Graveyard, "Test Dust Sky");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, HOST).unwrap())).join(" ");
    assert!(text.contains("card types among those cards"), "{text}");
    mill(&mut s, B);
    assert!(s.st.stack.is_empty());
    mill(&mut s, A);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    expect_loss(&s, 3);
}
#[test]
fn cr_608_2h_use_live_types_then_the_last_types_of_a_departed_card_even_on_a_copy() {
    for depart in [false, true] {
        let mut sc = scene(false, &[FOX, "Island", "Island"]);
        let sky = sc.card(A, Battlefield, "Test Dust Sky");
        sc.card(A, Battlefield, "Test Dust Lens");
        let mut s = Script::new(sc.build());
        mill(&mut s, A);
        let trigger = s.st.stack[0].id;
        s.activate("Test Dust Lens")
            .target_object(trigger)
            .pass_all();
        if depart {
            let card = s.find(A, Graveyard, FOX).unwrap();
            s.cast("Test Dust Lift").target_object(card).pass_all();
        }
        s.cast("Test Dust End").target_object(sky).pass_all();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for s in [&mut s, &mut replay] {
            s.pass_all().pass_all();
            expect_loss(s, if depart { 8 } else { 6 });
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn cr_603_3_the_room_returns_a_creature_while_the_listener_is_still_pending() {
    let mut sc = scene(true, &[FOX, "Island", "Island"]);
    sc.card(A, Battlefield, "Test Dust Sky");
    let mut s = Script::new(sc.build());
    s.cast_face(HOST).pass_all();
    let room =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| chars(&s.st, id).name == HOST)
            .unwrap();
    s.pick(
        "unlock",
        |_, o| matches!(o,OptionDesc::UnlockDoor{object,door:Door::Right,..} if *object==room),
    )
    .pass_all();
    order(&mut s);
    if s.kind() == ChoiceKind::ChooseCards {
        s.respond(Response::Pick(vec![0]));
    }
    assert!(s.find(A, Battlefield, FOX).is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    expect_loss(&s, 4);
}
#[test]
fn cr_614_6_redirected_cards_never_join_a_graveyard_event() {
    let mut sc = scene(false, &[FOX, "Island", OWL]);
    sc.card(B, Battlefield, "Test Dust Veil");
    let mut s = Script::new(sc.build());
    mill(&mut s, A);
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Exile, FOX).is_some());
    expect_loss(&s, 0);
}
#[test]
fn reject_unbound_card_types_different_owners_and_non_grouped_events() {
    assert!(forge_test_blockers(WATCH).is_empty());
    for bad in [
        WATCH.replace("Card.YouOwn", "Card"),
        WATCH.replace("Origin$ Library", "Origin$ Hand"),
        WATCH
            .replace("ChangesZoneAll", "ChangesZone")
            .replace("ValidCards", "ValidCard"),
        WATCH.replace("Defined$ Player.Opponent", "Defined$ You"),
        WATCH.replace("Cards$CardTypes", "Cards$Colors"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_603_2c_groups_from_separate_instructions_never_share_members() {
    let sc = scene(false, &[FOX, OWL, "Island", "Forest", "Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    mill(&mut s, A);
    mill(&mut s, A);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    expect_loss(&s, 4);
}

#[test]
fn unrelated_graveyard_events_do_not_track_departures_or_write_an_extra_field() {
    let ordinary = WATCH.replace("TriggerObjectsCards$CardTypes", "TriggerCount$Amount");
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[&ordinary, PAIR, DROP, TAKE], &[]),
        2268,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Library, &[FOX, "Island", "Island"]);
    sc.card(A, Battlefield, HOST);
    sc.cards(A, Hand, &[MILL, "Test Dust Lift"]);
    let mut s = Script::new(sc.build());
    mill(&mut s, A);
    let card = s.find(A, Graveyard, FOX).unwrap();
    s.cast("Test Dust Lift").target_object(card).pass_all();
    let stack = &s.st.stack[0];
    assert!(stack.facts.departed_graveyard_types.is_none());
    assert!(stack.remembered.is_empty());
    assert_eq!(stack.facts.amount, 3);
    assert!(!save_json(&s.st).contains("departed_graveyard_types"));
    s.pass_all();
    expect_loss(&s, 3);
}

//! D-569. See docs/rules-notes/d569-play-linked.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, players, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Winter Archive";
const ARCHIVE: &str = "Name:Test Winter Archive\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ File | TriggerDescription$ Text.\n\
SVar:File:DB$ Dig | Defined$ You | DestinationZone$ Exile | DigNum$ 1 | ChangeNum$ All\n\
S:Mode$ Continuous | Affected$ Card.ExiledWithSource | AffectedZone$ Exile | MayPlay$ True | Condition$ PlayerTurn | CheckSVar$ Debt | Description$ Text.\n\
SVar:Debt:Count$LifeOppsLostThisTurn\nOracle:Text.";
const PIN: &str = "Name:Test Snow Pin\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DROP: &str = "Name:Test Scratch\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const HEART: &str = "Name:Test New Heart\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Cold Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, PIN, DROP, HEART, TAKE], &[]),
        569,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[NAME, "Test Snow Pin", "Test New Heart", "Test Scratch"],
    );
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::PlayLand{card}|OptionDesc::CastSpell{card}if *card==id))
}
#[test]
fn cr_611_3a_life_loss_unlocks_the_linked_land_but_does_not_grant_an_extra_play() {
    let mut sc = scene(ARCHIVE);
    sc.card(A, Library, "Island");
    let other = sc.card(A, Exile, "Forest");
    let hand = sc.card(A, Hand, "Swamp");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all().pass_all();
    let land = s.find(A, Exile, "Island").unwrap();
    let words = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        words.contains("exiled with") && words.contains("your turn"),
        "{words}"
    );
    assert!(!offered(&s, land) && offered(&s, hand));
    s.cast("Test Snow Pin")
        .target_player(B)
        .pay()
        .pass_all()
        .cast("Test New Heart")
        .target_player(B)
        .pay()
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        assert!(offered(g, land) && !offered(g, other));
        g.pick(
            "play linked card",
            |_, o| matches!(o,OptionDesc::PlayLand{card}if *card==land),
        );
        assert!(g.find(A, Battlefield, "Island").is_some());
        assert!(!offered(g, hand));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_607_2a_an_identical_permanent_does_not_supply_the_link() {
    let mut sc = scene(ARCHIVE);
    sc.card(A, Library, "Test Snow Pin");
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all().pass_all();
    let linked = s.find(A, Exile, "Test Snow Pin").unwrap();
    let source = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Snow Pin").target_player(B).pay().pass_all();
    assert!(offered(&s, linked));
    s.cast(NAME).pay().pass_all().pass_all();
    s.cast("Test Scratch")
        .target_object(source)
        .pay()
        .pass_all();
    assert!(!offered(&s, linked));
    assert!(offered(&s, s.find(A, Exile, "Forest").unwrap()));
}
#[test]
fn cr_109_5_permission_follows_the_current_controller() {
    let mut sc = scene(&ARCHIVE.replace(" | Condition$ PlayerTurn | CheckSVar$ Debt", ""));
    sc.card(A, Library, "Test Snow Pin");
    sc.card(B, Hand, "Test Cold Theft");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all().pass_all();
    let linked = s.find(A, Exile, "Test Snow Pin").unwrap();
    s.pass()
        .cast("Test Cold Theft")
        .target(NAME)
        .pay()
        .pass_all();
    assert!(!players::may_play_from(&s.st, A, linked));
    assert!(players::may_play_from(&s.st, B, linked));
    s.pass();
    assert!(offered(&s, linked));
    s.cast("Test Snow Pin").target_player(A).pay().pass_all();
    assert_eq!(s.st.player(A).life, 39);
    assert!(s.find(A, Graveyard, "Test Snow Pin").is_some());
}
#[test]
fn other_exiles_or_permissions_remain_blocked() {
    for bad in [
        ARCHIVE.replace("DestinationZone$ Exile", "DestinationZone$ Graveyard"),
        ARCHIVE.replace("ChangeNum$ All", "ChangeNum$ 1"),
        ARCHIVE.replace("MayPlay$ True", "MayPlay$ True | MayPlayWithFlash$ True"),
        ARCHIVE.replace("Defined$ You", "Defined$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

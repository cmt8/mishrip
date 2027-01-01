//! D-2119. See docs/rules-notes/d2119-excluded-origins.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response,
    replacement::{MoveCause, Proposed},
    testing::{Scenario, perform_batch},
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Green Almanac";
const WATCH:&str="Name:Test Green Almanac
ManaCost:2
Types:Artifact
T:Mode$ ChangesZone | ExcludedOrigins$ Hand | Destination$ Battlefield | ValidCard$ Land.YouCtrl | TriggerZones$ Battlefield | Execute$ Mend | TriggerDescription$ Text.
T:Mode$ ChangesZone | Origin$ Hand | Destination$ Battlefield | ValidCard$ Land.YouCtrl+YouDontOwn | TriggerZones$ Battlefield | Execute$ Mend | Secondary$ True | TriggerDescription$ Text.
T:Mode$ SpellCast | ValidCard$ Card.!wasCastFromYourHand | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Mend | Secondary$ True | TriggerDescription$ Text.
SVar:Mend:DB$ GainLife | LifeAmount$ 3
Oracle:Text.";
const MAP: &str = "Name:Test Green Map\nManaCost:2\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Land.YouOwn | AffectedZone$ Graveyard | MayPlay$ True | Description$ Text.\nOracle:Text.";
const PUT: &str = "Name:Test Fallow Shore\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TWO: &str = "Name:Test New Mires\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenAmount$ 2 | TokenScript$ test_mire | SpellDescription$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Warm Rain\nManaCost:0\nTypes:Instant\nK:Flashback:0\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MIRE: &str = "Name:Test Mire\nManaCost:no cost\nTypes:Land\nOracle:";

fn scene(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watch, MAP, PUT, TWO, SPELL], &[("test_mire", MIRE)]),
        2119,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, NAME);
    sc
}
#[test]
fn playing_or_putting_a_land_from_your_hand_and_casting_from_it_do_not_trigger() {
    let mut sc = scene(WATCH);
    let island = sc.card(A, Hand, "Island");
    let swamp = sc.card(A, Hand, "Swamp");
    sc.cards(A, Hand, &["Test Fallow Shore", "Test Warm Rain"]);
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("enters from anywhere other than your hand")
            && text.contains("cast a spell from anywhere other than your hand"),
        "{text}"
    );
    s.pick("play", |_, o| *o == OptionDesc::PlayLand { card: island });
    assert!(s.st.stack.is_empty());
    s.cast("Test Fallow Shore")
        .pass_all()
        .pick("put", |_, o| *o == OptionDesc::Card { card: swamp });
    assert!(s.st.stack.is_empty());
    s.cast("Test Warm Rain").pass_all();
    assert_eq!(s.st.player(A).life, 41);
    s.cast_with("Test Warm Rain").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 45);
}
#[test]
fn an_entry_from_the_graveyard_and_each_new_token_qualify() {
    let mut sc = scene(WATCH);
    let land = sc.card(A, Graveyard, "Island");
    sc.card(A, Battlefield, "Test Green Map");
    sc.card(A, Hand, "Test New Mires");
    sc.card(B, Hand, "Test New Mires");
    let mut s = Script::new(sc.build());
    s.pick("play", |_, o| *o == OptionDesc::PlayLand { card: land })
        .pass_all();
    assert_eq!(s.st.player(A).life, 43);
    s.pass().cast("Test New Mires").pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test New Mires").pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut resumed] {
        g.respond(Response::Order(vec![1, 0])).pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 49);
    }
    assert_eq!(s.st.state_hash(), resumed.st.state_hash());
}
#[test]
fn mixed_batch_checks_origin_owner_and_controller_separately() {
    for also in [false, true] {
        let script = if also {
            WATCH.replace("ExcludedOrigins$ Hand", "ExcludedOrigins$ Hand,Graveyard")
        } else {
            WATCH.into()
        };
        let mut sc = scene(&script);
        let mut batch = Vec::new();
        for (from, owner, recipient) in [
            (Hand, A, A),
            (Hand, B, A),
            (Hand, B, B),
            (Graveyard, B, A),
            (Exile, A, A),
            (Library, A, B),
        ] {
            let id = sc.card(owner, from, "Forest");
            let mut mv = Proposed::moving(id, Battlefield, MoveCause::Rule);
            let Proposed::Move { controller, .. } = &mut mv else {
                unreachable!()
            };
            *controller = Some(recipient);
            batch.push(mv);
        }
        let mut st = sc.build();
        perform_batch(&mut st, batch);
        assert_eq!(st.pending_triggers.len(), if also { 2 } else { 3 });
    }
}
#[test]
fn reject_ambiguous_zone_and_batch_conditions() {
    for script in [
        WATCH.replace("ExcludedOrigins$ Hand", "ExcludedOrigins$ Any"),
        WATCH.replace(
            "ExcludedOrigins$ Hand",
            "ExcludedOrigins$ Hand | Origin$ Graveyard",
        ),
        WATCH.replace("ExcludedOrigins$ Hand", "ExcludedOrigins$ Hand,Bogus"),
        WATCH.replace("Destination$ Battlefield", "Destination$ Graveyard"),
        WATCH.replace("ChangesZone | Excluded", "ChangesZoneAll | Excluded"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}

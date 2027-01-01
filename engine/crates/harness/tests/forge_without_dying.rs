//! D-598. See docs/rules-notes/d598-without-dying.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Mist Frog";
const FROG: &str = "Name:Test Mist Frog\nManaCost:2\nTypes:Creature Frog\nPT:2/3\n\
 T:Mode$ ChangesZoneAll | Origin$ Battlefield | Destination$ Ante,Command,Exile,Hand,Library | ValidCards$ Creature.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ Look | TriggerDescription$ Whenever one or more other creatures you control leave the battlefield without dying, draw a card.\n\
 SVar:Look:DB$ Draw | Defined$ You\n\
 Oracle:Whenever one or more other creatures you control leave the battlefield without dying, draw a card.";
const OWL: &str = "Test Mist Owl";
const BODY: &str = "Name:Test Mist Owl\nManaCost:1\nTypes:Creature Bird\nPT:2/2\nOracle:";
const BOUNCE: &str = "Name:Test Mist Storm\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZoneAll | ChangeType$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Mist Fall\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PHASE: &str = "Name:Test Mist Veil\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ASH: &str = "Name:Test Mist Ash\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.\n\
 SVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const TAKE: &str = "Name:Test Mist Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const EXIT: &str = "Name:Test Last Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene(frog: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[frog, BODY, BOUNCE, KILL, PHASE, ASH, TAKE, EXIT], &[]),
        598,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(B, Battlefield, OWL);
    sc.cards(
        A,
        Hand,
        &[
            "Test Mist Storm",
            "Test Mist Fall",
            "Test Mist Veil",
            "Test Mist Loan",
            "Test Last Spark",
        ],
    );
    sc
}
#[test]
fn a_batch_including_the_source_uses_predeparture_control_and_collects_other_creatures() {
    let single = FROG
        .replace("ChangesZoneAll", "ChangesZone")
        .replace("ValidCards", "ValidCard")
        .replace(
            "one or more other creatures you control leave",
            "another creature you control leaves",
        );
    let both = single
        .replace("Creature.Other+YouCtrl", "Card.Self,Creature.Other+YouCtrl")
        .replace("Whenever another", "Whenever Test Mist Frog or another");
    for (script, count) in [(FROG, 1), (&single, 2), (&both, 3)] {
        let mut sc = scene(script);
        sc.cards(A, Battlefield, &[OWL, OWL]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(text.contains("the battlefield without dying"), "{text}");
        s.cast("Test Mist Storm").pay().pass_all();
        if count > 1 {
            assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
            s.respond(Response::Order((0..count).collect()));
        }
        assert!(s.find(A, Hand, NAME).is_some());
        assert_eq!(s.st.stack.len(), count);
        let n = s.events.len();
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            for _ in 0..count {
                g.pass_all();
            }
            assert_eq!(g.st.player(A).drawn_this_turn, count as u32);
        }
        assert_eq!(&s.events[n..], loaded.events);
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn destruction_only_qualifies_when_the_graveyard_move_is_replaced() {
    for replace in [false, true] {
        let mut sc = scene(FROG);
        sc.card(A, Battlefield, OWL);
        if replace {
            sc.card(B, Battlefield, "Test Mist Ash");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Mist Fall")
            .pay()
            .pass_all()
            .keep_graveyard_order();
        assert_eq!(s.st.stack.len(), usize::from(replace));
        if replace {
            s.pass_all();
            assert_eq!(s.st.player(A).drawn_this_turn, 1);
        }
    }
}
#[test]
fn phase_out_self_and_other_players_creatures_are_excluded() {
    let mut sc = scene(FROG);
    let ours = sc.card(A, Battlefield, OWL);
    let mut s = Script::new(sc.build());
    s.cast("Test Mist Veil").target_object(ours).pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Mist Storm").pay().pass_all();
    assert!(s.st.stack.is_empty());
}
#[test]
fn a_borrowed_creature_leaving_with_its_owner_counts() {
    let mut sc = scene(FROG);
    sc.life(B, 2);
    let mut s = Script::new(sc.build());
    let theirs = s.find(B, Battlefield, OWL).unwrap();
    s.cast("Test Mist Loan").target_object(theirs).pass_all();
    s.cast("Test Last Spark").target_player(B).pass_all();
    assert!(!s.st.in_game(B));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
}
#[test]
fn incomplete_lists_and_missing_wording_stay_blocked() {
    for bad in [
        FROG.replace("Ante,Command", "Ante"),
        FROG.replace("Ante,Command", "Ante,Graveyard,Command"),
        FROG.replace("without dying", ""),
        FROG.replace("Creature.Other+YouCtrl", "Card.Other+YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

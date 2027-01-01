//! D-313. CR 104.2b, 121.2, 121.6, 614.5 and 616.1.
//! See docs/rules-notes/d313-draw-replacements.md.
use engine_core::events::Event;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ONE: &str = "Name:Test First Note\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TWO: &str = "Name:Test Echoing Note\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WIN: &str = "Name:Test Final Note\nManaCost:0\nTypes:Artifact\n\
    R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | IsPresent$ Card.YouOwn | PresentZone$ Library | PresentCompare$ EQ0 | ReplaceWith$ End | Description$ Text.\n\
    SVar:End:DB$ WinsGame | Defined$ You\nOracle:Text.";
const EXTRA: &str = "Name:Test Harmonics\nManaCost:0\nTypes:Enchantment\n\
    R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | NotFirstCardInDrawStep$ True | ReplaceWith$ Read | Description$ Text.\n\
    SVar:Read:DB$ Draw | NumCards$ 2 | Defined$ You\nOracle:Text.";
const TAKE: &str = "Name:Test Borrowed Note\nManaCost:0\nTypes:Creature Bird\nPT:3/2\n\
    R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ Opponent | NotFirstCardInDrawStep$ True | ReplaceWith$ Read | Description$ Text.\n\
    SVar:Read:DB$ Draw | NumCards$ 1 | Defined$ You\nOracle:Text.";
const EMPTY: &str = "Name:Test Silent Breath\nManaCost:0\nTypes:Enchantment\n\
    R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | Hellbent$ True | ReplaceWith$ Read | Description$ Text.\n\
    SVar:Read:DB$ Draw | NumCards$ 2\n\
    R:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | CheckSVar$ H | SVarCompare$ LE7 | ReplaceWith$ Heal | Description$ Text.\n\
    SVar:H:Count$YourLifeTotal\nSVar:Heal:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ P\n\
    SVar:P:ReplaceCount$LifeGained/Twice\nOracle:Text.";
const HEAL: &str = "Name:Test Deep Breath\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str =
    "Name:Test Cave Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nK:Dredge:1\nOracle:Text.";

fn scene(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ONE, TWO, WIN, EXTRA, TAKE, EMPTY, HEAL, RETURN], &[]),
        313,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", n);
    sc.library(B, "Forest", 12);
    sc
}
fn choose(s: &mut Script, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick(
        "apply draw replacement",
        |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==id),
    );
}

#[test]
fn an_empty_library_wins_immediately_even_on_the_second_draw() {
    for n in [0, 1, 2] {
        let mut sc = scene(n);
        sc.card(A, Battlefield, "Test Final Note");
        sc.card(A, Hand, "Test Echoing Note");
        let mut s = Script::new(sc.build());
        s.cast("Test Echoing Note").pay().pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, n as u32);
        if n < 2 {
            assert_eq!(s.st.result.as_ref().unwrap().winner, Some(A));
            assert_eq!(s.events.last(), Some(&Event::GameOver { winner: Some(A) }));
        } else {
            assert!(!s.st.is_over());
        }
    }
}

#[test]
fn the_first_card_of_your_draw_step_is_exempt_even_after_an_upkeep_draw() {
    let mut sc = scene(8);
    sc.turn(A, Step::Upkeep);
    sc.st.turn.turn_number = 3;
    sc.card(A, Battlefield, "Test Harmonics");
    sc.cards(A, Hand, &["Test First Note"; 2]);
    let mut s = Script::new(sc.build());
    s.cast("Test First Note").pay().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Draw);
    assert_eq!(s.st.player(A).drawn_this_turn, 3);
    s.cast("Test First Note").pay().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 5);
}

#[test]
fn two_doublers_apply_once_each_to_every_branch_of_a_draw() {
    let mut sc = scene(9);
    let first = sc.card(A, Battlefield, "Test Harmonics");
    sc.card(A, Battlefield, "Test Harmonics");
    sc.card(A, Hand, "Test Echoing Note");
    let mut s = Script::new(sc.build());
    s.cast("Test Echoing Note").pay().pass_all();
    for drawn in [0, 4] {
        assert_eq!(s.who(), A);
        assert_eq!(s.st.player(A).drawn_this_turn, drawn);
        choose(&mut s, first);
    }
    assert_eq!(s.st.player(A).drawn_this_turn, 8);
    assert_eq!(s.st.zones.libraries[0].len(), 1);
}

#[test]
fn the_drawing_player_can_redirect_before_or_after_doubling() {
    for double in [false, true] {
        let mut sc = scene(4);
        let extra = sc.card(A, Battlefield, "Test Harmonics");
        let take = sc.card(B, Battlefield, "Test Borrowed Note");
        sc.card(A, Hand, "Test First Note");
        let mut s = Script::new(sc.build());
        s.cast("Test First Note").pay().pass_all();
        assert_eq!(s.who(), A);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for play in [&mut s, &mut replay] {
            choose(play, if double { extra } else { take });
            assert_eq!(play.st.player(A).drawn_this_turn, 0);
            assert_eq!(
                play.st.player(B).drawn_this_turn,
                if double { 2 } else { 1 }
            );
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}

#[test]
fn returning_a_draw_to_the_original_player_cannot_loop() {
    let mut sc = scene(4);
    sc.card(A, Battlefield, "Test Borrowed Note");
    sc.card(B, Battlefield, "Test Borrowed Note");
    sc.card(A, Hand, "Test First Note");
    let mut s = Script::new(sc.build());
    s.cast("Test First Note").pay().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert_eq!(s.st.player(B).drawn_this_turn, 0);
}

#[test]
fn dredge_competes_with_a_mandatory_replacement_and_can_replace_each_extra_draw() {
    for double in [false, true] {
        let mut sc = scene(4);
        let extra = sc.card(A, Battlefield, "Test Harmonics");
        sc.card(A, Graveyard, "Test Cave Bird");
        sc.card(A, Hand, "Test First Note");
        let mut s = Script::new(sc.build());
        s.cast("Test First Note").pay().pass_all();
        assert!(!s.options().contains(&OptionDesc::Decline));
        if double {
            choose(&mut s, extra);
            assert!(s.options().contains(&OptionDesc::Decline));
        }
        s.pick("dredge", |_, o| matches!(o, OptionDesc::Dredge { .. }));
        assert!(s.find(A, Hand, "Test Cave Bird").is_some());
        assert_eq!(s.st.player(A).drawn_this_turn, u32::from(double));
        assert_eq!(s.st.zones.libraries[0].len(), if double { 2 } else { 3 });
    }
}

#[test]
fn empty_hand_and_life_threshold_are_rechecked_each_time() {
    let mut sc = scene(4);
    sc.card(A, Battlefield, "Test Silent Breath");
    sc.card(A, Hand, "Test Echoing Note");
    let mut s = Script::new(sc.build());
    s.cast("Test Echoing Note").pay().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 3);
    let mut sc = scene(4);
    sc.card(A, Battlefield, "Test Silent Breath");
    sc.life(A, 7);
    sc.cards(A, Hand, &["Test Deep Breath"; 2]);
    let mut s = Script::new(sc.build());
    for life in [11, 13] {
        s.cast("Test Deep Breath").pay().pass_all();
        assert_eq!(s.st.player(A).life, life);
    }
}

#[test]
fn only_supported_draw_conditions_actions_and_library_tests_compile() {
    for bad in [
        EXTRA.replace("Event$ Draw", "Event$ DrawCards"),
        EXTRA.replace("True", "False"),
        EXTRA.replace("Battlefield", "Hand"),
        EXTRA.replace("True", "True | Optional$ True"),
        EXTRA.replace("True", "True | IsPresent$ Card.YouOwn"),
        EXTRA.replace("NumCards$ 2", "NumCards$ 3"),
        EXTRA.replace("Defined$ You", "Defined$ You | SubAbility$ Follow"),
        WIN.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        WIN.replace("EQ0", "LT2"),
        WIN.replace("Library", "Hand"),
        WIN.replace("Defined$ You", "Defined$ Opponent"),
        EMPTY.replace("LE7", "GE7"),
        EMPTY.replace("YourLifeTotal", "CardsInHand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

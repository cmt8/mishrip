//! D-1881. CR 101.4, 608.2c,h, 701.21, 702.178–179.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TRACK: &str = "Name:Test Tide Track\nManaCost:1\nTypes:Enchantment\nK:Start your engines\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Read | TriggerDescription$ Text.\n\
SVar:Read:DB$ Draw | Defined$ You | NumCards$ Count$YourSpeed | SubAbility$ Tax\n\
SVar:Tax:DB$ LoseLife | Defined$ You | LifeAmount$ Count$YourSpeed\nOracle:Text.";
const GATE: &str = "Name:Test Tide Gate\nManaCost:0\nTypes:Artifact\nK:Start your engines\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Toll | TriggerDescription$ Text.\n\
SVar:Toll:DB$ Sacrifice | Defined$ Opponent | SacValid$ Creature,Vehicle | RememberSacrificed$ True | SubAbility$ Fine\n\
SVar:Fine:DB$ Discard | Mode$ TgtChoose | Defined$ OppNonRememberedController | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
A:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ Count$YourSpeed | SpellDescription$ Text.\nOracle:Text.";
const RACE: &str = "Name:Test Tide Race\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ Opponent | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TOW: &str =
    "Name:Test Tide Tow\nManaCost:0\nTypes:Artifact Vehicle\nPT:1/4\nK:Crew:1\nOracle:Text.";
const PUMP: &str = "Name:Test Tide Chorus\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AddPower$ Count$YourSpeed | Description$ Text.\nOracle:Text.";
const CAT: &str = "Name:Test Tide Cat\nManaCost:1\nTypes:Creature Cat\nPT:2/2\nOracle:";
const SAFE: &str = "Name:Test Tide Kitten\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Secondary$ True | Description$ Text.\nOracle:Text.";

fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[TRACK, GATE, RACE, TOW, PUMP, CAT, SAFE], &[]),
        1881,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, step);
    sc
}

#[test]
fn the_actual_speed_at_resolution_sets_both_amounts_and_layer_bonuses() {
    let mut sc = scene(Step::PostcombatMain);
    let source = sc.card(A, Battlefield, "Test Tide Track");
    sc.card(A, Battlefield, "Test Tide Chorus");
    sc.card(B, Battlefield, "Test Tide Chorus");
    let ours = sc.card(A, Battlefield, "Test Tide Cat");
    let theirs = sc.card(B, Battlefield, "Test Tide Cat");
    sc.card(A, Hand, "Test Tide Race");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(text.contains("your speed"), "{text}");
    assert_eq!(s.st.player(A).speed, 1);
    assert_eq!(chars(&s.st, ours).power, Some(3));
    assert_eq!(chars(&s.st, theirs).power, Some(2));
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Tide Race").pass_all().pass_all();
    assert_eq!(s.st.player(A).speed, 2);
    assert_eq!(chars(&s.st, ours).power, Some(4));
    assert_eq!(chars(&s.st, theirs).power, Some(2));
    s.pass_all();
    assert_eq!(s.st.player(A).life, 38);
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
}

#[test]
fn a_sacrifice_is_mandatory_and_only_opponents_without_a_legal_choice_discard() {
    let mut sc = scene(Step::PrecombatMain);
    sc.card(A, Hand, "Test Tide Gate");
    let ours = sc.card(A, Battlefield, "Test Tide Cat");
    let cat = sc.card(B, Battlefield, "Test Tide Cat");
    let vehicle = sc.card(B, Battlefield, "Test Tide Tow");
    let safe = sc.card(C, Battlefield, "Test Tide Kitten");
    sc.card(B, Hand, "Island");
    let cards = sc.cards(C, Hand, &["Forest", "Mountain"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Gate").pass_all().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, B));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: cat },
            OptionDesc::Card { card: vehicle }
        ]
    );
    s.pick("vehicle", |_, o| *o == OptionDesc::Card { card: vehicle });
    assert!(s.find(B, Graveyard, "Test Tide Tow").is_some());
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, C));
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("discard", |_, o| *o == OptionDesc::Card { card: cards[1] });
        assert_eq!(g.count(|e| matches!(e, Event::Discarded { .. })), 1);
        assert_eq!(g.st.zones.hands[B.index()].len(), 1);
        assert!(g.find(C, Graveyard, "Mountain").is_some());
        assert!(g.st.zones.list(Battlefield, A).contains(&ours));
        assert!(g.st.zones.list(Battlefield, C).contains(&safe));
        g.activate("Test Tide Gate").pass_all();
        assert_eq!(g.st.player(A).life, 41);
        assert_eq!(g.st.player(A).speed, 1);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn empty_hands_can_skip_and_unsupported_expressions_or_payments_remain_blocked() {
    let mut sc = scene(Step::PrecombatMain);
    sc.card(A, Hand, "Test Tide Gate");
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Gate").pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    for bad in [
        TRACK.replace("YourSpeed", "OpponentSpeed"),
        TRACK.replace("YourSpeed", "YourSpeedExtra"),
        GATE.replace("DB$ Sacrifice", "DB$ Sacrifice | Optional$ True"),
        GATE.replace("OppNonRememberedController", "Opponent"),
        GATE.replace("Mode$ TgtChoose", "Mode$ Random"),
        GATE.replace("Creature,Vehicle", "Creature,Instant"),
        GATE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

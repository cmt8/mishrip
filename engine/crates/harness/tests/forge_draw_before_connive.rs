//! D-2470. CR 121.2, 614.5–6, 616.1f–g, 701.50a–f.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Valley Broker";
const HOST: &str = "Name:Test Valley Broker\nManaCost:0\nTypes:Creature Advisor\nPT:2/2\n\
R:Event$ Connive | ValidCard$ Creature.YouCtrl | ActiveZones$ Battlefield | ReplaceWith$ AddDraw | Description$ Text.\n\
SVar:AddDraw:DB$ Draw | SubAbility$ Continue\nSVar:Continue:DB$ Connive | Defined$ ReplacedCard\n\
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
SVar:Mark:DB$ Connive | ValidTgts$ Creature.YouCtrl | ValidTgtsDesc$ creature you control\nOracle:Target creature you control connives.";
const OWL: &str = "Name:Test Valley Owl\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nOracle:Text.";
const SPELL: &str = "Name:Test Valley Plan\nManaCost:0\nTypes:Instant\nA:SP$ Connive | ConniveNum$ 3 | ValidTgts$ Creature\nOracle:Text.";
const SIEVE: &str = "Name:Test Valley Sifter\nManaCost:0\nTypes:Artifact\n\
R:Event$ Draw | ValidPlayer$ You | ActiveZones$ Battlefield | ReplaceWith$ Look | Description$ Text.\n\
SVar:Look:DB$ Dig | DigNum$ 3 | ChangeNum$ 1 | ChangeValid$ Card | DestinationZone2$ Graveyard | NoReveal$ True\nOracle:Text.";
const SPY: &str = "Name:Test Valley Spy\nManaCost:0\nTypes:Creature Rogue\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Scheme\n\
SVar:Scheme:DB$ Connive | ConniveNum$ 3\nOracle:Text.";
const KILL: &str = "Name:Test Valley Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const SNARE: &str = "Name:Test Valley Snare\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature\nOracle:Text.";
fn scene(n: u32) -> Scenario {
    let spell = SPELL.replace("ConniveNum$ 3", &format!("ConniveNum$ {n}"));
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, OWL, &spell, SIEVE, SPY, KILL, SNARE], &[]),
        2470,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
        sc.card(p, Hand, "Test Valley Owl");
    }
    sc.card(A, Hand, "Test Valley Plan");
    sc
}
fn draws(s: &Script, p: PlayerId) -> usize {
    s.count(|e| matches!(e,Event::Drew{player,..} if *player==p))
}
fn discard(s: &mut Script, p: PlayerId, id: ObjectId) {
    assert_eq!((s.who(), s.kind()), (p, ChoiceKind::Discard));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    s.pick(
        "owl",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Valley Owl"),
    );
    assert_eq!(
        s.count(|e| matches!(e,Event::Connived{player,object,count:1} if *player==p&&*object==id)),
        1
    );
}
#[test]
fn beginning_of_combat_uses_current_controller_and_normal_discard() {
    let mut sc = scene(3);
    let host = sc.card(A, Battlefield, NAME);
    let owl = sc.card(A, Battlefield, "Test Valley Owl");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(host)).join(" ").to_lowercase();
    assert!(
        text.contains("would connive")
            && text.contains("draw a card")
            && text.contains("target creature you control"),
        "{text}"
    );
    s.pass_all().target_object(owl).pass_all();
    assert_eq!(draws(&s, A), 2);
    discard(&mut s, A, owl);
    assert_eq!(s.st.object(owl).counters_of(CounterKind::PlusOne), 1);
}
#[test]
fn each_copy_adds_one_draw_and_replaces_connive_three_with_ordinary_connive() {
    for copies in 0..=2 {
        let mut sc = scene(3);
        sc.card(A, Battlefield, NAME);
        for _ in 0..copies {
            sc.card(B, Battlefield, NAME);
        }
        let owl = sc.card(B, Battlefield, "Test Valley Owl");
        let mut s = Script::new(sc.build());
        s.cast("Test Valley Plan").target_object(owl).pass_all();
        assert_eq!(draws(&s, A), 0);
        if copies == 0 {
            assert_eq!(draws(&s, B), 3);
            assert_eq!(s.decision().prim, Primitive::PickN { min: 3, max: 3 });
        } else {
            assert_eq!(draws(&s, B), copies + 1);
            discard(&mut s, B, owl);
            assert_eq!(s.st.object(owl).counters_of(CounterKind::PlusOne), 1);
            assert_eq!(s.count(|e| matches!(e, Event::Discarded { .. })), 1);
        }
    }
}
#[test]
fn no_replacement_when_conniving_zero_or_when_the_only_target_becomes_illegal() {
    for n in [0, 3] {
        let mut sc = scene(n);
        sc.card(A, Battlefield, NAME);
        let owl = sc.card(A, Battlefield, "Test Valley Owl");
        sc.card(A, Hand, "Test Valley Fall");
        let mut s = Script::new(sc.build());
        s.cast("Test Valley Plan").target_object(owl);
        if n != 0 {
            s.cast("Test Valley Fall").target_object(owl).pass_all();
        }
        s.pass_all();
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::Drew { .. } | Event::Connived { .. } | Event::Discarded { .. }
            )),
            0
        );
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn finish_each_private_draw_replacement_before_continuing_even_across_reload() {
    let mut sc = scene(3);
    sc.cards(B, Battlefield, &[NAME, NAME, "Test Valley Sifter"]);
    let owl = sc.card(B, Battlefield, "Test Valley Owl");
    let mut s = Script::new(sc.build());
    s.cast("Test Valley Plan").target_object(owl).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        for _ in 0..3 {
            assert_eq!(g.who(), B);
            assert!(player_view(&g.st, A).decision.is_none());
            assert_eq!(g.options().len(), 3);
            g.respond(Response::Pick(vec![0]));
            g.keep_graveyard_order();
        }
        assert_eq!(draws(g, B), 0);
        discard(g, B, owl);
        assert_eq!(g.st.object(owl).counters_of(CounterKind::PlusOne), 1);
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}
#[test]
fn departed_permanent_uses_its_last_controller_for_both_draws() {
    let mut sc = scene(3);
    sc.card(B, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Valley Spy", "Test Valley Fall"]);
    sc.card(B, Hand, "Test Valley Snare");
    let mut s = Script::new(sc.build());
    s.cast("Test Valley Spy").pass_all();
    let spy = s.find(A, Battlefield, "Test Valley Spy").unwrap();
    s.pass()
        .cast("Test Valley Snare")
        .target_object(spy)
        .pass_all();
    s.cast("Test Valley Fall")
        .target_object(spy)
        .pass_all()
        .pass_all();
    assert_eq!(draws(&s, B), 2);
    discard(&mut s, B, spy);
    assert_eq!(s.count(|e| matches!(e, Event::CountersPut { .. })), 0);
}
#[test]
fn unsupported_replacements_stay_blocked() {
    for bad in [
        HOST.replace("Creature.YouCtrl | ActiveZones", "Creature | ActiveZones"),
        HOST.replace("ActiveZones$ Battlefield", "ActiveZones$ Graveyard"),
        HOST.replace("DB$ Draw", "DB$ Draw | NumCards$ 2"),
        HOST.replace("Defined$ ReplacedCard", "Defined$ Self"),
        HOST.replace(
            "Defined$ ReplacedCard",
            "Defined$ ReplacedCard | ConniveNum$ 2",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

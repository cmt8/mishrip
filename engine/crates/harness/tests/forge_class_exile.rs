//! D-1543. A look right and a separate level-three permission.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, client::Seat,
    layers::chars, player_view, seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Hidden School";
const SCHOOL:&str="Name:Test Hidden School
ManaCost:0
Types:Enchantment Class
T:Mode$ DamageDone | ValidSource$ Creature.YouCtrl | ValidTarget$ Player | CombatDamage$ True | Execute$ Hide | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Hide:DB$ Dig | DigNum$ 1 | Defined$ TriggeredTarget | DestinationZone$ Exile | ExileFaceDown$ True | WithMayLook$ True | ChangeNum$ All
K:Class:2:0:AddStaticAbility$ Fear
SVar:Fear:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Menace | Secondary$ True | Description$ Text.
K:Class:3:0:AddStaticAbility$ Use
SVar:Use:Mode$ Continuous | MayPlay$ True | MayPlayIgnoreType$ True | EffectZone$ Battlefield | Affected$ Card.ExiledWithSource | AffectedZone$ Exile | Secondary$ True | Description$ Text.
Oracle:You may spend mana as though it were mana of any color to cast those spells.";
const BIRD: &str =
    "Name:Test Ink Bird\nManaCost:U\nTypes:Creature Bird\nPT:1/1\nK:Flying\nOracle:Flying";
const FLAME: &str =
    "Name:Test Ink Flame\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const BLANK: &str =
    "Name:Test Ink Blank\nManaCost:C\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const END: &str = "Name:Test Ink Wash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment\nOracle:Text.";
const TAKE: &str = "Name:Test Ink Lease\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Enchantment\nOracle:Text.";

fn scene(top: &str) -> Script {
    assert!(
        forge_test_blockers(SCHOOL).is_empty(),
        "{:?}",
        forge_test_blockers(SCHOOL)
    );
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SCHOOL, BIRD, FLAME, BLANK, END, TAKE], &[]),
        1543,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, C] {
        sc.library(p, "Island", 6);
    }
    if !top.is_empty() {
        sc.card(B, Library, top);
    }
    sc.cards(A, Battlefield, &[NAME, "Test Ink Bird", "Forest"]);
    sc.cards(A, Hand, &[NAME, "Test Ink Wash"]);
    sc.card(C, Hand, "Test Ink Lease");
    let mut s = Script::new(sc.build());
    for _ in 0..42 {
        match s.kind() {
            ChoiceKind::DeclareAttackers => s.pick("attack B", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            }),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            ChoiceKind::Priority if s.st.stack.is_empty() => s.pass(),
            ChoiceKind::Priority => return s,
            k => panic!("{k:?}"),
        };
    }
    panic!("missing combat trigger");
}
fn main_phase(s: &mut Script) {
    for _ in 0..48 {
        if s.st.turn.step == Step::PostcombatMain {
            return;
        }
        s.pass();
    }
    panic!("no postcombat main");
}
fn level(s: &mut Script, id: ObjectId) {
    s.pick(
        "level this school",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id),
    )
    .pass_all();
}
fn visible_only_to_a(s: &Script) {
    assert!(player_view(&s.st, A).exile[0].underneath.is_some());
    for seat in [Seat::Player(B), Seat::Player(C), Seat::Spectator] {
        assert!(seat_view(&s.st, seat).exile[0].underneath.is_none());
    }
}
fn castable(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| *o == OptionDesc::CastSpell { card: id })
}
#[test]
fn inspect_immediately_but_play_only_at_level_three_with_color_conversion() {
    for (top, play) in [("Test Ink Flame", true), ("Test Ink Blank", false)] {
        let mut s = scene(top);
        let school = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(school)).join(" ");
        assert!(
            text.contains("face down")
                && text.contains("mana of any color")
                && text.contains("may play cards exiled"),
            "{text}"
        );
        s.pass_all();
        let page = s.st.zones.exile[0];
        visible_only_to_a(&s);
        main_phase(&mut s);
        assert!(!castable(&s, page));
        level(&mut s, school);
        let bird = s.find(A, Battlefield, "Test Ink Bird").unwrap();
        assert!(chars(&s.st, bird).has(Keyword::Menace));
        assert!(!castable(&s, page));
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            level(g, school);
            visible_only_to_a(g);
            assert_eq!(castable(g, page), play);
            if play {
                g.pick("hidden spell", |_, o| {
                    *o == OptionDesc::CastSpell { card: page }
                })
                .pay()
                .pass_all();
                assert!(g.find(B, Graveyard, top).is_some());
                assert_eq!(g.st.player(A).life, 42);
                assert!(
                    g.events
                        .iter()
                        .any(|e| matches!(e,Event::Revealed{player:A,cards} if cards==&[page]))
                );
            }
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn a_later_class_cannot_authorize_the_earlier_classes_land() {
    let mut s = scene("Island");
    s.pass_all();
    main_phase(&mut s);
    let original = s.find(A, Battlefield, NAME).unwrap();
    let land = s.st.zones.exile[0];
    s.cast(NAME).pass_all();
    let other =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|id| *id != original && s.name(*id) == NAME)
            .unwrap();
    level(&mut s, other);
    level(&mut s, other);
    let play = OptionDesc::PlayLand { card: land };
    assert!(!s.has(|_, o| *o == play));
    level(&mut s, original);
    level(&mut s, original);
    s.pick("land", |_, o| *o == play);
    let island = s.find(B, Battlefield, "Island").unwrap();
    assert_eq!(engine_core::layers::controller_of(&s.st, island), A);
}
#[test]
fn source_departure_and_change_of_controller_leave_the_original_look_right() {
    for leave in [true, false] {
        let mut s = scene("Test Ink Flame");
        let source = s.find(A, Battlefield, NAME).unwrap();
        if leave {
            s.cast("Test Ink Wash").target_object(source).pass_all();
        } else {
            s.pass()
                .pass()
                .cast("Test Ink Lease")
                .target_object(source)
                .pass_all();
        }
        s.pass_all();
        visible_only_to_a(&s);
        assert!(!castable(&s, s.st.zones.exile[0]));
    }
}
#[test]
fn empty_damaged_library_exiles_nothing() {
    let mut s = scene("");
    s.pass_all();
    assert!(s.st.zones.exile.is_empty());
}
#[test]
fn require_matching_trigger_and_permission() {
    for (a, b) in [
        ("TriggeredTarget", "You"),
        ("WithMayLook$ True", "WithMayLook$ False"),
        ("Card.ExiledWithSource", "Card.IsRemembered"),
        ("mana of any color", "mana of any type"),
        ("DigNum$ 1", "DigNum$ 2"),
        ("CombatDamage$ True", "CombatDamage$ False"),
        ("EffectZone$ Battlefield", "EffectZone$ Command"),
    ] {
        let bad = SCHOOL.replace(a, b);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn removing_the_level_three_class_stops_play_and_preserves_the_look_right() {
    let mut s = scene("Test Ink Flame");
    s.pass_all();
    main_phase(&mut s);
    let class = s.find(A, Battlefield, NAME).unwrap();
    let page = s.st.zones.exile[0];
    level(&mut s, class);
    level(&mut s, class);
    assert!(castable(&s, page));
    s.cast("Test Ink Wash").target_object(class).pass_all();
    assert!(!castable(&s, page));
    visible_only_to_a(&s);
    s.cast(NAME).pass_all();
    let other = s.find(A, Battlefield, NAME).unwrap();
    level(&mut s, other);
    level(&mut s, other);
    assert!(!castable(&s, page));
}

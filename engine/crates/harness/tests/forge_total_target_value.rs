//! D-844. CR 115.3, 115.7d–e. Invented cards.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    layers::chars, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Cat Guide";
const GUIDE: &str = "Name:Test Cat Guide\nManaCost:3 B\nTypes:Creature Cat\nPT:1/3\n\
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Throw | TriggerDescription$ Text.\n\
SVar:Throw:DB$ RollDice | Sides$ 1 | Modifier$ 3 | ResultSVar$ Roll | SubAbility$ Later\n\
SVar:Later:DB$ ImmediateTrigger | Execute$ Bring | RememberSVarAmount$ Roll | TriggerDescription$ Text.\n\
SVar:Bring:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | TargetMin$ 0 | TargetMax$ Number | ValidTgts$ Creature | MaxTotalTargetCMC$ Points | GainControl$ True\n\
SVar:Points:Count$TriggerRememberAmount\nSVar:Number:Count$ValidGraveyard Creature\nOracle:Put target cards from graveyards onto the battlefield under your control.";
const BANISH: &str = "Name:Test Cat Banish\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Cat Echo\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
const FIXED: &str = "Name:Test Cat Lesson\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | TargetMin$ 0 | TargetMax$ 2 | ValidTgts$ Creature.YouOwn | MaxTotalTargetCMC$ 4 | SpellDescription$ Text.\nOracle:Text.";
const GROUP: &str = "Name:Test Cat March\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | TargetMin$ 0 | TargetMax$ All | ValidTgts$ Creature.Cat+YouCtrl | MaxTotalTargetCMC$ 3 | SpellDescription$ Text.\nSVar:All:Count$ValidGraveyard Creature.Cat+YouCtrl\nOracle:Text.";
const NAMES: [&str; 7] = [
    "Test Cat Free",
    "Test Cat Cub",
    "Test Cat Twin",
    "Test Cat Caller",
    "Test Cat Fighter",
    "Test Cat Champion",
    "Test Cat Leader",
];
fn scene(own: bool) -> (Script, [ObjectId; 7]) {
    let cats: Vec<_> = NAMES
        .into_iter()
        .zip([0, 1, 2, 2, 3, 4, 5])
        .map(|(name, n)| format!("Name:{name}\nManaCost:{n}\nTypes:Creature Cat\nPT:1/1\nOracle:"))
        .collect();
    let mut cards = vec![GUIDE, BANISH, ECHO, FIXED, GROUP];
    cards.extend(cats.iter().map(String::as_str));
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&cards, &[]),
        844,
    );
    sc.turn(
        A,
        if own {
            Step::PrecombatMain
        } else {
            Step::BeginningOfCombat
        },
    );
    for player in [A, B] {
        sc.library(player, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &["Test Cat Lesson", "Test Cat March", "Test Cat Banish"],
    );
    sc.card(A, Battlefield, "Test Cat Echo");
    let guide = sc.card(A, Battlefield, NAME);
    sc.card(A, Graveyard, "Forest");
    let ids =
        NAMES.map(|name| sc.card(if own || name == NAMES[2] { A } else { B }, Graveyard, name));
    if own {
        sc.card(B, Graveyard, NAMES[0]);
    }
    let mut s = Script::new(sc.build());
    if !own {
        let text = rules_text(s.st.card_def(guide)).join(" ");
        for phrase in [
            "When you do",
            "any number of target creature cards",
            "total mana value",
            "from graveyards",
            "under your control",
        ] {
            assert!(text.contains(phrase), "{text}");
        }
        s.pass_all()
            .pick("attack", |_, o| matches!(o, OptionDesc::Attack { .. }));
        if s.kind() == ChoiceKind::DeclareAttackers {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        if s.kind() == ChoiceKind::DeclareBlockers {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all().pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::DiceRolled { .. })), 1);
        assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    }
    (s, ids)
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| {
        *o == OptionDesc::Target {
            target: Target::Object(id),
        }
    })
}
fn stop(s: &mut Script) {
    if matches!(s.kind(), ChoiceKind::ChooseTargets { .. }) {
        s.respond(Response::Pick(vec![]));
    }
}
#[test]
fn one_limit_across_graveyards_with_equal_and_zero_values() {
    let (mut s, [zero, one, first, second, three, four, five]) = scene(false);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert!(offered(&s, four) && !offered(&s, five));
    s.target_object(first);
    assert!(offered(&s, second) && !offered(&s, first) && !offered(&s, three));
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut loaded] {
        g.target_object(second);
        assert!(offered(g, zero) && !offered(g, one));
        g.target_object(zero);
        assert_eq!(g.st.stack[0].facts.amount, 4);
        assert_eq!(g.st.stack[0].targets[0].len(), 3);
        g.pass_all();
        for (owner, index) in [(A, 2), (B, 3), (B, 0)] {
            let id = g.find(owner, Battlefield, NAMES[index]).unwrap();
            assert_eq!(g.st.object(id).owner, owner);
            assert_eq!(chars(&g.st, id).controller, A);
        }
    }
    assert_eq!(&s.events[mark..], &loaded.events);
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn earlier_departure_keeps_the_other_target_legal() {
    let (mut s, [_, one, _, _, three, ..]) = scene(false);
    s.target_object(one).target_object(three);
    stop(&mut s);
    s.cast("Test Cat Banish")
        .target_object(three)
        .pass_all()
        .pass_all();
    assert!(s.find(B, Exile, NAMES[4]).is_some());
    let id = s.find(B, Battlefield, NAMES[1]).unwrap();
    assert_eq!(chars(&s.st, id).controller, A);
}
#[test]
fn new_targets_reserve_room_for_later_choices_and_keep_the_roll() {
    let (mut s, [zero, _, first, second, _, four, five]) = scene(false);
    s.target_object(first).target_object(second);
    stop(&mut s);
    let trigger = s.st.stack[0].id;
    s.activate("Test Cat Echo")
        .target_object(trigger)
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { .. }));
    assert!(!offered(&s, five) && offered(&s, four));
    s.target_object(four);
    // Only the zero-value card can fill the other slot.
    if matches!(s.kind(), ChoiceKind::NewTarget { .. }) {
        s.target_object(zero);
    }
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(
        s.st.stack[1].targets[0],
        vec![Target::Object(four), Target::Object(zero)]
    );
    s.pass_all().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::DiceRolled { .. })), 1);
    assert_eq!(s.st.zones.battlefield.len(), 6);
}
#[test]
fn fixed_limits_count_targets_separately_and_filter_the_graveyard() {
    let (mut s, [zero, one, two, _, three, four, five]) = scene(true);
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Cat Lesson").unwrap())).join(" ");
    assert!(
        text.contains("up to two") && text.contains("total mana value 4 or less"),
        "{text}"
    );
    s.cast("Test Cat Lesson");
    assert!(offered(&s, four) && !offered(&s, five));
    assert!(!offered(&s, s.find(B, Graveyard, NAMES[0]).unwrap()));
    s.target_object(three);
    assert!(!offered(&s, two));
    s.target_object(one);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    s.cast("Test Cat March")
        .target_object(zero)
        .target_object(two);
    stop(&mut s);
    s.pass_all();
    for name in [NAMES[0], NAMES[1], NAMES[2], NAMES[4]] {
        assert!(s.find(A, Battlefield, name).is_some());
    }
}
#[test]
fn the_trigger_can_use_zero_targets() {
    let (mut s, _) = scene(false);
    stop(&mut s);
    s.pass_all();
    assert_eq!(s.st.zones.battlefield.len(), 2);
}
#[test]
fn invalid_limits_additional_effects_and_unrelated_counts_are_blocked() {
    for bad in [
        GUIDE.replace("GainControl$ True", "GainControl$ False"),
        GUIDE.replace("TargetMin$ 0", "TargetMin$ 1"),
        GUIDE.replace("Count$TriggerRememberAmount", "Count$xPaid"),
        GUIDE.replace("Count$ValidGraveyard Creature", "Count$ValidGraveyard Land"),
        FIXED.replace("TargetMax$ 2", "TargetMax$ 0"),
        FIXED.replace("MaxTotalTargetCMC$ 4", "MaxTotalTargetCMC$ -1"),
        FIXED.replace(
            "ValidTgts$ Creature",
            "WithCountersType$ P1P1 | ValidTgts$ Creature",
        ),
        GROUP.replace("Creature.Cat+YouCtrl", "Creature.Cat+OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

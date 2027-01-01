//! D-2104. Spell ownership and a single target from any graveyard.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Orchard Wisp";
const WISP: &str = "Name:Test Orchard Wisp\nManaCost:0\nTypes:Creature Spirit\nPT:1/2\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ PlayCard | TriggerDescription$ Text.\n\
 SVar:PlayCard:DB$ Play | TgtZone$ Graveyard | ValidTgts$ Instant,Sorcery | ValidSA$ Spell | WithoutManaCost$ True | ReplaceGraveyard$ Exile | Optional$ True\n\
 K:Encore:1\nOracle:Text.";
const GAIN: &str = "Name:Test Orchard Blessing\nManaCost:4 W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const DREAM: &str = "Name:Test Orchard Dream\nManaCost:2 U\nTypes:Instant\nA:SP$ Draw | Cost$ 2 U PayLife<3> | NumCards$ 1 | SpellDescription$ Text.\nOracle:As an additional cost to cast this spell, pay 3 life.\\nDraw a card.";
const STOP: &str = "Name:Test Orchard Snare\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const PURGE: &str = "Name:Test Orchard Dust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WISP, GAIN, DREAM, STOP, PURGE], &[]),
        2104,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(B, Graveyard, NAME);
    sc.card(C, Graveyard, "Forest");
    sc
}
#[test]
fn any_graveyard_is_eligible_the_cast_is_optional_and_the_caster_pays_additional_costs() {
    for owner in [A, B, C] {
        let mut sc = setup();
        let src = sc.card(A, Hand, NAME);
        let card = sc.card(owner, Graveyard, "Test Orchard Dream");
        let other = sc.card(A, Graveyard, "Test Orchard Blessing");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            words.contains("from a graveyard") && words.contains("into a graveyard"),
            "{words}"
        );
        s.cast(NAME).pass_all();
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        assert_eq!(s.options().len(), 2);
        for id in [card, other] {
            assert!(s.options().contains(&OptionDesc::Target {
                target: Target::Object(id)
            }));
        }
        s.target_object(card).pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        let mut decline = Script::new(load_json(&save_json(&s.st)).unwrap());
        decline.respond(Response::Pick(vec![]));
        assert!(decline.st.objects.contains_key(&card));
        assert_eq!(decline.st.player(A).life, 40);
        s.pick("cast", |_, o| *o == OptionDesc::Card { card });
        assert_eq!(s.st.stack[0].controller, A);
        assert_eq!(s.st.player(A).life, 37);
        s.pass_all();
        assert_eq!(s.st.zones.hands[A.index()].len(), 1);
        assert!(s.find(owner, Exile, "Test Orchard Dream").is_some());
        assert!(s.st.objects.contains_key(&other));
    }
}
#[test]
fn encore_copies_can_both_target_the_same_card_but_only_one_can_cast_it() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Island");
    sc.card(A, Graveyard, NAME);
    let card = sc.card(B, Graveyard, "Test Orchard Blessing");
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1]))
        .target_object(card)
        .target_object(card);
    assert_eq!(s.st.stack.len(), 2);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all()
            .pick("cast", |_, o| *o == OptionDesc::Card { card })
            .pass_all()
            .pass_all();
        assert_eq!(g.st.player(A).life, 45);
        assert_eq!(g.st.player(B).life, 40);
        assert!(g.find(B, Exile, "Test Orchard Blessing").is_some());
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn a_departed_target_fails_and_a_countered_spell_is_exiled() {
    for counter in [true, false] {
        let mut sc = setup();
        sc.card(A, Hand, NAME);
        sc.card(
            A,
            Hand,
            if counter {
                "Test Orchard Snare"
            } else {
                "Test Orchard Dust"
            },
        );
        let card = sc.card(B, Graveyard, "Test Orchard Blessing");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().target_object(card);
        if counter {
            s.pass_all()
                .pick("cast", |_, o| *o == OptionDesc::Card { card })
                .cast("Test Orchard Snare")
                .target("Test Orchard Blessing")
                .pass_all();
        } else {
            s.cast("Test Orchard Dust")
                .target_object(card)
                .pass_all()
                .pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(A).life, 40);
        assert!(s.find(B, Exile, "Test Orchard Blessing").is_some());
    }
}
#[test]
fn other_targets_and_unbound_permissions_stay_blocked() {
    for bad in [
        WISP.replace("Instant,Sorcery", "Card"),
        WISP.replace("Card.Self", "Creature"),
        WISP.replace("WithoutManaCost$ True | ", ""),
        WISP.replace("Optional$ True", "Optional$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

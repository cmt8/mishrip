//! D-1766. Each mode measures its own target as it resolves.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Three Tolls";
const TOLL: &str = "Name:Test Three Tolls\nManaCost:0\nTypes:Sorcery\nK:Spree\n\
A:SP$ Charm | Choices$ Fields,Purse,Health | MinCharmNum$ 1 | CharmNum$ 3\n\
SVar:Fields:DB$ Sacrifice | ModeCost$ 1 | ValidTgts$ Opponent | Amount$ ThisTargetedPlayer$Valid Creature.YouCtrl/HalfUp | SacValid$ Creature | Mode$ TgtChoose | SpellDescription$ Text.\n\
SVar:Purse:DB$ Discard | ModeCost$ 1 | ValidTgts$ Opponent | NumCards$ ThisTargetedPlayer$CardsInHand/HalfUp | Mode$ TgtChoose | SpellDescription$ Text.\n\
SVar:Health:DB$ LoseLife | ModeCost$ 1 | ValidTgts$ Opponent | LifeAmount$ ThisTargetedPlayer$LifeTotal/HalfUp | SpellDescription$ Text.\nOracle:Text.";
const OWL: &str = "Name:Test Toll Owl\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nOracle:";
const SAFE: &str = "Name:Test Toll Boar\nManaCost:0\nTypes:Creature Boar\nPT:2/2\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Description$ Text.\nOracle:Text.";
const VEIL: &str = "Name:Test Toll Veil\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const CURE: &str = "Name:Test Toll Cure\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";

fn scene(toll: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[toll, OWL, SAFE, VEIL, CURE], &[]),
        1766,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &["Forest"; 3]);
    sc.cards(B, Battlefield, &["Test Toll Owl"; 4]);
    sc.card(B, Battlefield, "Test Toll Boar");
    sc.card(B, Hand, "Test Toll Veil");
    sc.cards(C, Hand, &["Island"; 4]);
    sc.card(C, Hand, "Test Toll Cure");
    sc.life(B, 13);
    sc.life(C, 15);
    sc
}

fn cast(s: &mut Script, targets: [PlayerId; 3]) {
    s.cast(NAME).pick(
        "all modes",
        |_, o| matches!(o,OptionDesc::Spree{modes,..} if modes==&[0,1,2]),
    );
    for p in targets {
        s.target_player(p);
    }
    s.pay();
}

#[test]
fn ordered_modes_resolve_using_their_own_targets() {
    let sc = scene(TOLL);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert_eq!(words.matches("rounded up").count(), 3, "{words}");
    cast(&mut s, [B, C, B]);
    s.pass_all();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::Sacrifice));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 3, max: 3 });
    assert_eq!(s.options().len(), 4);
    s.respond(Response::Pick(vec![0, 1, 2]))
        .keep_graveyard_order();
    assert_eq!((s.who(), s.kind()), (C, ChoiceKind::Discard));
    assert_eq!(s.st.zones.graveyards[B.index()].len(), 3);
    assert_eq!(s.st.player(B).life, 13);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 3, max: 3 });
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Pick(vec![0, 1, 2]))
            .keep_graveyard_order();
        assert_eq!(g.st.zones.hands[C.index()].len(), 2);
        assert_eq!(g.st.player(B).life, 6);
        assert_eq!(g.st.player(C).life, 15);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn current_hand_and_life_are_read_after_responses_and_zero_sacrifices() {
    let mut s = Script::new(scene(TOLL).build());
    cast(&mut s, [C, C, C]);
    s.pass().pass().cast("Test Toll Cure").pass_all().pass_all();
    assert_eq!((s.who(), s.kind()), (C, ChoiceKind::Discard));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    s.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
    assert_eq!(s.st.player(C).life, 10);
}
#[test]
fn illegal_targets_skip_only_their_own_instructions() {
    for last in [B, C] {
        let mut s = Script::new(scene(TOLL).build());
        cast(&mut s, [B, B, last]);
        s.pass().cast("Test Toll Veil").pass_all().pass_all();
        assert_eq!(s.st.player(C).life, if last == B { 15 } else { 7 });
        assert_eq!(s.st.player(B).life, 13);
        assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(last == B)
        );
    }
}
#[test]
fn mixed_counts_and_missing_targets_do_not_compile() {
    assert!(forge_test_blockers(TOLL).is_empty());
    for (old, new) in [
        ("Creature.YouCtrl", "Creature.OppCtrl"),
        ("CardsInHand", "LifeTotal"),
        ("ValidTgts$ Opponent", "Defined$ You"),
        ("Mode$ TgtChoose", "Mode$ Random"),
        ("HalfUp", "Third"),
    ] {
        assert!(
            !forge_test_blockers(&TOLL.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}

#[test]
fn rounded_down_uses_the_lower_integer_for_each_odd_amount() {
    let mut s = Script::new(scene(&TOLL.replace("HalfUp", "HalfDown")).build());
    cast(&mut s, [B, C, B]);
    s.pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    s.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    assert!(engine_core::player_view(&s.st, A).decision.is_none());
    s.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
    assert_eq!(s.st.zones.hands[C.index()].len(), 3);
    assert_eq!(s.st.player(B).life, 7);
}

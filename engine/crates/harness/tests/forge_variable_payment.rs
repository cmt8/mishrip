//! D-404. Invented scripts. See docs/rules-notes/d404-variable-activation-payments.md.
use engine_core::layers::chars;
use engine_core::mana::ManaType::Black;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WOLF: &str = "Name:Test Snarl\nManaCost:1 G\nTypes:Creature Wolf\nPT:1/5\n\
    A:AB$ Pump | Cost$ B Sac<X/Wolf> | ValidTgts$ Creature | NumAtt$ +X | NumDef$ -X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const FEE: &str = "Name:Test Counting House\nManaCost:1\nTypes:Artifact\n\
    A:AB$ Pump | Cost$ B Sac<X/Treasure> | SorcerySpeed$ True | ValidTgts$ Creature | NumAtt$ -X | NumDef$ -X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const TREASURE: &str = "Name:Test Bead\nManaCost:1\nTypes:Artifact Treasure\n\
    A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ B | SpellDescription$ Text.\nOracle:Text.";
const ANVIL: &str = "Name:Test Cast Iron\nManaCost:1\nTypes:Artifact\n\
    A:AB$ Pump | Cost$ 1 T tapXType<X/Artifact> | SorcerySpeed$ True | ValidTgts$ Creature | NumAtt$ +X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const DISCARD: &str = "Name:Test Study\nManaCost:1\nTypes:Artifact\n\
    A:AB$ Draw | Cost$ 1 Discard<X/Card/card> | Defined$ You | NumCards$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WOLF, FEE, TREASURE, ANVIL, DISCARD], &[]),
        404,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn cr_107_3a_sacrifice_after_announcing_x_and_choosing_targets() {
    let mut sc = setup();
    let first = sc.card(A, Battlefield, "Test Snarl");
    sc.card(A, Battlefield, "Test Snarl");
    sc.card(A, Battlefield, "Swamp");
    let target = sc.card(B, Battlefield, "Test Snarl");
    let mut s = Script::new(sc.build());
    s.activate("Test Snarl");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
    s.x(2).pick("opposing wolf",|_,o|matches!(o,OptionDesc::Target{target:engine_core::stack::Target::Object(id)} if *id==target)).pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert!(s.st.objects.contains_key(&first));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        assert_eq!(g.options().len(), 2);
        g.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
        assert!(g.find(A, Battlefield, "Test Snarl").is_none());
        assert_eq!(g.st.stack.last().unwrap().x, 2);
        g.pass_all();
        let c = chars(&g.st, target);
        assert_eq!((c.power, c.toughness), (Some(3), Some(3)));
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn cr_601_2g_a_treasure_cannot_cover_a_mana_cost_and_a_sacrifice() {
    for n in 0..=2 {
        let mut sc = setup();
        sc.card(A, Battlefield, "Test Counting House");
        let victim = sc.card(B, Battlefield, "Test Snarl");
        for _ in 0..n {
            sc.card(A, Battlefield, "Test Bead");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })),
            n > 0
        );
        if n == 0 {
            continue;
        }
        s.activate("Test Counting House");
        let x = n - 1;
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: x });
        s.x(x).target("Test Snarl").tap("Test Bead", Black);
        if x > 0 {
            assert_eq!(s.kind(), ChoiceKind::Sacrifice);
            s.respond(Response::Pick(vec![0]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, Battlefield, "Test Bead").is_none());
        s.pass_all();
        assert_eq!(chars(&s.st, victim).toughness, Some(5 - x as i32));
    }
}

#[test]
fn cr_302_6_tap_symbol_and_chosen_taps_do_not_overlap() {
    let mut sc = setup();
    let source = sc.card(A, Battlefield, "Test Cast Iron");
    let victim = sc.card(B, Battlefield, "Test Snarl");
    sc.cards(A, Battlefield, &["Test Bead", "Test Bead"]);
    sc.card(B, Battlefield, "Test Bead");
    let mut s = Script::new(sc.build());
    s.activate("Test Cast Iron");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 1 });
    s.x(1).target("Test Snarl").tap("Test Bead", Black);
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
    assert_eq!(s.options().len(), 1);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert!(s.st.object(source).tapped);
    assert!(
        s.st.object(s.find(A, Battlefield, "Test Bead").unwrap())
            .tapped
    );
    assert_eq!(chars(&s.st, victim).power, Some(2));
}

#[test]
fn cr_601_2h_discard_choices_stay_private_until_paid() {
    let mut sc = setup();
    sc.cards(A, Battlefield, &["Test Study", "Swamp"]);
    sc.cards(
        A,
        Hand,
        &["Test Snarl", "Test Counting House", "Test Cast Iron"],
    );
    let mut s = Script::new(sc.build());
    s.activate("Test Study");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 3 });
    s.x(2).pay();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    assert_eq!(s.options().len(), 3);
    let private = player_view(&s.st, B);
    assert!(private.decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
        assert_eq!(g.st.zones.list(Graveyard, A).len(), 2);
        assert_eq!(g.st.zones.list(Hand, A).len(), 1);
        g.pass_all();
        assert_eq!(g.st.zones.list(Hand, A).len(), 3);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn variable_payment_filters_and_amounts_fail_closed() {
    for bad in [
        WOLF.replace("Count$xPaid", "Count$CardPower"),
        WOLF.replace("Sac<X/Wolf>", "Sac<X/Wolf> Sac<1/Card>"),
        WOLF.replace("Sac<X/Wolf>", "Sac<X/CARDNAME>"),
        DISCARD.replace("Discard<X/Card/card>", "Discard<X/Random>"),
        ANVIL.replace("tapXType<X/Artifact>", "tapXType<X/Artifact.OppCtrl>"),
        ANVIL.replace("1 T tapXType", "X T tapXType"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

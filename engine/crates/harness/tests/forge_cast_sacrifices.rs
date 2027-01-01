//! D-489. See docs/rules-notes/d489-variable-sacrifice.md. Invented scripts.
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Wake Song\nManaCost:B\nTypes:Instant\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Echoes | CheckSVar$ CastSA>Count$xPaid | TriggerDescription$ Text.\n\
 SVar:Echoes:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | Amount$ X\n\
 A:SP$ Draw | Cost$ B Sac<X/Creature> | CostDesc$ | SpellDescription$ Text.\n\
 SVar:X:Count$xPaid\nOracle:Text.";
const WISP: &str = "Name:Test Wick\nManaCost:B\nTypes:Creature Spirit\nPT:1/1\n\
 A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ B | SpellDescription$ Text.\nOracle:Text.";
const DRAIN: &str = "Name:Test Cold Night\nManaCost:B\nTypes:Sorcery\n\
 A:SP$ GainLife | Cost$ B Sac<X/Spirit> | LifeAmount$ X | SpellDescription$ Text.\n\
 SVar:X:Count$xPaid\nOracle:Text.";
const DENIAL: &str = "Name:Test Silence the Choir\nManaCost:0\nTypes:Instant\n\
 A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SPELL, WISP, DRAIN, DENIAL], &[]),
        489,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(B, Battlefield, "Test Wick");
    sc.cards(A, Battlefield, &["Test Wick", "Test Wick"]);
    sc
}
#[test]
fn cr_601_2_and_707_10_copy_only_for_the_announced_sacrifices() {
    for n in 0..=2 {
        let mut sc = setup();
        sc.card(A, Battlefield, "Swamp");
        sc.card(A, Hand, "Test Wake Song");
        let mut s = Script::new(sc.build());
        s.cast("Test Wake Song");
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
        s.x(n).tap("Swamp", engine_core::mana::ManaType::Black);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            if n > 0 {
                assert_eq!(game.kind(), ChoiceKind::Sacrifice);
                assert_eq!(game.options().len(), 2);
                game.respond(Response::Pick((0..n as usize).collect()))
                    .keep_graveyard_order();
            }
            assert_eq!(game.st.zones.list(Graveyard, A).len(), n as usize);
            assert_eq!(game.st.zones.list(Graveyard, B).len(), 0);
            assert_eq!(game.st.stack.len(), if n == 0 { 1 } else { 2 });
            if n > 0 {
                game.pass_all();
            }
            assert_eq!(game.st.stack.len(), 1 + n as usize);
            assert_eq!(
                game.count(|e| matches!(e, Event::CopiedOnStack { controller: A, .. })),
                n as usize
            );
            for _ in 0..=n {
                game.pass_all();
            }
            assert!(game.st.stack.is_empty());
            assert_eq!(game.st.zones.list(Hand, A).len(), 1 + n as usize);
            assert_eq!(game.st.zones.list(Graveyard, A).len(), 1 + n as usize);
        }
        assert_eq!(save_json(&s.st), save_json(&saved.st));
    }
}
#[test]
fn cr_601_2g_sacrificing_for_mana_does_not_buy_another_copy() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Wake Song");
    let mut s = Script::new(sc.build());
    s.cast("Test Wake Song");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 1 });
    s.x(1).pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.options().len(), 1);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.zones.list(Hand, A).len(), 2);
    assert_eq!(s.st.zones.list(Graveyard, A).len(), 3);
    assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 1);
}
#[test]
fn cr_107_3_a_spell_reads_the_number_used_for_its_subtype_payment() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Cold Night");
    sc.card(A, Battlefield, "Swamp");
    let mut s = Script::new(sc.build());
    s.cast("Test Cold Night")
        .x(2)
        .pay()
        .respond(Response::Pick(vec![0, 1]))
        .keep_graveyard_order()
        .pass_all();
    assert_eq!(s.st.player(A).life, 22);
}
#[test]
fn cr_608_2h_a_countered_original_still_has_a_copy() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Wake Song");
    sc.card(B, Hand, "Test Silence the Choir");
    let mut s = Script::new(sc.build());
    s.cast("Test Wake Song")
        .x(1)
        .pay()
        .respond(Response::Pick(vec![0]));
    let spell = s.st.stack[0].id;
    s.pass()
        .cast("Test Silence the Choir")
        .target_object(spell)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(!s.st.objects.contains_key(&spell));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.pass_all();
        assert_eq!(game.st.stack.len(), 1);
        assert_ne!(game.st.stack[0].id, spell);
        assert_eq!(game.count(|e| matches!(e, Event::CopiedOnStack { .. })), 1);
        game.pass_all();
        assert!(game.st.stack.is_empty());
        assert_eq!(game.st.zones.list(Hand, A).len(), 1);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
    assert_eq!(s.st.zones.list(Graveyard, A).len(), 3);
}
#[test]
fn mismatched_or_multiple_announcements_fail_closed() {
    for bad in [
        SPELL.replace("Sac<X/Creature>", "Sac<X/Spirit>"),
        SPELL.replace("Amount$ X", "Amount$ 2"),
        SPELL.replace("Amount$ X", "Amount$ X | MayChooseTarget$ True"),
        SPELL.replace("Count$xPaid", "Count$Valid Creature.YouCtrl"),
        SPELL.replace("Sac<X/Creature>", "Sac<X/Creature> PayLife<1>"),
        SPELL.replace("Sac<X/Creature>", "Discard<X/Card/card>"),
        SPELL.replace("CastSA>Count$xPaid", "CastSA>Count$xPaid.2"),
        DRAIN
            .replace("ManaCost:B", "ManaCost:X B")
            .replace("Cost$ B", "Cost$ X B"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

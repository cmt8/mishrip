//! D-1659. A unit of mana carrying a spell-or-ability copy trigger.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    mana::ManaType::{Blue, Green},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LENS: &str = "Name:Test Moon Lens\nManaCost:2\nTypes:Artifact\n\
 A:AB$ Mana | Cost$ T | Produced$ U | TriggersWhenSpent$ After | SpellDescription$ Text.\n\
 SVar:After:Mode$ SpellAbilityCast | ValidActivatingPlayer$ You | ValidSA$ Spell,Activated | Execute$ Double | TriggerDescription$ Text.\n\
 SVar:Double:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True\nOracle:{T}: Add {U}. When you spend this mana to cast a spell or activate an ability, copy it. You may choose new targets for the copy.";
const HORN: &str = "Name:Test Moon Horn\nManaCost:2\nTypes:Artifact\n\
 A:AB$ GainLife | Cost$ U T | ValidTgts$ Player | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str =
    "Name:Test Moon Gift\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
const HUSH: &str = "Name:Test Moon Hush\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target activated ability.";
const LEAF: &str = "Name:Test Moon Leaf\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ U T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LENS, HORN, GIFT, HUSH, LEAF], &[]),
        1659,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Test Moon Lens", "Test Moon Horn"]);
    sc.cards(A, Hand, &["Test Moon Gift", "Test Moon Hush"]);
    sc
}

#[test]
fn ordinary_spell_creates_exactly_one_copy() {
    let mut s = Script::new(scene().build());
    let words =
        rules_text(s.st.card_def(s.find(A, Battlefield, "Test Moon Lens").unwrap())).join(" ");
    assert!(
        words.contains("cast a spell or activate an ability") && words.contains("new targets"),
        "{words}"
    );
    s.cast("Test Moon Gift").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 48);
    assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 1);
}

#[test]
fn retarget_the_paid_activation_even_if_it_has_been_countered() {
    for counter in [true, false] {
        let mut s = Script::new(scene().build());
        s.activate("Test Moon Horn").target_player(A).pay();
        assert_eq!(s.st.stack.len(), 2);
        let id = s.st.stack[0].id;
        if counter {
            s.cast("Test Moon Hush").target_object(id).pay().pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all().target_player(B).pass_all();
            if !counter {
                g.pass_all();
            }
            assert_eq!(g.st.player(B).life, 43);
            assert_eq!(g.st.player(A).life, if counter { 40 } else { 43 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn the_spender_can_keep_the_delayed_trigger_for_a_later_spell() {
    for spend in [true, false] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Island");
        let mut s = Script::new(sc.build());
        s.tap("Island", Blue)
            .tap("Test Moon Lens", Blue)
            .activate("Test Moon Horn")
            .target_player(A);
        assert_eq!(s.kind(), ChoiceKind::SpendMana { mana: Blue });
        assert!(matches!(
            s.options(),
            [
                OptionDesc::PoolMana { ability: None, .. },
                OptionDesc::PoolMana {
                    ability: Some(_),
                    ..
                }
            ]
        ));
        s.respond(Response::Allocate(if spend {
            vec![0, 1]
        } else {
            vec![1, 0]
        }));
        assert_eq!(s.st.stack.len(), 1 + usize::from(spend));
        assert_eq!(s.st.player(A).rider_mana.len(), usize::from(!spend));
    }
}

#[test]
fn mana_activations_leave_no_stack_object_to_copy() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Moon Leaf");
    let mut s = Script::new(sc.build());
    s.tap("Test Moon Lens", Blue).tap("Test Moon Leaf", Green);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).mana_pool.amounts[Green.index()], 1);
}

#[test]
fn unsupported_scope_or_extra_instructions_are_rejected() {
    for bad in [
        LENS.replace("Spell,Activated", "Spell,Triggered"),
        LENS.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        LENS.replace("MayChooseTarget$ True", "MayChooseTarget$ False"),
        LENS.replace("MayChooseTarget$ True", "MayChooseTarget$ True | Amount$ 2"),
        LENS.replace("ValidSA$", "ValidCard$ Artifact | ValidSA$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

//! D-264. Invented cards. See docs/rules-notes/d264-decayed.md.
use card_model::{CounterKind, Keyword};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DUST: &str =
    "Name:Test Dust\nManaCost:0\nTypes:Creature Spirit\nPT:3/3\nK:Decayed\nOracle:Decayed";
const BODY: &str = "Name:Test Body\nManaCost:0\nTypes:Creature Human\nPT:2/2\nOracle:Text.";
const ERASE: &str = "Name:Test Erase\nManaCost:0\nTypes:Instant\n\
    A:SP$ Animate | ValidTgts$ Creature.withDecayed | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const GIVE: &str = "Name:Test Dusting\nManaCost:0\nTypes:Instant\n\
    A:SP$ Pump | ValidTgts$ Creature.withoutDecayed | KW$ Decayed | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Take\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: &str = "Name:Test Shade Token\nManaCost:no cost\nColors:black\nTypes:Creature Shade\nPT:2/2\nK:Decayed\nOracle:Decayed";
const RUSH: &str = "Name:Test Rush\nManaCost:0\nTypes:Instant\n\
    A:SP$ Token | TokenScript$ b_2_2_test_shade | TokenAttacking$ True | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[DUST, BODY, ERASE, GIVE, TAKE, RUSH],
            &[("b_2_2_test_shade", TOKEN)],
        ),
        264,
    );
    for seat in [A, B] {
        sc.library(seat, "Forest", 20);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}

fn declare(s: &mut Script) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
}

fn end_combat(s: &mut Script) {
    for _ in 0..50 {
        if s.st.turn.step == Step::EndOfCombat && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            ChoiceKind::OrderTriggers => {
                s.respond(Response::Order((0..s.options().len()).collect()))
            }
            ChoiceKind::Priority => s.pass(),
            x => panic!("unexpected {x:?}"),
        };
    }
    panic!("missed end of combat");
}

fn reload(s: &mut Script) {
    let hash = s.st.state_hash();
    s.st = harness::load_json(&harness::save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), hash);
}

#[test]
fn cr_702_147a_two_stack_objects_and_losing_the_keyword_after_declaration() {
    let mut sc = setup();
    let dust = sc.card(A, Zone::Battlefield, "Test Dust");
    sc.card(A, Zone::Hand, "Test Erase");
    let mut s = Script::new(sc.build());
    declare(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    reload(&mut s);
    s.cast("Test Erase").target_object(dust).pay().pass_all();
    assert!(!engine_core::layers::chars(&s.st, dust).has(Keyword::Decayed));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    reload(&mut s);
    end_combat(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(s.st.object(dust).zone, Zone::Battlefield);
    reload(&mut s);
    s.pass_all();
    assert!(s.find(A, Zone::Graveyard, "Test Dust").is_some());
}

#[test]
fn cr_509_1b_cannot_block_depends_on_current_keywords() {
    let mut sc = setup();
    sc.card(A, Zone::Battlefield, "Test Body");
    let printed = sc.card(B, Zone::Battlefield, "Test Dust");
    let given = sc.card(B, Zone::Battlefield, "Test Body");
    let marked = sc.card(B, Zone::Battlefield, "Test Body");
    sc.counters(
        marked,
        CounterKind::of_keyword(Keyword::Decayed).unwrap(),
        1,
    );
    sc.cards(A, Zone::Hand, &["Test Erase", "Test Dusting"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Erase").target_object(printed).pay().pass_all();
    s.cast("Test Dusting").target_object(given).pay().pass_all();
    declare(&mut s);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
    let can_block = |id| s.has(|_, o| matches!(o,OptionDesc::Block{blocker,..} if *blocker==id));
    assert!(can_block(printed));
    assert!(!can_block(given));
    assert!(!can_block(marked));
}

#[test]
fn cr_701_21a_old_controller_cannot_sacrifice_a_stolen_attacker() {
    let mut sc = setup();
    let body = sc.card(A, Zone::Battlefield, "Test Body");
    sc.card(A, Zone::Hand, "Test Dusting");
    sc.card(B, Zone::Hand, "Test Take");
    let mut s = Script::new(sc.build());
    s.cast("Test Dusting").target_object(body).pay().pass_all();
    declare(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    end_combat(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    s.pass()
        .cast("Test Take")
        .target_object(body)
        .pay()
        .pass_all();
    s.pass_all();
    assert_eq!(s.st.object(body).zone, Zone::Battlefield);
    assert_eq!(engine_core::layers::controller_of(&s.st, body), B);
}

#[test]
fn cr_122_1b_each_decayed_counter_supplies_an_attack_trigger() {
    let mut sc = setup();
    let body = sc.card(A, Zone::Battlefield, "Test Body");
    sc.counters(body, CounterKind::of_keyword(Keyword::Decayed).unwrap(), 2);
    let mut s = Script::new(sc.build());
    declare(&mut s);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.stack.len(), 2);
    end_combat(&mut s);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert!(s.find(A, Zone::Graveyard, "Test Body").is_some());
}

#[test]
fn cr_508_4_decayed_token_entering_attacking_was_not_declared() {
    let mut sc = setup();
    sc.card(A, Zone::Battlefield, "Test Body");
    sc.card(A, Zone::Hand, "Test Rush");
    let mut s = Script::new(sc.build());
    declare(&mut s);
    s.cast("Test Rush").pay().pass_all();
    if matches!(s.kind(), ChoiceKind::ChooseDefender { .. }) {
        s.respond(Response::Pick(vec![0]));
    }
    end_combat(&mut s);
    assert_eq!(s.st.player(B).life, 36);
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Zone::Battlefield, "Test Shade Token").is_some());
}

#[test]
fn forge_decayed_requires_exact_keyword_and_recognized_counter() {
    let marked = "Name:Test Dust\nManaCost:1\nTypes:Creature Spirit\nPT:2/2\nK:etbCounter:Decayed:1\nOracle:Text.";
    assert!(forge_test_blockers(marked).is_empty());
    assert!(!forge_test_blockers(&marked.replace("Decayed", "Exalted")).is_empty());
    assert!(!forge_test_blockers(&DUST.replace("K:Decayed", "K:Decayed:2")).is_empty());
    assert!(!forge_test_blockers(&GIVE.replace("withoutDecayed", "withoutDecay")).is_empty());
}

#[test]
fn cr_603_10a_death_trigger_sees_decayed_as_the_creature_left() {
    let watch = "Name:Test Watch\nManaCost:0\nTypes:Enchantment\n\
        T:Mode$ ChangesZone | ValidCard$ Creature.YouCtrl+withoutDecayed | Origin$ Battlefield | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
        SVar:Reward:DB$ GainLife | Defined$ You | LifeAmount$ 1\nOracle:Text.";
    for remove in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[watch, DUST, ERASE], &[]),
            264,
        );
        sc.turn(A, Step::BeginningOfCombat);
        sc.card(A, Zone::Battlefield, "Test Watch");
        let dust = sc.card(A, Zone::Battlefield, "Test Dust");
        sc.card(A, Zone::Hand, "Test Erase");
        let mut s = Script::new(sc.build());
        declare(&mut s);
        end_combat(&mut s);
        if remove {
            s.cast("Test Erase").target_object(dust).pay().pass_all();
        }
        s.pass_all();
        assert!(s.find(A, Zone::Graveyard, "Test Dust").is_some());
        assert_eq!(s.st.stack.len(), usize::from(remove));
    }
}

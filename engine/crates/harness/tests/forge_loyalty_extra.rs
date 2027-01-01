//! D-954. See docs/rules-notes/d954-loyalty-extra.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Marsh Drum";
const FIRST: &str = "Test Marsh Dreamer";
const OTHER: &str = "Test Marsh Historian";
const DRUM: &str = "Name:Test Marsh Drum\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ End of Turn | CheckSVar$ X | SVarCompare$ EQ0 | ValidPlayer$ You | Execute$ Drain | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Drain:DB$ LoseLife | Defined$ You | LifeAmount$ 1\n\
 A:AB$ Effect | Cost$ T | StaticAbilities$ More | SpellDescription$ Text.\n\
 SVar:More:Mode$ NumLoyaltyAct | ValidCard$ Planeswalker.YouCtrl | Additional$ 1 | Description$ Text.\n\
 SVar:X:Count$ThisTurnActivated_Activated.Loyalty+Planeswalker+YouCtrl\nOracle:Text.";
const DREAMER: &str = "Name:Test Marsh Dreamer\nManaCost:0\nTypes:Planeswalker Dreamer\nLoyalty:3\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const HISTORIAN: &str = "Name:Test Marsh Historian\nManaCost:0\nTypes:Planeswalker Historian\nLoyalty:2\n\
 S:Mode$ CastWithFlash | ValidCard$ Card.Self | ValidSA$ Activated.Loyalty | Caster$ You | Description$ Text.\n\
 A:AB$ GainLife | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TWICE: &str = "Name:Test Marsh Charm\nManaCost:0\nTypes:Enchantment\nS:Mode$ NumLoyaltyAct | ValidCard$ Planeswalker.YouCtrl | Twice$ True | Description$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Marsh Echo\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Marsh Raid\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[DRUM, DREAMER, HISTORIAN, TWICE, BREAK, STEAL], &[]),
        954,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}
fn walker(sc: &mut Scenario, p: PlayerId, name: &str) -> ObjectId {
    let id = sc.card(p, Battlefield, name);
    sc.counters(id, CounterKind::LOYALTY, 3);
    id
}
fn can(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}

#[test]
fn cr_611_2c_independent_permissions_apply_to_later_arrivals_even_without_the_source() {
    let mut sc = setup();
    let drum = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Marsh Echo");
    sc.card(A, Hand, FIRST);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(drum)).join(" ");
    assert!(
        text.contains("if you didn't activate a loyalty ability of a planeswalker this turn")
            && !text.contains("this turn this turn")
            && text.contains("one additional time"),
        "{text}"
    );
    s.activate(NAME).pass_all().activate(NAME).pass_all();
    s.cast("Test Marsh Echo").target_object(drum).pass_all();
    s.cast(FIRST).pass_all();
    let id = s.find(A, Battlefield, FIRST).unwrap();
    s.activate(FIRST);
    assert!(!can(&s, id));
    s.pass_all().activate(FIRST).pass_all();
    assert!(can(&s, id));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.activate(FIRST).pass_all();
        assert!(!can(g, id));
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::End);
        assert!(g.st.stack.is_empty());
        g.pass_all();
        assert!(g.st.player(A).planeswalker_activations.is_empty());
        assert!(g.st.loyalty_activated.is_empty());
        assert!(g.st.lasting.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_609_4_using_a_twice_permission_does_not_spend_the_extra_activation() {
    for remove in [true, false] {
        let mut sc = setup();
        sc.card(A, Battlefield, NAME);
        let grant = sc.card(A, Battlefield, "Test Marsh Charm");
        sc.card(A, Hand, "Test Marsh Echo");
        let id = walker(&mut sc, A, FIRST);
        let mut s = Script::new(sc.build());
        s.activate(FIRST).pass_all().activate(FIRST).pass_all();
        assert!(!can(&s, id));
        if remove {
            s.cast("Test Marsh Echo").target_object(grant).pass_all();
        }
        s.activate(NAME).pass_all().activate(FIRST).pass_all();
        assert!(!can(&s, id));
    }
}
#[test]
fn cr_603_4_intervening_condition_checks_again_on_resolution() {
    for respond in [false, true] {
        let mut sc = setup();
        sc.card(A, Battlefield, NAME);
        walker(&mut sc, A, OTHER);
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        let before = s.st.player(A).life;
        if respond {
            s.activate(OTHER).pass_all();
        }
        s.pass_all();
        assert_eq!(
            s.st.player(A).life,
            if respond { before + 1 } else { before - 1 }
        );
    }
}

#[test]
fn cr_606_3_remember_the_activating_player_after_the_planeswalker_leaves() {
    for p in [A, B] {
        let mut sc = setup();
        let id = walker(&mut sc, p, OTHER);
        sc.card(A, Hand, "Test Marsh Echo");
        sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        if p == B {
            s.pass();
        }
        s.activate(OTHER).pass_all();
        s.cast("Test Marsh Echo").target_object(id).pass_all();
        s.cast(NAME).pass_all().pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        assert_eq!(s.st.stack.len(), usize::from(p == B));
    }
}

#[test]
fn cr_609_4_an_opponents_extra_activation_does_not_consume_yours() {
    let mut sc = setup();
    sc.card(A, Battlefield, NAME);
    sc.card(B, Battlefield, NAME);
    let id = walker(&mut sc, B, OTHER);
    sc.card(A, Hand, "Test Marsh Raid");
    let mut s = Script::new(sc.build());
    s.activate(NAME).pass_all();
    s.pass().activate(NAME).pass_all();
    s.pass()
        .activate(OTHER)
        .activate(OTHER)
        .pass_all()
        .pass_all();
    s.cast("Test Marsh Raid").target_object(id).pass_all();
    assert!(can(&s, id));
    s.activate(OTHER).pass_all();
    assert!(!can(&s, id));
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn cr_611_2c_a_temporary_twice_permission_is_not_an_additional_activation() {
    for own in [false, true] {
        let permit = if own {
            "Card.EffectSource"
        } else {
            "Planeswalker.YouCtrl"
        };
        let text = format!(
            "Name:Test Marsh Chant\nManaCost:2\nTypes:Planeswalker Chanter\nLoyalty:3\n\
 A:AB$ Effect | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | StaticAbilities$ More | SpellDescription$ Text.\n\
 SVar:More:Mode$ NumLoyaltyAct | ValidCard$ {permit} | Twice$ True | Description$ Text.\nOracle:Text."
        );
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&text, DREAMER], &[]),
            955,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        let id = walker(&mut sc, A, "Test Marsh Chant");
        let other = walker(&mut sc, A, FIRST);
        let mut s = Script::new(sc.build());
        let rules = rules_text(s.st.card_def(id)).join(" ");
        assert!(rules.contains("twice this turn"), "{rules}");
        s.activate("Test Marsh Chant")
            .pass_all()
            .activate("Test Marsh Chant")
            .pass_all();
        assert!(!can(&s, id));
        s.activate(FIRST).pass_all();
        assert_eq!(can(&s, other), !own);
    }
}

#[test]
fn unsupported_scopes_and_histories_do_not_widen() {
    for bad in [
        DRUM.replace("Planeswalker.YouCtrl", "Planeswalker.OppCtrl"),
        DRUM.replace("Additional$ 1", "Additional$ 0"),
        DRUM.replace("Additional$ 1", "Additional$ 2 | OnlySourceAbs$ True"),
        DRUM.replace(
            "StaticAbilities$ More",
            "StaticAbilities$ More | Duration$ Permanent",
        ),
        DRUM.replace("Loyalty+Planeswalker+YouCtrl", "Loyalty+YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

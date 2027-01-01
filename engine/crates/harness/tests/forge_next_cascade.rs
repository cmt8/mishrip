//! D-1843. A targeted mana-producing activation grants one instance
//! of cascade to the recipient's next spell, irrespective of payment.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    mana::ManaType::Red,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GIFT: &str = "Name:Test Glowing Thread\nManaCost:2\nTypes:Enchantment Aura\nK:Enchant:Artifact,Land:artifact or land\n\
 S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Permanent | AddAbility$ Relay | Description$ Text.\n\
 SVar:Relay:AB$ Mana | Cost$ T | Defined$ Targeted | ValidTgts$ Player | Produced$ Any | Amount$ 2 | SubAbility$ Then | SpellDescription$ Text.\n\
 SVar:Then:DB$ Effect | StaticAbilities$ Wave | EffectOwner$ Targeted | ForgetOnCast$ Card.YouCtrl\n\
 SVar:Wave:Mode$ Continuous | Affected$ Card.YouCtrl | AffectedZone$ Stack | AddKeyword$ Cascade | Description$ Text.\nOracle:Text.";
const ROCK: &str = "Name:Test Glow Rock\nManaCost:2\nTypes:Artifact\nOracle:";
const KEY: &str = "Name:Test Glow Key\nManaCost:1\nTypes:Artifact\nOracle:";
const ZERO: &str = "Name:Test Glow Spark\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const ONE: &str = "Name:Test Glow Beam\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Glow Burst\nManaCost:2\nTypes:Instant\nK:Cascade\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Cascade";
const REMOVE: &str = "Name:Test Glow Dusk\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GIFT, ROCK, KEY, ZERO, ONE, DOUBLE, REMOVE], &[]),
        1843,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
        sc.card(p, Library, "Test Glow Spark");
        sc.cards(
            p,
            Hand,
            &["Test Glow Spark", "Test Glow Beam", "Test Glow Burst"],
        );
    }
    let aura = sc.card(A, Battlefield, "Test Glowing Thread");
    let rock = sc.card(A, Battlefield, "Test Glow Rock");
    sc.attach(aura, rock);
    (sc, rock, aura)
}
fn grant(s: &mut Script, source: &str, who: PlayerId) {
    s.activate(source).target_player(who).pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.who(), who);
    s.pick("red", |_, o| *o == OptionDesc::Mana { mana: Red });
}
#[test]
fn only_the_recipient_gets_the_next_cast_and_cascade_does_not_recur() {
    let (mut sc, rock, aura) = scene();
    sc.card(A, Hand, "Test Glow Dusk");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(aura)).join(" ");
    assert!(
        text.contains("cascade") && text.contains("that player"),
        "{text}"
    );
    grant(&mut s, "Test Glow Rock", B);
    assert_eq!(s.st.player(B).mana_pool.amounts[Red.index()], 2);
    s.cast("Test Glow Dusk").target_object(rock).pass_all();
    assert!(!s.st.still_there(rock));
    for viewer in [A, B] {
        assert_eq!(player_view(&s.st, viewer).players[1].next_cascades, 1);
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass().cast("Test Glow Beam").pay();
        assert_eq!(g.st.stack.len(), 2);
        assert_eq!(player_view(&g.st, A).players[1].next_cascades, 0);
        g.pass_all();
        assert!(matches!(g.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(g.who(), B);
        assert!(player_view(&g.st, A).decision.is_none());
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all().pass_all();
        assert_eq!(g.st.player(B).life, 45);
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn one_zero_cost_spell_consumes_the_grant_without_spending_any_mana() {
    let (sc, _, _) = scene();
    let mut s = Script::new(sc.build());
    grant(&mut s, "Test Glow Rock", A);
    s.cast("Test Glow Spark");
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], 2);
    assert_eq!(player_view(&s.st, A).players[0].next_cascades, 0);
}
#[test]
fn two_grants_and_one_printed_instance_give_three_triggers() {
    let (mut sc, _, _) = scene();
    let key = sc.card(A, Battlefield, "Test Glow Key");
    let thread = sc.card(A, Battlefield, "Test Glowing Thread");
    sc.attach(thread, key);
    let mut s = Script::new(sc.build());
    grant(&mut s, "Test Glow Rock", A);
    grant(&mut s, "Test Glow Key", A);
    assert_eq!(player_view(&s.st, B).players[0].next_cascades, 2);
    s.cast("Test Glow Burst").pay();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1, 2]));
    }
    assert_eq!(s.st.stack.len(), 4);
}
#[test]
fn a_grant_expires_at_cleanup_even_if_the_recipient_has_not_cast() {
    let (mut sc, _, _) = scene();
    sc.turn(A, Step::End);
    let mut s = Script::new(sc.build());
    grant(&mut s, "Test Glow Rock", B);
    s.pass_all();
    assert_eq!(s.st.turn.active, B);
    assert_eq!(player_view(&s.st, B).players[1].next_cascades, 0);
    s.cast("Test Glow Spark");
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn reject_mismatched_owners_filters_and_durations() {
    for bad in [
        GIFT.replace("EffectOwner$ Targeted", "EffectOwner$ You"),
        GIFT.replace("Card.YouCtrl", "Creature.YouCtrl"),
        GIFT.replace("AffectedZone$ Stack", "AffectedZone$ Hand"),
        GIFT.replace(
            "AddKeyword$ Cascade",
            "AddKeyword$ Cascade | CheckSVar$ Missing",
        ),
        GIFT.replace("DB$ Effect", "DB$ Effect | Duration$ Permanent"),
        GIFT.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

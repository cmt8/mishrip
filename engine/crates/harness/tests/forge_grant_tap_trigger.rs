//! D-783. The permanent receives the trigger and deals the damage.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Primitive, Response,
    layers::chars,
    mana::ManaType::Red,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sudden Spikes";
const SPELL: &str = "Name:Test Sudden Spikes\nManaCost:0\nTypes:Instant\nK:Split second\n\
A:SP$ Untap | ValidTgts$ Creature | SubAbility$ Grant | SpellDescription$ Text.\n\
SVar:Grant:DB$ Effect | RememberObjects$ Targeted | StaticAbilities$ Gift\n\
SVar:Gift:Mode$ Continuous | AddKeyword$ Hexproof & Reach | AddTrigger$ Ready | Affected$ Card.IsRemembered | Description$ Text.\n\
SVar:Ready:Mode$ Taps | ValidCard$ Card.Self | Execute$ Hit | TriggerDescription$ Text.\n\
SVar:Hit:DB$ DealDamage | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | AILogic$ PowerDmg | NumDmg$ X | DamageSource$ Self\n\
SVar:X:Count$CardPower\nOracle:Split second\\nText.";
const HOST: &str = "Name:Test Saffron Archer\nManaCost:1\nTypes:Creature Elf Archer\nPT:2/2\nK:Lifelink\nA:AB$ Mana | Cost$ T | Produced$ R | SpellDescription$ Text.\nOracle:Lifelink\\nText.";
const BEAR: &str = "Name:Test Alpine Bear\nManaCost:3\nTypes:Creature Bear\nPT:2/6\nOracle:";
const PUMP: &str = "Name:Test Raise Bow\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ 2 | NumDef$ 0 | SpellDescription$ Text.\nOracle:Text.";
fn setup(tapped: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, HOST, BEAR, PUMP], &[]),
        783,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    let host = sc.card(B, Battlefield, "Test Saffron Archer");
    if tapped {
        sc.tapped(host);
    }
    let bear = sc.card(A, Battlefield, "Test Alpine Bear");
    sc.card(A, Hand, NAME);
    sc.card(B, Hand, "Test Raise Bow");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    for word in [
        "hexproof",
        "reach",
        "until end of turn",
        "becomes tapped",
        "up to one target creature",
        "power",
    ] {
        assert!(text.to_lowercase().contains(word), "{word}: {text}");
    }
    s.cast(NAME).target_object(host).pass_all();
    assert!(!s.st.object(host).tapped);
    let c = chars(&s.st, host);
    assert!(c.has(Keyword::Hexproof) && c.has(Keyword::Reach));
    assert!(!chars(&s.st, bear).has(Keyword::Reach));
    s.pass().tap("Test Saffron Archer", Red);
    assert_eq!(s.who(), B);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert!(player_view(&s.st, A).decision.is_none());
    (s, host, bear)
}
#[test]
fn controller_of_opposing_creature_chooses_target_and_gets_lifelink_at_current_power() {
    let (mut s, host, bear) = setup(true);
    let mut loaded = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut loaded] {
        game.target_object(bear);
        if game.who() == A {
            game.pass();
        }
        game.cast("Test Raise Bow")
            .target_object(host)
            .pass_all()
            .pass_all();
        assert_eq!(game.st.player(B).life, 44);
        assert_eq!(game.st.object(bear).damage_marked, 4);
        assert_eq!(
            game.count(
                |e| matches!(e,Event::DamageDealt{source,amount:4,combat:false,..}if *source==host)
            ),
            1
        );
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn zero_targets_and_cleanup_after_an_already_untapped_creature_gains_the_ability() {
    let (mut s, host, bear) = setup(false);
    s.respond(Response::Pick(Vec::new())).pass_all();
    assert_eq!(s.st.object(bear).damage_marked, 0);
    for _ in 0..18 {
        if s.st.turn.active == B && s.st.turn.step == Step::Upkeep {
            break;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(!chars(&s.st, host).has(Keyword::Reach));
    s.tap("Test Saffron Archer", Red);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}
#[test]
fn unrecognized_grants_source_names_and_other_durations_remain_blocked() {
    assert!(forge_test_blockers(SPELL).is_empty());
    for bad in [
        SPELL.replace("DamageSource$ Self", "DamageSource$ Unknown"),
        SPELL.replace("AddTrigger$ Ready", "AddTrigger$ Missing"),
        SPELL.replace("AddTrigger$ Ready", "AddTrigger$ Ready | Extra$ True"),
        SPELL.replace(
            "RememberObjects$ Targeted",
            "RememberObjects$ Targeted | Duration$ Permanent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

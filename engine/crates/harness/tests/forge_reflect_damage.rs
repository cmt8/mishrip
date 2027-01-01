//! D-491. Invented scripts for docs/rules-notes/d491-choose-damage-source.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, client::Seat,
    events::DamageTarget, seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MIRROR: &str = "Name:Test Mirrored Window\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChooseSource | Choices$ Card,Emblem | SubAbility$ Grant | SpellDescription$ Text.\n\
 SVar:Grant:DB$ Effect | ReplacementEffects$ Protect | ConditionDefined$ ChosenCard | ConditionPresent$ Card,Emblem\n\
 SVar:Protect:Event$ DamageDone | ValidSource$ Card.ChosenCardStrict,Emblem.ChosenCard | ValidTarget$ You | ReplaceWith$ Answer | PreventionEffect$ True | Description$ Text.\n\
 SVar:Answer:DB$ DealDamage | Defined$ ChosenCardController | DamageSource$ EffectSource | NumDmg$ Amount | SubAbility$ End\n\
 SVar:End:DB$ ChangeZone | Defined$ Self | Origin$ Command | Destination$ Exile\n\
 SVar:Amount:ReplaceCount$DamageAmount\nOracle:Text.";
const LANTERN: &str = "Name:Test Lantern\nManaCost:0\nTypes:Artifact\n\
 A:AB$ DealDamage | Cost$ 1 | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const CHIME: &str = "Name:Test Chime\nManaCost:0\nTypes:Artifact\n\
 A:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Any | NumDmg$ 4 | SpellDescription$ Text.\nOracle:Text.";
const BOLT: &str = "Name:Test Thunderfork\nManaCost:0\nTypes:Instant\n\
 A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const SHELL: &str = "Name:Test Glass Shield\nManaCost:0\nTypes:Instant\n\
 A:SP$ PreventDamage | ValidTgts$ Any | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WOLF: &str =
    "Name:Test Mist Wolf\nManaCost:0\nTypes:Creature Wolf\nPT:3/4\nK:Shroud\nOracle:Shroud";
const BOUNCE: &str = "Name:Test Open Door\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const NAME: &str = "Test Mirrored Window";
fn setup() -> Scenario {
    let law = "Name:Test Inevitable Dawn\nManaCost:0\nTypes:Enchantment\nS:Mode$ CantPreventDamage | Description$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[MIRROR, LANTERN, CHIME, BOLT, SHELL, WOLF, BOUNCE, law],
            &[],
        ),
        491,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &["Mountain"; 4]);
    sc.card(B, Hand, NAME);
    sc
}
fn reflect(s: &mut Script) -> ObjectId {
    s.pass().cast(NAME).pay();
    let spell = s.st.stack.last().unwrap().id;
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseDamageSource);
    assert_eq!(s.who(), B);
    assert!(seat_view(&s.st, Seat::Spectator).decision.is_none());
    spell
}
fn choose(s: &mut Script, name: &str) {
    s.pick(
        name,
        |_, o| matches!(o,OptionDesc::DamageDealer{label,..} if label.contains(name)),
    );
}
fn life(s: &Script) -> (i32, i32) {
    (s.st.player(A).life, s.st.player(B).life)
}
#[test]
fn cr_615_5_a_spell_is_chosen_and_the_return_damage_is_a_separate_event() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Thunderfork");
    sc.card(A, Hand, "Test Lantern");
    sc.card(A, Battlefield, "Test Mist Wolf");
    let mut s = Script::new(sc.build());
    s.cast("Test Thunderfork").target_player(B).pay();
    let mirror = reflect(&mut s);
    let offered = |name: &str| {
        s.has(|_, o| matches!(o,OptionDesc::DamageDealer{label,..} if label.contains(name)))
    };
    assert!(offered("Test Thunderfork") && offered("Mountain") && offered("Test Mist Wolf"));
    assert!(!offered("Test Lantern") && !offered("Forest"));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        choose(g, "Test Thunderfork");
        let shield = &seat_view(&g.st, Seat::Spectator).shields[0];
        assert_eq!(shield.reflection.as_ref().unwrap().chosen, g.st.stack[0].id);
        g.st = load_json(&save_json(&g.st)).unwrap();
        g.pass_all();
        assert_eq!(life(g), (17, 20));
        assert!(g.st.shields.is_empty());
        assert_eq!(g.count(|e|matches!(e,Event::DamageDealt{source,target:DamageTarget::Player(A),amount:3,combat:false} if *source==mirror)),1);
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::DamagePrevented {
                    target: DamageTarget::Player(B),
                    amount: 3
                }
            )),
            1
        );
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_609_7a_a_permanent_spell_is_followed_into_play_and_the_shield_is_used_once() {
    let mut sc = setup();
    sc.cards(A, Hand, &["Test Lantern", "Test Thunderfork"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Lantern").pay();
    reflect(&mut s);
    choose(&mut s, "Test Lantern");
    s.pass_all();
    let lantern = s.find(A, Battlefield, "Test Lantern").unwrap();
    assert_eq!(s.st.shields[0].reflection.as_ref().unwrap().chosen, lantern);
    s.cast("Test Thunderfork").target_player(B).pay().pass_all();
    s.activate("Test Lantern").target_player(A).pay().pass_all();
    assert_eq!(life(&s), (17, 17));
    assert_eq!(s.st.shields.len(), 1);
    s.activate("Test Lantern").target_player(B).pay().pass_all();
    assert_eq!(life(&s), (14, 17));
    s.activate("Test Lantern").target_player(B).pay().pass_all();
    assert_eq!(life(&s), (14, 14));
}
#[test]
fn cr_609_7a_choose_a_sacrificed_source_while_its_ability_is_on_the_stack() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Chime");
    let mut s = Script::new(sc.build());
    s.activate("Test Chime").target_player(B).pay();
    assert!(s.find(A, Graveyard, "Test Chime").is_some());
    reflect(&mut s);
    choose(&mut s, "Test Chime");
    s.pass_all();
    assert_eq!(life(&s), (16, 20));
}
#[test]
fn cr_616_1_the_affected_player_can_prevent_part_before_reflecting_the_rest() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Lantern");
    sc.card(B, Hand, "Test Glass Shield");
    let mut s = Script::new(sc.build());
    reflect(&mut s);
    choose(&mut s, "Test Lantern");
    s.pass()
        .cast("Test Glass Shield")
        .target_player(B)
        .pay()
        .pass_all();
    s.activate("Test Lantern").target_player(B).pay().pass_all();
    assert_eq!(s.who(), B);
    let first = s.st.shields[1].id;
    s.pick(
        "finite shield",
        |_, o| matches!(o,OptionDesc::Shield{id} if *id==first),
    );
    assert_eq!(life(&s), (19, 20));
    assert!(s.st.shields.is_empty());
}
#[test]
fn cr_400_7_a_new_permanent_is_not_covered_and_the_unused_shield_expires() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Lantern");
    sc.card(A, Hand, "Test Open Door");
    let mut s = Script::new(sc.build());
    reflect(&mut s);
    choose(&mut s, "Test Lantern");
    s.cast("Test Open Door")
        .target("Test Lantern")
        .pay()
        .pass_all();
    s.cast("Test Lantern").pay().pass_all();
    s.activate("Test Lantern").target_player(B).pay().pass_all();
    assert_eq!(life(&s), (20, 17));
    assert_eq!(s.st.shields.len(), 1);
    for _ in 0..60 {
        if s.st.turn.active == B {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.shields.is_empty());
}
#[test]
fn refuse_different_source_condition_recipient_and_expiry() {
    for bad in [
        MIRROR.replace("Choices$ Card,Emblem", "Choices$ Creature"),
        MIRROR.replace("ChosenCardStrict", "ChosenCard"),
        MIRROR.replace("ValidTarget$ You", "ValidTarget$ Opponent"),
        MIRROR.replace("EffectSource", "Self"),
        MIRROR.replace("Destination$ Exile", "Destination$ Hand"),
        MIRROR.replace("DamageAmount", "Other"),
        MIRROR.replace("ConditionDefined", "ConditionOther"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_510_2_a_whole_hit_and_finite_prevention_compete_across_simultaneous_attackers() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Golem");
    let wolf = sc.card(A, Battlefield, "Test Mist Wolf");
    sc.card(B, Hand, "Test Glass Shield");
    let mut s = Script::new(sc.build());
    reflect(&mut s);
    choose(&mut s, "Test Mist Wolf");
    s.pass()
        .cast("Test Glass Shield")
        .target_player(B)
        .pay()
        .pass_all();
    for _ in 0..36 {
        if s.kind() != ChoiceKind::Priority {
            break;
        }
        s.pass();
    }
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    while s.kind() == ChoiceKind::DeclareAttackers {
        s.pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        });
    }
    for _ in 0..20 {
        if s.kind() != ChoiceKind::Priority {
            break;
        }
        s.pass();
    }
    assert!(matches!(
        s.kind(),
        ChoiceKind::PreventDamage { shield: None, .. }
    ));
    assert_eq!(s.options().len(), 2);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("reflect wolf first",|_,o|matches!(o,OptionDesc::DamageSource{source,replacement:Some(_),..} if *source==wolf));
        assert_eq!(life(g), (17, 20));
        assert!(g.st.shields.is_empty());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_615_5_return_damage_can_itself_be_prevented_and_cannot_recurse() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Lantern");
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.activate("Test Lantern").target_player(B).pay();
    s.pass().cast(NAME).pay();
    // A can choose B's spell while it is still on the stack.
    s.pass().cast(NAME).pay().pass_all();
    assert_eq!(s.who(), A);
    let first = s.st.stack[1].id;
    choose(&mut s, &format!("(#{})", first.0));
    s.pass_all();
    choose(&mut s, "Test Lantern");
    s.pass_all();
    assert_eq!(life(&s), (20, 17));
    assert!(s.st.shields.is_empty());
    assert_eq!(
        s.count(|e| matches!(e, Event::DamagePrevented { amount: 3, .. })),
        2
    );
}
#[test]
fn cr_609_7a_face_up_command_cards_are_selectable() {
    let mut sc = setup();
    sc.commander(A, Command, "Test Mist Wolf");
    let mut s = Script::new(sc.build());
    reflect(&mut s);
    choose(&mut s, "Test Mist Wolf");
    assert_eq!(s.st.shields.len(), 1);
}

#[test]
fn cr_615_12_unpreventable_damage_does_not_reduce_the_shield_or_reflect() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Inevitable Dawn");
    sc.card(A, Battlefield, "Test Lantern");
    sc.card(A, Hand, "Test Open Door");
    let mut s = Script::new(sc.build());
    s.activate("Test Lantern").target_player(B).pay();
    reflect(&mut s);
    choose(&mut s, "Test Lantern");
    s.pass_all();
    assert_eq!(life(&s), (20, 17));
    assert_eq!(s.st.shields.len(), 1);
    assert_eq!(s.count(|e| matches!(e, Event::DamagePrevented { .. })), 0);
    s.cast("Test Open Door")
        .target("Test Inevitable Dawn")
        .pay()
        .pass_all();
    s.activate("Test Lantern").target_player(B).pay().pass_all();
    assert_eq!(life(&s), (17, 17));
    assert!(s.st.shields.is_empty());
}

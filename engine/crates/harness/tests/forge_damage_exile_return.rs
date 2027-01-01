//! D-2149. See docs/rules-notes/d2149-damage-exile-return.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Night Pilot";
const PILOT: &str = "Name:Test Night Pilot\nManaCost:0\nTypes:Creature Elf Scout\nPT:1/2\n\
 K:Ward:2\n\
 S:Mode$ Continuous | Affected$ Elf.YouCtrl+Other | AddKeyword$ Ward:2 | Description$ Text.\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Sail | TriggerDescription$ Text.\n\
 SVar:Sail:DB$ Effect | ValidTgts$ Creature.YouCtrl | RememberObjects$ Targeted | ExileOnMoved$ Battlefield | StaticAbilities$ Pass | Triggers$ Watch\n\
 SVar:Pass:Mode$ CantBlockBy | ValidAttacker$ Card.IsRemembered | Description$ Text.\n\
 SVar:Watch:Mode$ DamageDealtOnce | CombatDamage$ True | ValidSource$ Creature.IsRemembered | OptionalDecider$ You | Execute$ Away | TriggerDescription$ You may exile the rider. If you do, bring it back.\n\
 SVar:Away:DB$ ChangeZone | Defined$ Remembered | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Home\n\
 SVar:Home:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Target creature you control can't be blocked this turn. Whenever that creature deals combat damage this turn, you may recall it.";
const ELF: &str = "Name:Test Dawn Rider\nManaCost:1\nTypes:Creature Elf\nPT:1/1\nK:Double Strike\nOracle:Double strike";
const BEAR: &str = "Name:Test Dawn Bear\nManaCost:1\nTypes:Creature Bear\nPT:2/2\nOracle:";
const CALL: &str = "Name:Test Dawn Call\nManaCost:0\nTypes:Sorcery\nA:SP$ Token | TokenScript$ test_dawn_rat\nOracle:Text.";
const BOAT: (&str, &str) = (
    "test_dawn_rat",
    "Name:Test Dawn Rat\nManaCost:no cost\nColors:black\nTypes:Creature Rat\nPT:1/1\nOracle:",
);
const BOUNCE: &str = "Name:Test Sail Home\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand\nOracle:Text.";
const THEFT: &str = "Name:Test Sail Away\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature\nOracle:Text.";
const RIDER: &str = "Test Dawn Rider";
const PUP: &str = "Test Dawn Bear";
fn start(name: &str) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PILOT, ELF, BEAR, BOUNCE, THEFT, CALL], &[BOAT]),
        2149,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
        sc.card(p, Hand, "Test Sail Home");
    }
    let watched = sc.card(A, Battlefield, name);
    sc.counters(watched, CounterKind::PlusOne, 1);
    sc.card(B, Battlefield, PUP);
    sc.cards(B, Battlefield, &["Forest", "Forest"]);
    sc.card(B, Hand, "Test Sail Away");
    let caster = sc.card(A, Hand, NAME);
    let words = rules_text(sc.st.card_def(caster)).join(" ");
    assert!(
        words.contains("can't be blocked")
            && words.contains("combat damage")
            && words.contains("you may exile it")
            && !words.contains("Choose that creature"),
        "{words}"
    );
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().target_object(watched);
    (s, watched)
}
fn hit(s: &mut Script, watched: ObjectId) {
    for _ in 0..32 {
        match s.kind() {
            ChoiceKind::Priority if s.st.turn.step == Step::CombatDamage => {
                assert_eq!(s.st.stack.len(), 1);
                return;
            }
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers
                if s.has(
                    |_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==watched),
                ) =>
            {
                s.pick(
                    "send",
                    |_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==watched),
                )
            }
            ChoiceKind::DeclareAttackers => s.respond(Response::Pick(vec![])),
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("no combat damage")
}
#[test]
fn cr_603_7b_double_strike_allows_declining_then_accepting_after_source_leaves() {
    let (mut s, watched) = start(RIDER);
    s.cast("Test Sail Home").target(NAME).pass_all().pass_all();
    assert_eq!(s.st.delayed[0].objects, [watched]);
    hit(&mut s, watched);
    s.pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.st.player(B).life, 38);
    assert!(s.st.objects.contains_key(&watched));
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 36);
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pick("accept", |_, o| *o == OptionDesc::Accept);
        let new = g.find(A, Battlefield, RIDER).unwrap();
        assert_ne!(new, watched);
        assert!(!g.st.object(new).tapped);
        assert_eq!(g.st.object(new).counters_of(CounterKind::PlusOne), 0);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn cr_603_7e_the_original_controller_decides_and_the_owner_gets_it_back() {
    let (mut s, watched) = start(PUP);
    s.pass_all();
    hit(&mut s, watched);
    s.pass()
        .cast("Test Sail Away")
        .target_object(watched)
        .pass_all();
    assert_eq!(chars(&s.st, watched).controller, B);
    s.pass_all();
    assert_eq!(s.who(), A);
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
    let new = s.find(A, Battlefield, PUP).unwrap();
    assert_ne!(new, watched);
    assert_eq!(chars(&s.st, new).controller, A);
}
#[test]
fn cr_111_8_tokens_do_not_come_back() {
    let (mut s, watched) = start(BOAT.0);
    assert!(s.st.object(watched).is_token);
    s.pass_all();
    hit(&mut s, watched);
    s.pass_all().pick("exile", |_, o| *o == OptionDesc::Accept);
    assert!(s.st.zones.exile.is_empty());
    assert!(s.find(A, Battlefield, "Test Dawn Rat").is_none());
}
#[test]
fn cr_608_2b_and_d_a_departed_target_or_damage_source_cannot_be_exiled() {
    for after in [false, true] {
        let (mut s, watched) = start(PUP);
        if after {
            s.pass_all();
            hit(&mut s, watched);
        }
        s.cast("Test Sail Home")
            .target_object(watched)
            .pass_all()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.delayed.len(), usize::from(after));
        assert!(s.find(A, Hand, PUP).is_some());
    }
}
#[test]
fn cr_702_21_ward_already_triggered_survives_removing_its_source() {
    let (mut s, watched) = start(RIDER);
    s.pass_all()
        .pass()
        .cast("Test Sail Home")
        .target_object(watched);
    assert_eq!(s.st.stack.len(), 2);
    s.pass()
        .cast("Test Sail Home")
        .target(NAME)
        .pass_all()
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PayToSave { .. }));
    assert_eq!(s.who(), B);
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(s.find(A, Hand, NAME).is_some());
    assert!(s.st.objects.contains_key(&watched));
}
#[test]
fn the_same_watch_checks_kicker_before_listening_for_damage() {
    const ASSIST: &str = "Name:Test Bright Sail\nManaCost:0\nTypes:Instant\nK:Kicker:1\n\
 A:SP$ Pump | ValidTgts$ Creature | KW$ Flying | SubAbility$ Watch | SpellDescription$ Text.\n\
 SVar:Watch:DB$ Effect | Triggers$ Echo | RememberObjects$ Targeted | ExileOnMoved$ Battlefield | Condition$ Kicked | ConditionDescription$ If this was kicked,\n\
 SVar:Echo:Mode$ DamageDealtOnce | CombatDamage$ True | ValidSource$ Creature.IsRemembered | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | Defined$ You | LifeAmount$ N\nSVar:N:TriggerCount$DamageAmount\n\
 Oracle:Target creature gains flying until end of turn. Whenever that creature deals combat damage this turn, if this spell was kicked, gain that much life.";
    for paid in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[BEAR, ASSIST], &[]),
            2149,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 4);
        }
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Battlefield, "Forest");
        let id = sc.card(A, Battlefield, PUP);
        let spell = sc.card(A, Hand, "Test Bright Sail");
        let words = rules_text(sc.st.card_def(spell)).join(" ");
        assert!(
            words.contains("combat damage this turn, if this spell was kicked")
                && !words.contains("choose that creature"),
            "{words}"
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Bright Sail")
            .pick("kicker", |_, o| {
                if paid {
                    matches!(o, OptionDesc::PayCost { .. })
                } else {
                    *o == OptionDesc::Decline
                }
            })
            .target_object(id)
            .pay()
            .pass_all();
        assert_eq!(s.st.delayed.len(), usize::from(paid));
        if paid {
            hit(&mut s, id);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}
#[test]
fn reject_other_exile_return_shapes() {
    for extra in [
        " That creature deals 3 damage to any target.",
        " Whenever that creature deals combat damage this turn, you gain 1 life.",
    ] {
        assert!(
            forge_test_blockers(&format!("{PILOT}{extra}"))
                .iter()
                .any(|e| e == "oracle:that one deals damage")
        );
    }
    for bad in [
        PILOT.replace("CombatDamage$ True", "CombatDamage$ False"),
        PILOT.replace(
            "Defined$ Remembered | Origin$ Battlefield",
            "Defined$ Targeted | Origin$ Battlefield",
        ),
        PILOT.replace(
            "Destination$ Battlefield | Defined$ Remembered",
            "Destination$ Battlefield | GainControl$ True | Defined$ Remembered",
        ),
        PILOT.replace("RememberChanged$ True", "RememberChanged$ False"),
        PILOT.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

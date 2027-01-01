//! D-486. Damage to one target and any of up to two others.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    events::DamageTarget,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HARE: &str = "Name:Test Thunder Hare\nManaCost:2 R\nTypes:Creature Rabbit\nPT:2/3\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Strike | TriggerDescription$ Text.\n\
 SVar:Strike:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 5 | DamageMap$ True | SubAbility$ Other\n\
 SVar:Other:DB$ DealDamage | ValidTgts$ Any | TargetMin$ 0 | TargetMax$ 2 | TargetUnique$ True | NumDmg$ 2 | SubAbility$ End\n\
 SVar:End:DB$ DamageResolve\nOracle:Text.";
const FROG: &str = "Name:Test Thunder Frog\nManaCost:G\nTypes:Creature Frog\nPT:1/2\nOracle:Text.";
const BOUNCE: &str = "Name:Test Take Cover\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn attack() -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[HARE, FROG, BOUNCE], &[]),
        486,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let id = sc.card(A, Battlefield, "Test Thunder Hare");
    sc.card(B, Battlefield, "Test Thunder Frog");
    sc.card(A, Hand, "Test Take Cover");
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("5 damage to any target and 2 damage to each of up to two other targets"),
        "{text}"
    );
    s.pass_all().pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==B),
    );
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    assert!(s.decision().validate(&Response::Pick(vec![])).is_err());
    s
}

#[test]
fn cr_115_3_the_first_target_is_required_and_all_recipients_are_distinct() {
    for others in 0..=2 {
        let mut s = attack();
        s.target_player(B);
        assert!(!s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Player(p)} if *p==B)));
        if others > 0 {
            s.target_player(A);
            assert!(!s.has(|_, o| matches!(
                o,
                OptionDesc::Target {
                    target: Target::Player(_)
                }
            )));
        }
        if others == 2 {
            s.target("Test Thunder Frog");
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        assert_eq!(s.st.player(B).life, 15);
        assert_eq!(s.st.player(A).life, if others > 0 { 18 } else { 20 });
        assert_eq!(
            s.find(B, Battlefield, "Test Thunder Frog").is_some(),
            others < 2
        );
        assert_eq!(
            s.count(|e| matches!(e, Event::DamageDealt { .. })),
            1 + others
        );
    }
}
#[test]
fn cr_608_2b_never_promote_an_optional_recipient_after_target_loss() {
    for second in [true, false] {
        let mut s = attack();
        s.target("Test Thunder Frog");
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            if second {
                g.target_player(B);
            }
            g.respond(Response::Pick(vec![]));
            g.cast("Test Take Cover")
                .target("Test Thunder Frog")
                .pass_all()
                .pass_all();
            assert_eq!(g.st.player(B).life, if second { 18 } else { 20 });
            assert_eq!(g.count(|e|matches!(e,Event::DamageDealt{target:DamageTarget::Player(p),amount:2,..} if *p==B)),usize::from(second));
            assert_eq!(
                g.count(|e| matches!(e, Event::Fizzled { .. })),
                usize::from(!second)
            );
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn cr_113_7a_the_departed_source_still_deals_the_damage() {
    let mut s = attack();
    s.target_player(B)
        .target_player(A)
        .target("Test Thunder Frog");
    s.cast("Test Take Cover")
        .target("Test Thunder Hare")
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 15);
    assert_eq!(s.st.player(A).life, 18);
    assert!(s.find(B, Battlefield, "Test Thunder Frog").is_none());
}
#[test]
fn never_drop_restrictions_or_followup_instructions() {
    for bad in [
        HARE.replace("TargetUnique$ True", "TargetUnique$ False"),
        HARE.replace("TargetMin$ 0", "TargetMin$ 1"),
        HARE.replace("TargetMax$ 2", "TargetMax$ 3"),
        HARE.replace("DamageResolve", "DamageResolve | SubAbility$ Extra")
            + "\nSVar:Extra:DB$ Draw | NumCards$ 1",
        HARE.replace("NumDmg$ 2", "NumDmg$ X"),
        HARE.replace(
            "TargetUnique$ True",
            "TargetUnique$ True | DamageSource$ ParentTarget",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

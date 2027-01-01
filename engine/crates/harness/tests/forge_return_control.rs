//! D-617. See docs/rules-notes/d617-return-control.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::controller_of, player_view,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const REST: &str = "Name:Test Mist Guide\nManaCost:0\nTypes:Creature Fox\nPT:1/2\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Away | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Away:DB$ ChangeZone | ValidTgts$ Permanent.Other+YouCtrl | Origin$ Battlefield | Destination$ Exile | RememberTargets$ True | ForgetOtherTargets$ True | SubAbility$ Back\n\
 SVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield\n\
 Oracle:When Test Mist Guide enters, you may exile another target permanent you control, then return that card to the battlefield under its owner's control.";
const LATER: &str = "Name:Test Mist Knight\nManaCost:0\nTypes:Creature Knight\nPT:1/1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Choose | TriggerDescription$ Text.\n\
 SVar:Choose:DB$ Charm | Choices$ Life,Leave\n\
 SVar:Life:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\n\
 SVar:Leave:DB$ ChangeZone | ValidTgts$ Creature.YouOwn+Other | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Wait | SpellDescription$ Text.\n\
 SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Return | RememberObjects$ RememberedLKI | TriggerDescription$ Text. | SubAbility$ Done\n\
 SVar:Return:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ DelayTriggerRememberedLKI | GainControl$ True\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:When Test Mist Knight enters, choose one —\\n• You gain 1 life.\\n• Exile another target creature you own. Return it to the battlefield under your control at the beginning of the next end step.";
const RISE: &str = "Name:Test Mist Diver\nManaCost:0\nTypes:Creature Bird\nPT:2/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Rise | TriggerDescription$ Text.\n\
 SVar:Rise:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouCtrl | ChangeNum$ 1 | SubAbility$ Lose\n\
 SVar:Lose:DB$ LoseLife | Defined$ You | LifeAmount$ X\nSVar:X:Targeted$CardManaCost\n\
 Oracle:When Test Mist Diver enters, return target creature card from your graveyard to the battlefield. You lose life equal to that card's mana value.";
const FOX: &str = "Name:Test Mist Fox\nManaCost:2 G\nTypes:Creature Fox\nPT:2/3\nOracle:";
const TAKE: &str = "Name:Test Mist Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PET: &str = "Test Mist Fox";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[REST, LATER, RISE, FOX, TAKE, TRIAL, COPY, LEAVE], &[]),
        617,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
#[test]
fn the_owner_gets_back_a_permanent_that_another_player_controlled() {
    let mut sc = scene();
    let fox = sc.card(B, Battlefield, PET);
    sc.cards(A, Hand, &["Test Mist Loan", "Test Mist Guide"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Mist Loan").target_object(fox).pass_all();
    assert_eq!(controller_of(&s.st, fox), A);
    s.cast("Test Mist Guide")
        .pass_all()
        .target_object(fox)
        .pass_all();
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("return", |_, o| *o == OptionDesc::Accept);
        let card = g.find(B, Battlefield, PET).unwrap();
        assert_ne!(card, fox);
        assert_eq!(controller_of(&g.st, card), B);
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_owned_target_can_be_controlled_by_another_player() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, PET);
    let other = sc.card(B, Battlefield, PET);
    sc.card(B, Hand, "Test Mist Loan");
    let knight = sc.card(A, Hand, "Test Mist Knight");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(knight)).join(" ");
    assert!(text.contains("under your control"), "{text}");
    s.pass()
        .cast("Test Mist Loan")
        .target_object(fox)
        .pass_all();
    assert_eq!(controller_of(&s.st, fox), B);
    s.cast("Test Mist Knight").pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    s.respond(Response::Pick(vec![1]));
    assert!(!s.has(|_, o| *o
        == OptionDesc::Target {
            target: Target::Object(other)
        }));
    s.target_object(fox).pass_all();
    assert!(s.find(A, Exile, PET).is_some());
    assert_eq!(player_view(&s.st, B).delayed[0].controller, A);
    s.pass_all().pass_all();
    assert_eq!(
        controller_of(&s.st, s.find(A, Battlefield, PET).unwrap()),
        A
    );
}
#[test]
fn your_graveyard_restricts_the_target_and_supplies_the_life_loss() {
    let mut sc = scene();
    let fox = sc.card(A, Graveyard, PET);
    let other = sc.card(B, Graveyard, PET);
    sc.card(A, Hand, "Test Mist Diver");
    let mut s = Script::new(sc.build());
    s.cast("Test Mist Diver").pass_all();
    assert!(!s.has(|_, o| *o
        == OptionDesc::Target {
            target: Target::Object(other)
        }));
    s.target_object(fox).pass_all();
    assert_eq!(
        controller_of(&s.st, s.find(A, Battlefield, PET).unwrap()),
        A
    );
    assert_eq!(s.st.player(A).life, 37);
    assert_eq!(s.find(B, Graveyard, PET), Some(other));
}
#[test]
fn a_controller_mismatch_in_an_unreviewed_input_still_blocks() {
    for bad in [
        REST.replace(
            "Destination$ Battlefield\n",
            "Destination$ Battlefield | GainControl$ True\n",
        ),
        LATER.replace(" | GainControl$ True", ""),
        RISE.replace(" | ChangeNum$ 1", " | ChangeNum$ 1 | GainControl$ True"),
    ] {
        assert!(
            forge_test_blockers(&bad)
                .iter()
                .any(|b| b == "oracle:under your control"),
            "{bad}"
        );
    }
}
#[test]
fn a_mana_value_read_does_not_approve_other_graveyard_measurements() {
    for field in ["CardPower", "CardCounters.ALL"] {
        let bad = RISE.replace("Targeted$CardManaCost", &format!("Targeted${field}"));
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
// D-1258. CR 110.2a, 400.7, 701.54.
const TRIAL: &str = "Name:Test Mist Trial\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature.YouOwn | RememberTargets$ True | SubAbility$ Home | SpellDescription$ Text.\n\
 SVar:Home:DB$ ChangeZone | Defined$ Remembered | Destination$ Battlefield | Origin$ All | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Invite\n\
 SVar:Invite:DB$ RingTemptsYou\nOracle:Exile a target creature you own. Return it to the battlefield under your control. The Ring tempts you.";
const COPY: &str = "Name:Test Mist Image\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LEAVE: &str = "Name:Test Mist Departure\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const NAME: &str = "Test Mist Trial";
#[test]
fn choose_the_new_permanent_after_recovering_an_owned_creature() {
    let mut sc = scene();
    let mine = sc.card(A, Battlefield, PET);
    sc.card(A, Battlefield, "Test Mist Guide");
    let theirs = sc.card(B, Battlefield, PET);
    sc.card(B, Hand, "Test Mist Loan");
    let spell = sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("creature you own")
            && text.contains("under your control")
            && text.contains("Ring tempts you"),
        "{text}"
    );
    s.pass()
        .cast("Test Mist Loan")
        .target_object(mine)
        .pass_all();
    assert_eq!(controller_of(&s.st, mine), B);
    s.cast(NAME);
    assert!(!s.has(|_, o| *o
        == OptionDesc::Target {
            target: Target::Object(theirs)
        }));
    s.target_object(mine).pass_all();
    let id = s.find(A, Battlefield, PET).unwrap();
    assert_ne!(id, mine);
    assert_eq!(controller_of(&s.st, id), A);
    assert_eq!(s.kind(), ChoiceKind::ChooseRingBearer);
    assert_eq!(s.options().len(), 2);
    assert!(s.options().contains(&OptionDesc::Card { card: id }));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("new bearer", |_, o| *o == OptionDesc::Card { card: id });
        assert_eq!(g.st.ring_bearer(A), Some(id));
        assert_eq!(g.st.ring_bearer(B), None);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_token_cannot_return_but_only_a_failed_spell_skips_the_temptation() {
    for illegal in [false, true] {
        let mut sc = scene();
        let theirs = sc.card(B, Battlefield, PET);
        sc.cards(A, Hand, &["Test Mist Image", NAME, "Test Mist Departure"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Mist Image").target_object(theirs).pass_all();
        let token = s.find(A, Battlefield, PET).unwrap();
        s.cast(NAME).target_object(token);
        if illegal {
            s.cast("Test Mist Departure")
                .target_object(token)
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.zones.battlefield, [theirs]);
        assert_eq!(player_view(&s.st, A).players[0].ring.is_some(), !illegal);
        assert!(s.st.ring_bearer(A).is_none());
    }
}
#[test]
fn reject_ambiguous_return_control_or_a_continuation_using_memory() {
    for bad in [
        TRIAL
            .replace("Creature.YouOwn", "Creature.YouCtrl")
            .replace("creature you own", "creature you control"),
        TRIAL.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        TRIAL.replace("DB$ RingTemptsYou", "DB$ RingTemptsYou | Defined$ Opponent"),
        TRIAL.replace(
            "DB$ RingTemptsYou",
            "DB$ RingTemptsYou | ConditionDefined$ Remembered",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2633. Optional creature target, mandatory immediate return.
// The two instructions have no priority window between them.
const GLIDER: &str = "Name:Test Mist Glider\nManaCost:1\nTypes:Creature Bird\nPT:2/2\nK:Flying\n\
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Send | TriggerDescription$ Text.\n\
SVar:Send:DB$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Battlefield | Destination$ Exile | TargetMin$ 0 | TargetMax$ 1 | RememberChanged$ True | SubAbility$ Home\n\
SVar:Home:DB$ ChangeZone | Defined$ Remembered | Origin$ All | Destination$ Battlefield | GainControl$ True | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
Oracle:Flying\\nWhenever this creature deals combat damage to a player, exile up to one target creature you own, then return it to the battlefield under your control.";
#[test]
fn combat_can_recover_a_stolen_creature_but_never_a_land_or_another_players_creature() {
    for choice in ["return", "decline", "response"] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[GLIDER, FOX, TAKE, LEAVE], &[]),
            2633,
        );
        sc.turn(A, Step::BeginningOfCombat);
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        let attacker = sc.card(A, Battlefield, "Test Mist Glider");
        let mine = sc.card(A, Battlefield, PET);
        let land = sc.card(A, Battlefield, "Forest");
        let theirs = sc.card(B, Battlefield, PET);
        sc.counters(mine, card_model::CounterKind::PlusOne, 1);
        sc.card(B, Hand, "Test Mist Loan");
        sc.card(A, Hand, "Test Mist Departure");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(attacker)).join(" ");
        assert!(
            words.contains("up to one target creature you own")
                && words.contains("under your control"),
            "{words}"
        );
        s.pass()
            .cast("Test Mist Loan")
            .target_object(mine)
            .pass_all();
        assert_eq!(controller_of(&s.st, mine), B);
        for _ in 0..14 {
            match s.kind() {
                ChoiceKind::DeclareAttackers => s.pick("attack", |_, o| {
                    *o == OptionDesc::Attack {
                        attacker,
                        defender: B,
                    }
                }),
                ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
                ChoiceKind::Priority => s.pass_all(),
                ChoiceKind::ChooseTargets { .. } => break,
                other => panic!("{other:?}"),
            };
        }
        assert_eq!(s.st.player(B).life, 38);
        let legal = |id| {
            s.has(|_, o| {
                *o == OptionDesc::Target {
                    target: Target::Object(id),
                }
            })
        };
        assert!(legal(mine) && legal(attacker));
        assert!(!legal(land) && !legal(theirs));
        if choice == "decline" {
            s.respond(Response::Pick(vec![])).pass_all();
            assert_eq!(controller_of(&s.st, mine), B);
            continue;
        }
        s.target_object(mine);
        if choice == "response" {
            s.cast("Test Mist Departure")
                .target_object(mine)
                .pass_all()
                .pass_all();
            assert!(s.find(A, Hand, PET).is_some());
            continue;
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.pass_all();
            let returned = game.find(A, Battlefield, PET).unwrap();
            assert_ne!(returned, mine);
            assert_eq!(
                game.st
                    .object(returned)
                    .counters_of(card_model::CounterKind::PlusOne),
                0
            );
            assert_eq!(controller_of(&game.st, returned), A);
            assert!(game.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn an_unreviewed_return_missing_the_controller_field_remains_blocked() {
    let bad = GLIDER.replace(" | GainControl$ True", "");
    assert!(
        forge_test_blockers(&bad)
            .iter()
            .any(|b| b == "oracle:under your control")
    );
}

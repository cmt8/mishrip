//! D-217. Invented scripts. See docs/rules-notes/d217-pump-choices.md.
use card_model::Keyword;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const UNIT: &str = "Name:Test Dawn Knight\nManaCost:0\nTypes:Creature Knight\nPT:2/3\nOracle:";

fn pump(rules: &str) -> String {
    format!(
        "Name:Test Dawn Call\nManaCost:0\nTypes:Instant\nA:SP$ {rules} | SpellDescription$ Text.\nOracle:Text."
    )
}

fn setup(text: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[UNIT, text], &[]),
        217,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn until(s: &mut Script, player: PlayerId, step: Step) {
    for _ in 0..120 {
        if s.kind() == ChoiceKind::Priority && s.st.turn.active == player && s.st.turn.step == step
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("never reached {step:?}")
}

fn choose(s: &mut Script, word: &str) {
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    s.pick(word,|_,o|matches!(o,OptionDesc::Instruction{text,..} if text.to_ascii_lowercase().contains(word)));
}

#[test]
fn cr_608_2d_the_ability_controller_chooses_on_resolution() {
    let mut sc = setup(
        "Name:Test Dawn Guard\nManaCost:0\nTypes:Creature Knight\nPT:1/2\nA:AB$ Pump | Cost$ T | KWChoice$ Flying,Deathtouch,Lifelink | SpellDescription$ Text.\nOracle:Text.",
    );
    let id = sc.card(A, Battlefield, "Test Dawn Guard");
    let mut s = Script::new(sc.build());
    s.activate("Test Dawn Guard");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert_eq!(s.options().len(), 3);
    choose(&mut s, "deathtouch");
    assert!(chars(&s.st, id).has(Keyword::Deathtouch));
    assert!(!chars(&s.st, id).has(Keyword::Flying));
    until(&mut s, B, Step::Upkeep);
    assert!(!chars(&s.st, id).has(Keyword::Deathtouch));
}

#[test]
fn cr_608_2b_losing_the_only_target_skips_the_keyword_choice() {
    let spell = pump("Pump | ValidTgts$ Creature | KWChoice$ Flying,Trample");
    let mut sc = setup(&spell);
    let subject = sc.card(B, Battlefield, "Test Dawn Knight");
    sc.card(A, Hand, "Test Dawn Call");
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Call").target_object(subject).pass_all();
    choose(&mut s, "trample");
    assert!(chars(&s.st, subject).has(Keyword::Trample));

    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                UNIT,
                &spell,
                "Name:Test Dawn Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.",
            ],
            &[],
        ),
        217,
    );
    sc.turn(A, Step::PrecombatMain);
    let subject = sc.card(B, Battlefield, "Test Dawn Knight");
    sc.cards(A, Hand, &["Test Dawn Call", "Test Dawn Fall"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Call").target_object(subject);
    s.cast("Test Dawn Fall")
        .target_object(subject)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(B, Graveyard, "Test Dawn Knight").is_some());
    assert!(s.find(A, Graveyard, "Test Dawn Call").is_some());
}

#[test]
fn cr_611_2c_one_choice_covers_all_present_creatures_of_the_right_player() {
    let mut sc = setup(&pump(
        "Pump | Defined$ Valid Creature.YouCtrl | KWChoice$ First Strike,Vigilance",
    ));
    let x = sc.card(A, Battlefield, "Test Dawn Knight");
    let y = sc.card(A, Battlefield, "Test Dawn Knight");
    let z = sc.card(B, Battlefield, "Test Dawn Knight");
    sc.cards(A, Hand, &["Test Dawn Call", "Test Dawn Knight"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Call").pass_all();
    choose(&mut s, "first strike");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    for id in [x, y] {
        assert!(chars(&s.st, id).has(Keyword::FirstStrike));
    }
    assert!(!chars(&s.st, z).has(Keyword::FirstStrike));
    s.cast("Test Dawn Knight").pass_all();
    let gained =
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| chars(&s.st, id).has(Keyword::FirstStrike))
            .count();
    assert_eq!(gained, 2);
}

#[test]
fn cr_603_7c_schedule_the_acquired_permanent_without_a_second_change() {
    let mut sc = setup(&pump(
        "GainControl | ValidTgts$ Creature | Untap$ True | AddKWs$ Haste | SubAbility$ Later\nSVar:Later:DB$ Pump | Defined$ Targeted | AtEOT$ Sacrifice",
    ));
    let id = sc.card(B, Battlefield, "Test Dawn Knight");
    sc.card(A, Hand, "Test Dawn Call");
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Call").target_object(id).pass_all();
    assert_eq!(chars(&s.st, id).controller, A);
    assert!(chars(&s.st, id).has(Keyword::Haste));
    until(&mut s, A, Step::End);
    assert!(s.find(B, Graveyard, "Test Dawn Knight").is_none());
    s.pass_all();
    assert!(s.find(B, Graveyard, "Test Dawn Knight").is_some());
}

#[test]
fn unrepresented_keyword_and_rider_variants_stay_blocked() {
    for rules in [
        "Pump | Defined$ Self | KWChoice$ Flying,Trample",
        "Pump | ValidTgts$ Creature | KWChoice$ Flying,Unknown",
        "Pump | ValidTgts$ Creature | KWChoice$ Flying,Flying",
        "Pump | ValidTgts$ Creature | KWChoice$ Flying",
        "Pump | ValidTgts$ Creature | KWChoice$ Flying,Trample | NumAtt$ 2",
        "Pump | ValidTgts$ Creature | KWChoice$ Flying,Trample | KW$ Haste",
        "Pump | ValidTgts$ Creature | KWChoice$ Flying,Trample | Duration$ Permanent",
        "Pump | ValidTgts$ Creature | KWChoice$ Flying,Trample | TargetMin$ 2 | TargetMax$ 2",
        "Pump | Defined$ Self | AtEOT$ Sacrifice",
        "Pump | Defined$ ParentTarget | AtEOT$ Sacrifice",
        "Pump | Defined$ Targeted | AtEOT$ Sacrifice",
    ] {
        assert!(!forge_test_blockers(&pump(rules)).is_empty(), "{rules}");
    }
}

#[test]
fn cr_608_2d_one_choice_for_the_attacker_and_an_optional_target() {
    for with_target in [false, true] {
        let mut sc = setup(
            "Name:Test Dawn Guard\nManaCost:0\nTypes:Creature Knight\nPT:1/2\nT:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Grant | TriggerDescription$ Text.\nSVar:Grant:DB$ Pump | ValidTgts$ Creature.Other+YouCtrl | TargetMin$ 0 | TargetMax$ 1 | ThisDefinedAndTgts$ Self | KWChoice$ First Strike,Lifelink\nOracle:Whenever this creature attacks, it and up to one other target creature you control gain your choice of first strike or lifelink until end of turn.",
        );
        let guard = sc.card(A, Battlefield, "Test Dawn Guard");
        let other = sc.card(A, Battlefield, "Test Dawn Knight");
        let mut s = Script::new(sc.build());
        until(&mut s, A, Step::BeginningOfCombat);
        s.pass_all().pick(
            "attack",
            |_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==guard),
        );
        s.respond(Response::Pick(vec![])); // the other creature stays back
        if with_target {
            s.target_object(other);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        choose(&mut s, "lifelink");
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(chars(&s.st, guard).has(Keyword::Lifelink));
        assert_eq!(chars(&s.st, other).has(Keyword::Lifelink), with_target);
    }
}

#[test]
fn cr_400_7j_delay_can_find_the_new_permanent() {
    let mut sc = setup(&pump(
        "ChangeZone | ValidTgts$ Creature.OppCtrl | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | SubAbility$ Later\nSVar:Later:DB$ Pump | Defined$ Targeted | NumAtt$ +2 | KW$ Haste | AtEOT$ Sacrifice",
    ).replace("Oracle:Text.", "Oracle:Return target creature card from an opponent’s graveyard to the battlefield under your control."));
    let old = sc.card(B, Graveyard, "Test Dawn Knight");
    sc.card(A, Hand, "Test Dawn Call");
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Call").target_object(old).pass_all();
    let id = s.st.zones.battlefield[0];
    assert_ne!(id, old);
    assert_eq!(chars(&s.st, id).power, Some(4));
    assert_eq!(chars(&s.st, id).controller, A);
    assert!(chars(&s.st, id).has(Keyword::Haste));
    until(&mut s, A, Step::End);
    assert!(s.find(B, Graveyard, "Test Dawn Knight").is_none());
    s.pass_all();
    assert!(s.find(B, Graveyard, "Test Dawn Knight").is_some());
}

// D-1485. See docs/rules-notes/d1485-separate-keyword-target.md.
const PLAN: &str = "Name:Test Dawn Plan\nManaCost:0\nTypes:Sorcery\n\
A:SP$ PutCounterAll | ValidTgts$ Player | ValidCards$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Grant | SpellDescription$ Text.\n\
SVar:Grant:DB$ Pump | ValidTgts$ Creature | KWChoice$ Double Strike,Lifelink\nK:Flashback:0\nOracle:Text.";

#[test]
fn choose_a_keyword_for_a_different_players_creature_after_the_counters() {
    use card_model::CounterKind::PlusOne;
    let mut sc = setup(PLAN);
    sc.card(A, Hand, "Test Dawn Plan");
    let ours = sc.card(A, Battlefield, "Test Dawn Knight");
    let theirs = sc.card(B, Battlefield, "Test Dawn Knight");
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Plan")
        .target_player(B)
        .target_object(ours)
        .pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert_eq!(s.st.object(theirs).counters_of(PlusOne), 1);
    assert_eq!(s.st.object(ours).counters_of(PlusOne), 0);
    assert_eq!(s.who(), A);
    let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        choose(g, "double strike");
        assert!(chars(&g.st, ours).has(Keyword::DoubleStrike));
        assert!(!chars(&g.st, theirs).has(Keyword::DoubleStrike));
        g.cast_with("Test Dawn Plan")
            .target_player(A)
            .target_object(theirs)
            .pay()
            .pass_all();
        choose(g, "lifelink");
        assert!(chars(&g.st, theirs).has(Keyword::Lifelink));
        assert!(
            g.find(A, engine_core::zones::Zone::Exile, "Test Dawn Plan")
                .is_some()
        );
        until(g, B, Step::Upkeep);
        assert!(!chars(&g.st, ours).has(Keyword::DoubleStrike));
        assert!(!chars(&g.st, theirs).has(Keyword::Lifelink));
        for id in [ours, theirs] {
            assert_eq!(g.st.object(id).counters_of(PlusOne), 1);
        }
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn losing_only_the_keyword_target_keeps_the_player_instruction() {
    let kill = "Name:Test Dawn Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[UNIT, PLAN, kill], &[]),
        1485,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &["Test Dawn Plan", "Test Dawn Fall"]);
    let ours = sc.card(A, Battlefield, "Test Dawn Knight");
    let theirs = sc.card(B, Battlefield, "Test Dawn Knight");
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Plan")
        .target_player(A)
        .target_object(theirs)
        .pay()
        .cast("Test Dawn Fall")
        .target_object(theirs)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(
        s.st.object(ours)
            .counters_of(card_model::CounterKind::PlusOne),
        1
    );
    assert!(s.find(B, Graveyard, "Test Dawn Knight").is_some());
    assert!(s.find(A, Graveyard, "Test Dawn Plan").is_some());
}

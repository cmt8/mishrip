//! D-839. CR 608.3g and 702.152. Invented Forge scripts.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Hill Ferret";
const RUNNER: &str = "Name:Test Hill Ferret\nManaCost:3 R\nTypes:Creature Ferret\nPT:3/2\nK:Blitz:1 R\nOracle:Blitz {1}{R}";
const KILL: &str = "Name:Test Hill Stop\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const STEAL: &str = "Name:Test Hill Tame\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Gain control of target creature.";
const CLEAR: &str = "Name:Test Hill Clear\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Hill Clone\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY_SPELL: &str = "Name:Test Hill Fork\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
const DISMISS: &str = "Name:Test Hill Dismiss\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | Destination$ Graveyard | SpellDescription$ Text.\nOracle:Counter target spell.";
const BOUNCE: &str = "Name:Test Hill Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                RUNNER, KILL, STEAL, CLEAR, COPY, COPY_SPELL, DISMISS, BOUNCE,
            ],
            &[],
        ),
        839,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    for _ in 0..mana {
        sc.card(A, Battlefield, "Mountain");
    }
    sc.card(A, Hand, NAME);
    sc
}
fn end(s: &mut Script) {
    for _ in 0..100 {
        if s.st.turn.step == Step::End && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            ChoiceKind::OrderTriggers => {
                s.respond(Response::Order((0..s.options().len()).collect()))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("end step")
}
#[test]
fn cr_608_3g_the_sacrifice_and_draw_are_separate_triggers() {
    let mut s = Script::new(scene(2).build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    for phrase in [
        "Blitz {1}{R}",
        "haste",
        "dies",
        "draw a card",
        "next end step",
    ] {
        assert!(text.contains(phrase), "{text}");
    }
    assert!(s.can_cast_with(NAME) && !s.can_cast(NAME));
    s.cast_with(NAME).pay().pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    assert!(chars(&s.st, id).has(Keyword::Haste));
    assert_eq!(s.st.delayed.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        end(g);
        assert_eq!(g.st.stack.len(), 1);
        assert!(g.st.still_there(id));
        g.pass_all();
        assert!(g.find(A, Graveyard, NAME).is_some());
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.zones.hands[A.index()].len(), 0);
        g.pass_all();
        assert_eq!(g.st.zones.hands[A.index()].len(), 1);
    }
    assert_eq!(&s.events[mark..], &saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_603_10a_any_death_counts_but_only_if_the_ability_is_present() {
    for clear in [false, true] {
        let mut sc = scene(2);
        sc.card(
            A,
            Hand,
            if clear {
                "Test Hill Clear"
            } else {
                "Test Hill Stop"
            },
        );
        let mut s = Script::new(sc.build());
        s.cast_with(NAME).pay().pass_all();
        let id = s.find(A, Battlefield, NAME).unwrap();
        if clear {
            s.cast("Test Hill Clear").target_object(id).pass_all();
            assert!(!chars(&s.st, id).has(Keyword::Haste));
            end(&mut s);
            s.pass_all();
        } else {
            s.cast("Test Hill Stop").target_object(id).pass_all();
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            end(&mut s);
            if !s.st.stack.is_empty() {
                s.pass_all();
            }
        }
        assert!(s.find(A, Graveyard, NAME).is_some());
        assert_eq!(s.st.zones.hands[A.index()].len(), usize::from(!clear));
        assert_eq!(
            s.count(|e| matches!(e, Event::Sacrificed { .. })),
            usize::from(clear)
        );
    }
}
#[test]
fn cr_701_21_the_delayed_trigger_cannot_sacrifice_another_players_creature() {
    let mut sc = scene(2);
    sc.card(B, Hand, "Test Hill Tame");
    sc.card(A, Hand, "Test Hill Stop");
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).pay().pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    s.pass().cast("Test Hill Tame").target_object(id).pass_all();
    end(&mut s);
    assert_eq!(s.st.stack[0].controller, A);
    s.pass_all();
    assert_eq!(chars(&s.st, id).controller, B);
    s.cast("Test Hill Stop").target_object(id).pass_all();
    assert_eq!(s.st.stack[0].controller, B);
    s.pass_all();
    assert_eq!(s.st.zones.hands[B.index()].len(), 1);
    assert!(s.st.zones.hands[A.index()].is_empty());
}
#[test]
fn cr_707_10_only_a_spell_copy_inherits_the_cost_choice() {
    for spell in [true, false] {
        let mut sc = scene(2);
        sc.card(
            A,
            Hand,
            if spell {
                "Test Hill Fork"
            } else {
                "Test Hill Clone"
            },
        );
        let mut s = Script::new(sc.build());
        s.cast_with(NAME).pay();
        if spell {
            let id = s.st.stack[0].id;
            s.cast("Test Hill Fork")
                .target_object(id)
                .pass_all()
                .pass_all()
                .pass_all();
        } else {
            s.pass_all().cast("Test Hill Clone").target(NAME).pass_all();
        }
        assert_eq!(s.st.delayed.len(), 1 + usize::from(spell));
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| chars(&s.st, id).has(Keyword::Haste))
                .count(),
            1 + usize::from(spell)
        );
        end(&mut s);
        for _ in 0..4 {
            if s.st.stack.is_empty() {
                break;
            }
            s.pass_all();
        }
        assert_eq!(s.st.zones.hands[A.index()].len(), 1 + usize::from(spell));
        assert_eq!(s.find(A, Battlefield, NAME).is_some(), !spell);
    }
}
#[test]
fn cr_400_7_the_delayed_sacrifice_cannot_follow_a_normal_recast() {
    let mut sc = scene(6);
    sc.card(A, Hand, "Test Hill Recall");
    let mut s = Script::new(sc.build());
    s.cast_with(NAME)
        .pay()
        .pass_all()
        .cast("Test Hill Recall")
        .target(NAME)
        .pass_all()
        .cast(NAME)
        .pay()
        .pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    assert!(!chars(&s.st, id).has(Keyword::Haste));
    end(&mut s);
    if !s.st.stack.is_empty() {
        s.pass_all();
    }
    assert!(s.st.still_there(id));
    assert!(s.st.zones.hands[A.index()].is_empty());
}
#[test]
fn a_countered_spell_and_unreviewed_costs_give_no_permissions() {
    let mut sc = scene(2);
    sc.card(A, Hand, "Test Hill Dismiss");
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).pay();
    let id = s.st.stack[0].id;
    s.cast("Test Hill Dismiss").target_object(id).pass_all();
    assert!(s.st.delayed.is_empty());
    assert!(s.st.stack.is_empty());
    for bad in [
        RUNNER.replace("Blitz:1 R", "Blitz:X R"),
        RUNNER.replace("Blitz:1 R", "Blitz:R PayLife<2>"),
        RUNNER.replace("Blitz:1 R", "Blitz:R:Other"),
        RUNNER.replace("Creature Ferret\nPT:3/2", "Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2394. A grant on the spell, with a discount for every blitz cost.
const COACH: &str = "Test Hill Coach";
const GRANT:&str="Name:Test Hill Coach
ManaCost:0
Types:Creature Scout
PT:1/1
K:Flash
S:Mode$ Continuous | Affected$ Creature.YouCtrl+wasCast | AffectedZone$ Stack | AddKeyword$ Blitz:CardManaCost:Spell.Creature+cmcGE4 | Description$ Text.
S:Mode$ ReduceCost | ValidCard$ Card | ValidSpell$ Spell.Blitz | Activator$ You | Amount$ Times | Description$ Text.
SVar:Times:Count$TotalCommanderCastFromCommandZone
Oracle:Flash";
const BOAR: &str = "Test Hill Boar";
const BEAST: &str = "Name:Test Hill Boar\nManaCost:3 R\nTypes:Creature Boar\nPT:3/3\nOracle:";
const SMALL: &str = "Name:Test Hill Kit\nManaCost:2 R\nTypes:Creature Cat\nPT:1/1\nOracle:";
const DOUBLE_X: &str = "Name:Test Hill Hydra\nManaCost:X X R\nTypes:Creature Hydra\nPT:1/1\nK:etbCounter:P1P1:X\nSVar:X:Count$xPaid\nOracle:Text.";
const MODAL: &str = "Name:Test Hill Cave\nManaCost:no cost\nTypes:Land\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Hill Giant\nManaCost:3 R\nTypes:Creature Giant\nPT:4/3\nOracle:";
const FIRST: &str = "Name:Test Hill Pilot\nManaCost:0\nTypes:Legendary Creature Scout\nPT:1/1\nK:Partner\nOracle:Partner";
const SECOND: &str = "Name:Test Hill Captain\nManaCost:0\nTypes:Legendary Creature Scout\nPT:1/1\nK:Partner\nOracle:Partner";

fn coaching(mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                GRANT, BEAST, SMALL, DOUBLE_X, MODAL, FIRST, SECOND, RUNNER, KILL, COPY,
                COPY_SPELL, BOUNCE, CLEAR, DISMISS,
            ],
            &[],
        ),
        2394,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, COACH);
    for _ in 0..mana {
        sc.card(A, Battlefield, "Mountain");
    }
    sc
}

#[test]
fn the_grant_uses_the_selected_face_and_the_casters_commander_count() {
    let mut sc = coaching(2);
    sc.cards(A, Hand, &[BOAR, "Test Hill Kit", "Test Hill Cave"]);
    sc.commander(A, Command, "Test Hill Pilot");
    sc.commander(A, Command, "Test Hill Captain");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, COACH).unwrap())).join(" ");
    assert!(
        text.contains("mana value 4") && text.contains("command zone"),
        "{text}"
    );
    assert!(!s.can_cast_with(BOAR));
    s.cast("Test Hill Pilot").pass_all();
    assert!(!s.can_cast_with(BOAR));
    s.cast("Test Hill Captain").pass_all();
    assert!(s.can_cast_with(BOAR) && !s.can_cast(BOAR));
    assert!(!s.can_cast_with("Test Hill Kit"));
    assert!(s.can_cast_with("Test Hill Giant"));
    s.cast_with("Test Hill Giant").pay().pass_all();
    let giant =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.st.object(id).face == 1)
            .unwrap();
    assert_eq!(chars(&s.st, giant).mana_value(), 4);
    assert!(chars(&s.st, giant).has(Keyword::Haste));
    assert_eq!(s.st.delayed.len(), 1);
}

#[test]
fn a_grant_requires_the_announced_mana_value_even_with_a_reduction() {
    for lands in [3, 4] {
        let mut sc = coaching(lands);
        sc.commander(A, Command, "Test Hill Pilot");
        sc.card(A, Hand, "Test Hill Hydra");
        let mut s = Script::new(sc.build());
        s.cast("Test Hill Pilot").pass_all();
        assert!(s.can_cast("Test Hill Hydra"));
        assert_eq!(s.can_cast_with("Test Hill Hydra"), lands == 4);
        if lands == 4 {
            s.cast_with("Test Hill Hydra");
            assert_eq!(s.kind(), ChoiceKind::ChooseX);
            assert!(s.decision().validate(&Response::Number(1)).is_err());
            assert!(
                !s.has(|_, o| matches!(o, engine_core::OptionDesc::AnnounceX { value: 0..=1 }))
            );
            s.x(2).pay();
            assert_eq!(chars(&s.st, s.st.stack[0].id).mana_value(), 5);
            s.pass_all();
            let hydra = s.find(A, Battlefield, "Test Hill Hydra").unwrap();
            assert!(chars(&s.st, hydra).has(Keyword::Haste));
            assert_eq!(
                s.st.object(hydra)
                    .counters_of(card_model::CounterKind::PlusOne),
                2
            );
            assert_eq!(s.st.delayed.len(), 1);
        }
    }
}

#[test]
fn ordinary_payment_and_a_copied_creature_get_no_blitz_benefit() {
    for blitz in [true, false] {
        let mut sc = coaching(4);
        sc.cards(A, Hand, &[BOAR, "Test Hill Clone"]);
        let mut s = Script::new(sc.build());
        if blitz {
            s.cast_with(BOAR);
        } else {
            s.cast(BOAR);
        }
        s.pay()
            .pass_all()
            .cast("Test Hill Clone")
            .target(BOAR)
            .pass_all();
        assert_eq!(s.st.delayed.len(), usize::from(blitz));
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| chars(&s.st, id).has(Keyword::Haste))
                .count(),
            usize::from(blitz)
        );
        end(&mut s);
        if blitz {
            s.pass_all().pass_all();
        }
        assert_eq!(
            s.count(|e| matches!(e, Event::Drew { player: A, .. })),
            usize::from(blitz)
        );
        assert!(s.find(A, Battlefield, BOAR).is_some());
    }
}

#[test]
fn the_paid_grant_keeps_its_battlefield_ability_but_only_a_live_instance_can_set_up_sacrifice() {
    for replace in [false, true] {
        let mut sc = coaching(4);
        sc.cards(A, Hand, &[BOAR, "Test Hill Recall", "Test Hill Stop"]);
        let other = sc.card(A, Battlefield, COACH);
        let mut s = Script::new(sc.build());
        let original = s.find(A, Battlefield, COACH).unwrap();
        assert_ne!(other, original);
        s.pick("use the first grant", |_,o|matches!(o,engine_core::OptionDesc::CastWith{ability,..} if ability.gained_from==Some(original.0)));
        s.pay()
            .cast("Test Hill Recall")
            .target_object(if replace { original } else { other })
            .pass_all();
        s.cast(COACH).pay().pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            let boar = g.find(A, Battlefield, BOAR).unwrap();
            assert!(chars(&g.st, boar).has(Keyword::Haste));
            assert_eq!(g.st.delayed.len(), usize::from(!replace));
            g.cast("Test Hill Stop").target_object(boar).pass_all();
            assert_eq!(g.st.stack.len(), 1);
            g.pass_all();
            assert_eq!(g.count(|e| matches!(e, Event::Drew { player: A, .. })), 1);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn the_printed_and_granted_costs_are_distinct_and_only_one_dies_trigger_is_granted() {
    for granted in [false, true] {
        let mut sc = coaching(3);
        sc.commander(A, Command, "Test Hill Pilot");
        sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        s.cast("Test Hill Pilot").pay().pass_all();
        s.pick("one blitz instance",|_,o| matches!(o,engine_core::OptionDesc::CastWith{ability,..} if ability.granted==granted));
        s.pay().pass_all();
        let tapped =
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).tapped)
                .count();
        assert_eq!(tapped, if granted { 3 } else { 1 });
        assert_eq!(s.st.delayed.len(), 1);
        let id = s.find(A, Battlefield, NAME).unwrap();
        assert!(chars(&s.st, id).has(Keyword::Haste));
        end(&mut s);
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::Drew { player: A, .. })), 1);
    }
}

#[test]
fn reject_mismatched_grant_or_cost_counter() {
    for bad in [
        GRANT.replace("Creature.YouCtrl+wasCast", "Creature.OppCtrl+wasCast"),
        GRANT.replace("Spell.Creature+cmcGE4", "Spell.Creature+cmcLE4"),
        GRANT.replace("CardManaCost", "1 R"),
        GRANT.replace(
            "Count$TotalCommanderCastFromCommandZone",
            "Count$Valid Creature",
        ),
        GRANT.replace("Activator$ You", "Activator$ Opponent"),
        GRANT.replace("Spell.Blitz", "Spell.Evoke"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_grantor_can_pay_for_the_same_spell_with_its_own_sacrifice() {
    let grant = GRANT.replace(
        "Oracle:Flash",
        "A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ R | SpellDescription$ Text.\nOracle:Flash",
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&grant, BEAST, KILL, FIRST], &[]),
        2394,
    );
    for p in [A, B] {
        sc.library(p, "Mountain", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.commander(A, Command, "Test Hill Pilot");
    sc.cards(A, Battlefield, &[COACH, "Mountain", "Mountain"]);
    sc.cards(A, Hand, &[BOAR, "Test Hill Stop"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Hill Pilot").pay().pass_all();
    s.cast_with(BOAR)
        .tap(COACH, engine_core::mana::ManaType::Red)
        .pay();
    assert!(s.find(A, Graveyard, COACH).is_some());
    s.pass_all();
    let id = s.find(A, Battlefield, BOAR).unwrap();
    assert!(chars(&s.st, id).has(Keyword::Haste));
    assert!(s.st.delayed.is_empty());
    s.cast("Test Hill Stop")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Drew { player: A, .. })), 1);
}

#[test]
fn a_copy_of_a_spell_is_not_cast_and_does_not_copy_granted_abilities() {
    let mut sc = coaching(4);
    sc.cards(A, Hand, &[BOAR, "Test Hill Fork"]);
    let mut s = Script::new(sc.build());
    s.cast_with(BOAR).pay();
    let original = s.st.stack[0].id;
    s.cast("Test Hill Fork")
        .target_object(original)
        .pass_all()
        .pass_all();
    let copy = s.find(A, Battlefield, BOAR).unwrap();
    assert!(s.st.object(copy).is_token);
    assert!(!chars(&s.st, copy).has(Keyword::Haste));
    assert!(s.st.delayed.is_empty());
    s.pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    end(&mut s);
    s.pass_all().pass_all();
    assert!(s.st.still_there(copy));
    assert_eq!(s.count(|e| matches!(e, Event::Drew { player: A, .. })), 1);
}

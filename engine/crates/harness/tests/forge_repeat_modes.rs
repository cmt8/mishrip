//! D-484. Fixed repeatable spell modes. See docs/rules-notes/d484-repeat-modes.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Three Bells";
const BELLS: &str = "Name:Test Three Bells\nManaCost:U\nTypes:Instant\n\
    A:SP$ Charm | Choices$ Rest,Wake,Teach | CharmNum$ 3 | CanRepeatModes$ True\n\
    SVar:Rest:DB$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\n\
    SVar:Wake:DB$ Untap | ValidTgts$ Creature | SpellDescription$ Text.\n\
    SVar:Teach:DB$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MOUSE: &str = "Name:Test Bell Mouse\nManaCost:0\nTypes:Creature Mouse\nPT:1/1\nOracle:Text.";
const ECHO: &str = "Name:Test Ring Again\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Chase\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup(spell: &str, p: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[spell, MOUSE, ECHO, BOUNCE], &[]),
        484,
    );
    for who in [A, B] {
        sc.library(who, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(p, Hand, NAME);
    sc.card(p, Battlefield, "Island");
    sc
}
fn pick(s: &mut Script, want: &[u8]) {
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    s.pick(
        "mode group",
        |_, o| matches!(o,OptionDesc::ModeGroup { modes } if modes==want),
    );
}

#[test]
fn cr_700_2d_offer_combinations_once_in_printed_order() {
    let mut sc = setup(BELLS, A);
    sc.card(B, Battlefield, "Test Bell Mouse");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Hand, NAME).unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("Choose three. You may choose the same mode more than once."),
        "{text}"
    );
    s.cast(NAME);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(
        s.options(),
        [
            [0, 0, 0],
            [0, 0, 1],
            [0, 0, 2],
            [0, 1, 1],
            [0, 1, 2],
            [0, 2, 2],
            [1, 1, 1],
            [1, 1, 2],
            [1, 2, 2],
            [2, 2, 2]
        ]
        .map(|p| OptionDesc::ModeGroup { modes: p.to_vec() })
    );
    assert!(s.decision().validate(&Response::Pick(vec![0, 1])).is_err());
    assert!(s.decision().validate(&Response::Pick(vec![])).is_err());
}

#[test]
fn cr_700_2a_the_only_legal_mode_can_be_chosen_three_times() {
    let mut s = Script::new(setup(BELLS, A).build());
    s.cast(NAME);
    assert_eq!(
        s.options(),
        [OptionDesc::ModeGroup {
            modes: vec![2, 2, 2]
        }]
    );
    pick(&mut s, &[2, 2, 2]);
    s.pay().pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 3);
    assert_eq!(s.count(|e| matches!(e, Event::Tapped { .. })), 1);
    for spec in [
        BELLS.replace(" | CanRepeatModes$ True", ""),
        BELLS.replace("Rest,Wake,Teach", "Rest,Wake").replace(
            "SVar:Teach:DB$ Draw | NumCards$ 1 | SpellDescription$ Text.\n",
            "",
        ),
    ] {
        let s = Script::new(setup(&spec, A).build());
        assert!(!s.can_cast(NAME));
    }
}

#[test]
fn cr_601_2c_independent_targets_and_save_after_first_selection() {
    let mut sc = setup(BELLS, A);
    let first = sc.card(A, Battlefield, "Test Bell Mouse");
    let second = sc.card(B, Battlefield, "Test Bell Mouse");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    pick(&mut s, &[0, 0, 1]);
    s.target_object(first);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.target_object(second).target_object(first).pay();
        assert_eq!(g.st.stack[0].modes, [0, 0, 1]);
        assert_eq!(g.st.stack[0].targets.len(), 3);
        g.pass_all();
        assert!(!g.st.object(first).tapped);
        assert!(g.st.object(second).tapped);
    }
    assert_eq!(s.count(|e| matches!(e, Event::ModesChosen { .. })), 1);
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn cr_608_2b_recheck_all_instances_before_the_untargeted_draw() {
    for same in [true, false] {
        let mut sc = setup(BELLS, A);
        let first = sc.card(B, Battlefield, "Test Bell Mouse");
        let second = sc.card(B, Battlefield, "Test Bell Mouse");
        sc.card(A, Hand, "Test Chase");
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        pick(&mut s, &[0, 0, 2]);
        s.target_object(first)
            .target_object(if same { first } else { second })
            .pay();
        s.cast("Test Chase")
            .target_object(first)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.zones.hands[0].len(), usize::from(!same));
        assert_eq!(s.st.object(second).tapped, !same);
    }
}

#[test]
fn cr_707_10_copy_keeps_every_occurrence_without_another_choice() {
    let mut sc = setup(BELLS, A);
    sc.card(A, Hand, "Test Ring Again");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    pick(&mut s, &[2, 2, 2]);
    s.pay().cast("Test Ring Again").target(NAME).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.stack.iter().all(|o| o.modes == [2, 2, 2]));
    s.pass_all().pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 6);
    assert_eq!(s.count(|e| matches!(e, Event::ModesChosen { .. })), 1);
}

#[test]
fn cr_118_12a_each_toll_is_offered_to_the_targets_controller() {
    let toll=BELLS.replace("DB$ Tap | ValidTgts$ Creature","DB$ Counter | TargetType$ Spell | ValidTgts$ Card | UnlessCost$ 1 | UnlessPayer$ ThisTargetedController");
    for payments in [[true, true], [true, false], [false, true], [false, false]] {
        let mut sc = setup(&toll, B);
        sc.card(A, Hand, "Test Bell Mouse");
        sc.card(A, Battlefield, "Forest");
        sc.card(A, Battlefield, "Forest");
        let mut s = Script::new(sc.build());
        s.cast("Test Bell Mouse").pass().cast(NAME);
        pick(&mut s, &[0, 0, 2]);
        s.target("Test Bell Mouse")
            .target("Test Bell Mouse")
            .pay()
            .pass_all();
        // CR 118.12a, 608.2h. Each instruction starts with a payment
        // choice. If already countered, use the last controller. A later
        // payment can neither restore nor counter the spell again.
        for pay in payments {
            assert_eq!(s.who(), A);
            assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
            if pay {
                s.pick("pay", |_, o| matches!(o, OptionDesc::Accept)).pay();
            } else {
                s.pick("decline", |_, o| matches!(o, OptionDesc::Decline));
            }
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        let survives = payments == [true, true];
        assert_eq!(s.st.stack.len(), usize::from(survives));
        assert_eq!(s.find(A, Graveyard, "Test Bell Mouse").is_some(), !survives);
        assert_eq!(
            s.count(|e| matches!(e, Event::Tapped { .. })),
            1 + payments.iter().filter(|p| **p).count()
        );
        assert_eq!(s.st.zones.hands[1].len(), 1);
    }
}

#[test]
fn reject_unbounded_or_conflicting_counts() {
    for bad in [
        BELLS.replace("CharmNum$ 3", "CharmNum$ X"),
        BELLS.replace("CharmNum$ 3", "CharmNum$ 6"),
        BELLS.replace("CharmNum$ 3", "MinCharmNum$ 1 | CharmNum$ 3"),
        BELLS.replace("True", "Maybe"),
        BELLS.replace("Types:Instant", "Types:Instant\nK:Spree"),
        BELLS.replace("True", "True | Pawprint$ 5"),
        BELLS.replace("True", "True | ChoiceRestriction$ ThisTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_700_2d_five_modes_do_not_offer_permutations_or_charge_extra_mana() {
    let spell = BELLS
        .replace("Rest,Wake,Teach", "Rest,Wake,Teach,Heal,Mend")
        .replace("CharmNum$ 3", "CharmNum$ 5")
        .replace(
            "Oracle:",
            "SVar:Heal:DB$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\n\
            SVar:Mend:DB$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:",
        );
    let mut sc = setup(&spell, A);
    sc.card(B, Battlefield, "Test Bell Mouse");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(s.options().len(), 126);
    pick(&mut s, &[2, 3, 3, 3, 4]);
    s.pay().pass_all();
    assert_eq!(s.st.player(A).life, 29);
    assert_eq!(s.st.zones.hands[0].len(), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Tapped { .. })), 1);
}

// D-644. CR 700.2i. The pawprints constrain the whole combination,
// even when modes are repeated, and unused pawprints have no effect.
fn weighted_bells() -> String {
    BELLS
        .replace("CharmNum$ 3", "CharmNum$ 5 | MinCharmNum$ 0 | Pawprint$ 5")
        .replace("DB$ Tap |", "DB$ Tap | Pawprint$ 1 |")
        .replace("DB$ Untap |", "DB$ Untap | Pawprint$ 2 |")
        .replace("DB$ Draw |", "DB$ Draw | Pawprint$ 3 |")
}
#[test]
fn pawprint_groups_are_unique_and_include_every_affordable_selection() {
    let mut sc = setup(&weighted_bells(), A);
    let first = sc.card(A, Battlefield, "Test Bell Mouse");
    let second = sc.card(B, Battlefield, "Test Bell Mouse");
    let mut s = Script::new(sc.build());
    let card = s.find(A, Hand, NAME).unwrap();
    let words = card_model::describe::rules_text(s.st.card_def(card)).join(" ");
    assert!(
        words.contains("up to five {P} worth of modes")
            && words.contains("{P}{P}{P} — ")
            && words.contains("{P}{P} — "),
        "{words}"
    );
    s.cast(NAME);
    assert_eq!(s.options().len(), 16);
    for a in 0..=5 {
        for b in 0..=(5 - a) / 2 {
            for c in 0..=(5 - a - 2 * b) / 3 {
                let want = [vec![0; a], vec![1; b], vec![2; c]].concat();
                assert!(s.options().contains(&OptionDesc::ModeGroup { modes: want }));
            }
        }
    }
    pick(&mut s, &[0, 0, 2]);
    s.target_object(first);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.target_object(second).pay().pass_all();
        assert!(g.st.object(first).tapped && g.st.object(second).tapped);
        assert_eq!(g.st.zones.hands[0].len(), 1);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

#[test]
fn pawprints_can_be_unused_even_when_there_are_no_legal_targets() {
    for all_targeted in [false, true] {
        let mut spec = weighted_bells();
        if all_targeted {
            spec = spec.replace(
                "DB$ Draw | Pawprint$ 3 | NumCards$ 1",
                "DB$ Tap | Pawprint$ 3 | ValidTgts$ Creature",
            );
        }
        let mut s = Script::new(setup(&spec, A).build());
        s.cast(NAME);
        assert_eq!(s.options().len(), if all_targeted { 1 } else { 2 });
        pick(&mut s, &[]);
        s.pay();
        assert!(s.st.stack[0].modes.is_empty());
        s.pass_all();
        assert!(s.find(A, Graveyard, NAME).is_some());
        assert!(s.st.zones.hands[0].is_empty());
    }
}
#[test]
fn never_guess_a_mode_weight_or_mix_pawprints_with_mana_prices() {
    let spell = weighted_bells();
    for spec in [
        spell.replace("Pawprint$ 1 | ", ""),
        spell.replace("Pawprint$ 2", "Pawprint$ 0"),
        spell.replace("Pawprint$ 2", "Pawprint$ 6"),
        spell.replace("Pawprint$ 2", "Pawprint$ 1 | ModeCost$ U"),
        spell.replace("Pawprint$ 5", "Pawprint$ 4"),
        spell.replace("Pawprint$ 5 | ", ""),
        spell.replace(" | CanRepeatModes$ True", ""),
    ] {
        assert!(!forge_test_blockers(&spec).is_empty(), "{spec}");
    }
}

// D-646. Each mode sees permanents at the time it resolves.
const RING: &str = "Name:Test Three Bells\nManaCost:U\nTypes:Instant\n\
A:SP$ Charm | Choices$ Mark,Mirror,Read | CharmNum$ 5 | MinCharmNum$ 0 | Pawprint$ 5 | CanRepeatModes$ True\n\
SVar:Mark:DB$ PutCounter | Choices$ Creature.YouCtrl | Pawprint$ 1 | CounterType$ P1P1 | CounterNum$ 1 | RememberCards$ True | SubAbility$ Gift | SpellDescription$ Text.\n\
SVar:Gift:DB$ Pump | Defined$ Remembered | KW$ Vigilance & Trample | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
SVar:Mirror:DB$ CopyPermanent | Pawprint$ 2 | Choices$ Artifact.YouCtrl,Creature.YouCtrl | SpellDescription$ Text.\n\
SVar:Read:DB$ Draw | Pawprint$ 3 | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn choose_anew_and_grant_keywords_even_if_a_counter_is_prohibited() {
    use card_model::{CounterKind, Keyword};
    use engine_core::layers::chars;
    let ward = "Name:Test Counter Ban\nManaCost:0\nTypes:Enchantment\nS:Mode$ CantPutCounter | ValidCard$ Creature.OppCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
    for prohibited in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::constructed_1v1(),
            forge_test_catalog(&[RING, MOUSE, ward], &[]),
            646,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 10);
        }
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Hand, NAME);
        sc.card(A, Battlefield, "Island");
        let a = sc.card(A, Battlefield, "Test Bell Mouse");
        let b = sc.card(A, Battlefield, "Test Bell Mouse");
        let opp = sc.card(B, Battlefield, "Test Bell Mouse");
        if prohibited {
            sc.card(B, Battlefield, "Test Counter Ban");
        }
        let mut s = Script::new(sc.build());
        let id = s.find(A, Hand, NAME).unwrap();
        let words = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("it gains vigilance and trample until end of turn"),
            "{words}"
        );
        s.cast(NAME);
        pick(&mut s, &[0, 0, 2]);
        s.pay();
        assert!(s.st.stack[0].targets.iter().all(Vec::is_empty));
        s.pass_all();
        assert!(!s.options().contains(&OptionDesc::Card { card: opp }));
        s.pick("first", |_, o| *o == OptionDesc::Card { card: a });
        assert!(chars(&s.st, a).has(Keyword::Vigilance));
        assert!(!chars(&s.st, b).has(Keyword::Trample));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("second", |_, o| *o == OptionDesc::Card { card: b });
            for id in [a, b] {
                let c = chars(&g.st, id);
                assert!(c.has(Keyword::Vigilance) && c.has(Keyword::Trample));
                assert_eq!(
                    g.st.object(id).counters_of(CounterKind::PlusOne),
                    u32::from(!prohibited)
                );
            }
            assert!(!chars(&g.st, opp).has(Keyword::Trample));
            assert_eq!(g.st.zones.hands[0].len(), 1);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn an_earlier_copy_is_a_legal_original_for_a_later_instance() {
    let mut sc = setup(RING, A);
    let first = sc.card(A, Battlefield, "Test Bell Mouse");
    let other = sc.card(B, Battlefield, "Test Bell Mouse");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    pick(&mut s, &[1, 1]);
    s.pay().pass_all();
    assert!(s.options().contains(&OptionDesc::Card { card: first }));
    assert!(!s.options().contains(&OptionDesc::Card { card: other }));
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    s.pick(
        "copy the new token",
        |g, o| matches!(o,OptionDesc::Card{card} if g.st.object(*card).is_token),
    );
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).is_token)
            .count(),
        2
    );
    let mut s = Script::new(setup(RING, A).build());
    s.cast(NAME);
    pick(&mut s, &[1, 2]);
    s.pay().pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 1);
}

#[test]
fn a_repeated_sweep_chooses_its_card_type_separately_on_each_resolution() {
    let spell=RING.replace("DB$ CopyPermanent | Pawprint$ 2 | Choices$ Artifact.YouCtrl,Creature.YouCtrl","DB$ GenericChoice | Pawprint$ 2 | Choices$ Metal,Aura | Defined$ You")
        .replace("Oracle:Text.","SVar:Metal:DB$ DestroyAll | ValidCards$ Artifact | SpellDescription$ Artifact\nSVar:Aura:DB$ DestroyAll | ValidCards$ Enchantment | SpellDescription$ Enchantment\nOracle:Choose artifact or enchantment. Destroy all permanents of the chosen type.");
    let gear = "Name:Test Little Gear\nManaCost:1\nTypes:Artifact\nOracle:";
    let charm = "Name:Test Little Charm\nManaCost:1\nTypes:Enchantment\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&spell, gear, charm], &[]),
        646,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.card(A, Battlefield, "Island");
    sc.card(A, Battlefield, "Test Little Gear");
    sc.card(B, Battlefield, "Test Little Charm");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    pick(&mut s, &[1, 1]);
    s.pay().pass_all();
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Graveyard, "Test Little Gear").is_some());
    assert!(s.find(B, Battlefield, "Test Little Charm").is_some());
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Pick(vec![1]));
    assert!(s.find(B, Graveyard, "Test Little Charm").is_some());
}

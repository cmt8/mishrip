//! D-705. See docs/rules-notes/d705-survivors.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const MOUNT: &str = "Name:Test Smoldering Peak\nManaCost:no cost\nTypes:Legendary Land\n\
A:AB$ ChooseCard | Cost$ T Sac<1/CARDNAME> Sac<1/Artifact.Legendary/legendary artifact> | Defined$ You | Amount$ 2 | Choices$ Creature | ChoiceTitle$ Spare creatures | SorcerySpeed$ True | SubAbility$ Rest | SpellDescription$ Text.\n\
SVar:Rest:DB$ DestroyAll | ValidCards$ Creature.nonChosenCard\n\
Oracle:{T}, Sacrifice Test Smoldering Peak and a legendary artifact: Choose up to two creatures, then destroy the rest. Activate only as a sorcery.";
const AMULET: &str = "Name:Test Copper Amulet\nManaCost:2\nTypes:Legendary Artifact\nOracle:";
const TREATY: &str = "Name:Test Narrow Accord\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChooseCard | Defined$ Player | Choices$ Creature,Planeswalker | ControlledByPlayer$ Chooser | Mandatory$ True | Reveal$ True | SubAbility$ Rest | SpellDescription$ Text.\n\
SVar:Rest:DB$ SacrificeAll | ValidCards$ Creature.nonChosenCard,Planeswalker.nonChosenCard | SubAbility$ Rule\n\
SVar:Rule:DB$ Effect | StaticAbilities$ Forbid | Duration$ UntilTheEndOfYourNextTurn\n\
SVar:Forbid:Mode$ CantBeCast | ValidCard$ Creature,Planeswalker | Description$ Text.\nOracle:Text.";
const QUAKE: &str = "Name:Test Quaking Hills\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChooseCard | Defined$ Player | Choices$ Land | ControlledByPlayer$ Chooser | Amount$ 2 | Mandatory$ True | Reveal$ True | SubAbility$ Rest | SpellDescription$ Text.\n\
SVar:Rest:DB$ SacrificeAll | ValidCards$ Land.nonChosenCard | SubAbility$ Shock\n\
SVar:Shock:DB$ DamageAll | ValidCards$ Creature | NumDmg$ 3\nOracle:Text.";
const TIDE: &str = "Name:Test Spring Rains\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChooseCard | Defined$ Player | Mandatory$ True | ControlledByPlayer$ Chooser | Choices$ Permanent.nonLand | ChoiceTitle$ Keep one | SubAbility$ Rest | SpellDescription$ Text.\n\
SVar:Rest:DB$ ChangeZoneAll | ChangeType$ Permanent.nonLand+!ChosenCard | Origin$ Battlefield | Destination$ Hand | SubAbility$ More\n\
SVar:More:DB$ Draw | Defined$ You | NumCards$ N\n\
SVar:N:PlayerCountOpponents$HasPropertyHasCardsInHand_Card_GTOurs\n\
SVar:Ours:Count$CardsInYourHand\nOracle:Text.";
const BEAR: &str =
    "Name:Test Hill Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nK:Hexproof\nOracle:Hexproof";
const CUB: &str = "Name:Test Hill Cub\nManaCost:0\nTypes:Creature Bear\nPT:1/1\nK:Indestructible\nOracle:Indestructible";
const WALKER: &str = "Name:Test Hill Mask\nManaCost:0\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Sudden Demise\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Opponent | LifeAmount$ 50 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[MOUNT, AMULET, TREATY, QUAKE, TIDE, BEAR, CUB, WALKER, LOSS],
            &[],
        ),
        705,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc
}
fn main_phase(s: &mut Script, player: PlayerId) {
    for _ in 0..180 {
        if s.st.turn.active == player
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
            && s.who() == player
        {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
            continue;
        }
        let rsp = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
            _ => panic!("{:?}", s.decision()),
        };
        s.respond(rsp);
    }
    panic!("did not reach the next main phase");
}

#[test]
fn cr_608_2d_pay_both_sacrifices_before_choosing_zero_one_or_two_from_all_creatures() {
    for n in 0..=2 {
        let mut sc = scene();
        let peak = sc.card(A, Battlefield, "Test Smoldering Peak");
        let amulet = sc.card(A, Battlefield, "Test Copper Amulet");
        let ours = sc.card(A, Battlefield, "Test Hill Bear");
        let theirs = sc.card(B, Battlefield, "Test Hill Bear");
        let other = sc.card(C, Battlefield, "Test Hill Cub");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(peak)).join(" ");
        assert!(
            words.contains("up to two creatures")
                && words.to_lowercase().contains("destroy the rest"),
            "{words}"
        );
        s.activate("Test Smoldering Peak");
        if s.kind() == ChoiceKind::Sacrifice {
            s.pick("legendary artifact", |_, o| {
                *o == OptionDesc::Card { card: amulet }
            })
            .keep_graveyard_order();
        }
        s.pay();
        assert!(!s.st.objects.contains_key(&peak) && !s.st.objects.contains_key(&amulet));
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseSurvivors);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
        assert_eq!(
            s.options(),
            [ours, theirs, other].map(|card| OptionDesc::Card { card })
        );
        s.respond(Response::Pick((0..n).collect()));
        assert_eq!(s.st.objects.contains_key(&ours), n >= 1);
        assert_eq!(s.st.objects.contains_key(&theirs), n == 2);
        assert!(s.st.objects.contains_key(&other));
        assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 2);
    }
}

#[test]
fn cr_101_4_keep_one_from_the_union_then_sacrifice_simultaneously() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Narrow Accord");
    let mask = sc.card(A, Battlefield, "Test Hill Mask");
    sc.counters(mask, CounterKind::LOYALTY, 5);
    sc.card(A, Battlefield, "Test Hill Cub");
    let bear = sc.card(B, Battlefield, "Test Hill Bear");
    sc.card(B, Battlefield, "Test Hill Cub");
    let mut s = Script::new(sc.build());
    s.cast("Test Narrow Accord").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseSurvivors);
    assert_eq!(s.who(), A);
    s.pick("keep planeswalker", |_, o| {
        *o == OptionDesc::Card { card: mask }
    });
    assert_eq!(s.who(), B);
    assert_eq!(player_view(&s.st, B).public_choices, [(A, vec![mask])]);
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("keep creature", |_, o| {
            *o == OptionDesc::Card { card: bear }
        });
        assert_eq!(g.count(|e| matches!(e, Event::Sacrificed { .. })), 2);
        assert!(g.st.objects.contains_key(&mask) && g.st.objects.contains_key(&bear));
        assert!(player_view(&g.st, B).lasting[0].until_your_next_turn);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_611_2a_and_800_4m_forbid_casting_through_the_next_turn_or_until_it_would_begin() {
    for departed in [false, true] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Narrow Accord");
        sc.card(B, Hand, "Test Sudden Demise");
        for p in [A, B, C] {
            sc.cards(p, Hand, &["Test Hill Bear", "Test Hill Mask"]);
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Narrow Accord").pay().pass_all();
        assert!(!s.can_cast("Test Hill Bear") && !s.can_cast("Test Hill Mask"));
        main_phase(&mut s, B);
        assert!(!s.can_cast("Test Hill Bear") && !s.can_cast("Test Hill Mask"));
        if departed {
            s.cast("Test Sudden Demise")
                .target_player(A)
                .pay()
                .pass_all();
            assert!(s.st.player(A).has_lost);
        }
        main_phase(&mut s, C);
        assert!(!s.can_cast("Test Hill Bear") && !s.can_cast("Test Hill Mask"));
        if !departed {
            main_phase(&mut s, A);
            assert!(!s.can_cast("Test Hill Bear") && !s.can_cast("Test Hill Mask"));
        }
        main_phase(&mut s, B);
        assert!(s.can_cast("Test Hill Bear") && s.can_cast("Test Hill Mask"));
    }
}

#[test]
fn cr_609_3_one_player_has_too_few_lands_and_the_damage_still_follows() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Quaking Hills");
    let forest = sc.card(A, Battlefield, "Forest");
    sc.cards(B, Battlefield, &["Island", "Forest", "Swamp"]);
    let bear = sc.card(C, Battlefield, "Test Hill Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Quaking Hills").pay().pass_all();
    assert_eq!(s.who(), A);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.who(), B);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    s.respond(Response::Pick(vec![0, 2]));
    assert!(s.st.objects.contains_key(&forest));
    assert!(s.find(B, Graveyard, "Forest").is_some());
    assert!(!s.st.objects.contains_key(&bear));
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 1);
}
#[test]
fn cr_608_2c_larger_hands_are_counted_after_returning_all_other_nonlands() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Spring Rains");
    sc.cards(
        A,
        Battlefield,
        &["Test Hill Bear", "Test Hill Cub", "Forest"],
    );
    sc.cards(
        B,
        Battlefield,
        &["Test Hill Bear", "Test Hill Cub", "Test Copper Amulet"],
    );
    sc.cards(C, Hand, &["Island"]);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, "Test Spring Rains").unwrap())).join(" ");
    assert!(
        words.contains("for each opponent who has more cards in hand than you"),
        "{words}"
    );
    s.cast("Test Spring Rains").pay().pass_all();
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Pick(vec![0]))
        .respond(Response::Pick(vec![0]));
    assert_eq!(s.st.zones.list(Hand, A).len(), 2);
    assert!(s.find(A, Hand, "Test Hill Cub").is_some());
    assert_eq!(s.st.zones.list(Hand, B).len(), 2);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 1);
    assert!(s.find(A, Battlefield, "Forest").is_some());
}
#[test]
fn reject_mismatched_selection_and_remainder_or_unrelated_counts() {
    for bad in [
        MOUNT
            .replace("choose up to", "choose exactly")
            .replace("Choose up to", "Choose exactly"),
        TREATY.replace(
            "Creature.nonChosenCard,Planeswalker.nonChosenCard",
            "Creature.nonChosenCard",
        ),
        QUAKE.replace("Amount$ 2", "Amount$ 0"),
        TIDE.replace("Destination$ Hand", "Destination$ Library"),
        TIDE.replace("Count$CardsInYourHand", "Number$3"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn cr_608_2h_another_ability_recounts_hands_after_players_respond() {
    const WATCH: &str = "Name:Test Hill Watcher\nManaCost:0\nTypes:Creature Detective\nPT:1/1\n\
    T:Mode$ Phase | Phase$ Upkeep | TriggerZones$ Battlefield | Execute$ Check | ValidPlayer$ You | TriggerDescription$ Text.\n\
    SVar:Check:DB$ Investigate | Num$ Amount\n\
    SVar:Amount:PlayerCountOpponents$HasPropertyHasCardsInHand_Card_GTN\n\
    SVar:N:Count$CardsInYourHand\nOracle:Text.";
    const FAST: &str = "Name:Test Sudden Light\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    const CLUE: (&str, &str) = (
        "c_a_clue_draw",
        "Name:Test Copper Clue\nManaCost:no cost\nTypes:Artifact Clue\nA:AB$ Draw | Cost$ 2 Sac<1/CARDNAME/this artifact> | SpellDescription$ Text.\nOracle:Text.",
    );
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, FAST], &[CLUE]),
        705,
    );
    sc.turn(C, Step::End);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Test Hill Watcher");
    sc.card(B, Hand, "Test Sudden Light");
    sc.card(C, Hand, "Island");
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    s.pass()
        .cast("Test Sudden Light")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(
        s.count(|e| matches!(e, Event::Investigated { player: A, .. })),
        1
    );
}

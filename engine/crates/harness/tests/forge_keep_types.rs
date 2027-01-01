//! D-703. See docs/rules-notes/d703-keep-types.md.
use card_model::{CardType, CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Pearl Judge";
const JUDGE: &str = "Name:Test Pearl Judge\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
A:AB$ ChooseCard | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | Ultimate$ True | Defined$ Opponent | Choices$ Permanent | ChooseEach$ Artifact & Battle & Creature & Enchantment & Land & Planeswalker | ControlledByPlayer$ Chooser | Mandatory$ True | Reveal$ True | SubAbility$ Rest | SpellDescription$ Text.\n\
SVar:Rest:DB$ SacrificeAll | ValidCards$ Permanent.nonChosenCard+OppCtrl | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearChosenCard$ True\nOracle:Text.";
const PICK: &str = "Name:Test Pearl Verdict\nManaCost:0\nTypes:Sorcery\n\
A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Keep | SubAbility$ Rest | SpellDescription$ Text.\n\
SVar:Keep:DB$ ChooseCard | Defined$ You | Choices$ Permanent | ChooseEach$ Artifact & Creature & Enchantment & Planeswalker | ControlledByPlayer$ Remembered | RememberChosen$ True | Mandatory$ True | Reveal$ True\n\
SVar:Rest:DB$ SacrificeAll | ValidCards$ Permanent.nonLand+!IsRemembered | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const SHRINE: &str = "Name:Test Pearl Shrine\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Keep | TriggerDescription$ Text.\n\
SVar:Keep:DB$ ChooseCard | Defined$ Player | Choices$ Permanent.nonLand | ChooseEach$ Artifact & Creature & Enchantment & Planeswalker | ControlledByPlayer$ Chooser | Mandatory$ True | Reveal$ True | SubAbility$ Rest\n\
SVar:Rest:DB$ SacrificeAll | ValidCards$ Permanent.nonLand+nonChosenCard | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearChosenCard$ True\nOracle:Text.";
const TWO: &str = "Name:Test Pearl Cull\nManaCost:0\nTypes:Sorcery\nA:SP$ ChooseCard | Defined$ Player | Choices$ Permanent | ChooseEach$ Artifact & Creature | ControlledByPlayer$ Chooser | Mandatory$ True | Reveal$ True | SubAbility$ Rest | SpellDescription$ Text.\nSVar:Rest:DB$ SacrificeAll | ValidCards$ Permanent.nonChosenCard\nOracle:Text.";
const GOLEM: &str =
    "Name:Test Pearl Guard\nManaCost:3\nTypes:Artifact Creature Golem\nPT:2/2\nOracle:";
const BEAR: &str = "Name:Test Pearl Cub\nManaCost:1\nTypes:Creature Bear\nPT:1/1\nOracle:";
const RELIC: &str =
    "Name:Test Pearl Lamp\nManaCost:2\nTypes:Artifact\nK:Indestructible\nOracle:Indestructible";
const MINE: &str = "Name:Test Pearl Mine\nManaCost:no cost\nTypes:Artifact Land\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                JUDGE,
                PICK,
                SHRINE,
                TWO,
                GOLEM,
                BEAR,
                RELIC,
                MINE,
                KEEPER,
                "Name:Test Pearl Grove\nManaCost:no cost\nTypes:Land Creature Forest Dryad\nPT:1/1\nOracle:",
            ],
            &[],
        ),
        703,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn keep(s: &mut Script, id: ObjectId) {
    s.pick("survivor", |_, o| *o == OptionDesc::Card { card: id });
}
#[test]
fn cr_101_4a_one_opponent_finishes_before_the_next_and_can_repeat_the_same_choice() {
    for repeated in [false, true] {
        let mut sc = scene();
        let judge = sc.card(A, Battlefield, NAME);
        sc.counters(judge, CounterKind::LOYALTY, 4);
        let ours = sc.cards(A, Battlefield, &["Forest", "Island"]);
        let golem = sc.card(B, Battlefield, "Test Pearl Guard");
        let relic = sc.card(B, Battlefield, "Test Pearl Lamp");
        let bear = sc.card(B, Battlefield, "Test Pearl Cub");
        let island = sc.card(C, Battlefield, "Island");
        sc.card(C, Battlefield, "Forest");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(judge)).join(" ");
        assert!(
            words
                .to_lowercase()
                .contains("each opponent chooses a permanent they control of each permanent type"),
            "{words}"
        );
        s.activate(NAME).pay().pass_all();
        assert_eq!(s.who(), B);
        assert_eq!(
            s.kind(),
            ChoiceKind::KeepPermanent {
                controller: B,
                kind: CardType::Artifact
            }
        );
        keep(&mut s, golem);
        assert_eq!(s.who(), B);
        assert_eq!(
            s.kind(),
            ChoiceKind::KeepPermanent {
                controller: B,
                kind: CardType::Creature
            }
        );
        keep(&mut s, if repeated { golem } else { bear });
        assert_eq!(s.who(), C);
        assert_eq!(
            s.kind(),
            ChoiceKind::KeepPermanent {
                controller: C,
                kind: CardType::Land
            }
        );
        let earlier = if repeated {
            vec![golem]
        } else {
            vec![golem, bear]
        };
        assert_eq!(player_view(&s.st, C).public_choices, [(B, earlier)]);
        assert!(s.st.objects.contains_key(&relic));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            keep(g, island);
            assert!(ours.iter().all(|id| g.st.objects.contains_key(id)));
            assert!(g.st.objects.contains_key(&golem));
            assert_eq!(g.st.objects.contains_key(&bear), !repeated);
            assert!(g.find(B, Graveyard, "Test Pearl Lamp").is_some());
            assert_eq!(
                g.count(|e| matches!(e, Event::Sacrificed { .. })),
                2 + usize::from(repeated)
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_205_2_lands_are_legal_choices_for_the_caster_but_never_sacrificed() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Pearl Verdict");
    let mine = sc.card(B, Battlefield, "Test Pearl Mine");
    sc.card(B, Battlefield, "Test Pearl Lamp");
    let mut s = Script::new(sc.build());
    s.cast("Test Pearl Verdict").pay().pass_all();
    assert_eq!(s.who(), A);
    assert_eq!(
        s.kind(),
        ChoiceKind::KeepPermanent {
            controller: B,
            kind: CardType::Artifact
        }
    );
    keep(&mut s, mine);
    assert!(s.st.objects.contains_key(&mine));
    assert!(s.find(B, Graveyard, "Test Pearl Lamp").is_some());
}
#[test]
fn cr_609_3_only_nonlands_are_chosen_for_a_nonland_entry_trigger() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Pearl Shrine");
    let mine = sc.card(B, Battlefield, "Test Pearl Mine");
    let lamp = sc.card(B, Battlefield, "Test Pearl Lamp");
    let split = sc.card(B, Battlefield, "Test Pearl Guard");
    let mut s = Script::new(sc.build());
    s.cast("Test Pearl Shrine").pay().pass_all().pass_all();
    assert_eq!(s.who(), B);
    assert_eq!(
        s.options(),
        [lamp, split].map(|card| OptionDesc::Card { card })
    );
    keep(&mut s, split);
    assert!(s.st.objects.contains_key(&mine));
    assert!(s.st.objects.contains_key(&split));
    assert!(!s.st.objects.contains_key(&lamp));
}
#[test]
fn cr_701_21a_all_types_outside_the_chosen_list_are_sacrificed() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Pearl Cull");
    sc.card(A, Battlefield, "Island");
    sc.card(C, Battlefield, "Test Pearl Guard");
    let mut s = Script::new(sc.build());
    s.cast("Test Pearl Cull").pay().pass_all();
    assert!(s.find(A, Graveyard, "Island").is_some());
    assert!(s.find(C, Battlefield, "Test Pearl Guard").is_some());
}
#[test]
fn refuse_inconsistent_players_scopes_or_cleanup() {
    for bad in [
        JUDGE.replace("Defined$ Opponent", "Defined$ Player"),
        PICK.replace("nonLand+!IsRemembered", "!IsRemembered"),
        JUDGE.replace("Mandatory$ True", "Mandatory$ False"),
        SHRINE.replace("ClearChosenCard", "ClearRemembered"),
        TWO.replace("Artifact & Creature", "Artifact & Instant"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
const KEEPER:&str="Name:Test Pearl Regent
ManaCost:3
Types:Legendary Planeswalker
Loyalty:5
A:AB$ RepeatEach | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | RepeatPlayers$ Player | RepeatSubAbility$ Pick | SubAbility$ Cull | SpellDescription$ Text.
SVar:Pick:DB$ ChooseCard | Defined$ You | Choices$ Creature | ControlledByPlayer$ Remembered | ChoiceTitle$ Pick one | Mandatory$ True | Reveal$ True | ImprintChosen$ True
SVar:Cull:DB$ SacrificeAll | ValidCards$ Creature.!IsImprinted | SubAbility$ Done
SVar:Done:DB$ Cleanup | ClearChosenCard$ True | ClearImprinted$ True
Oracle:Text.";
#[test]
fn cr_608_2c_ability_controller_selects_each_survivor_before_any_sacrifice() {
    let mut sc = scene();
    let judge = sc.card(A, Battlefield, "Test Pearl Regent");
    sc.counters(judge, CounterKind::LOYALTY, 5);
    let ours = sc.cards(A, Battlefield, &["Test Pearl Guard", "Test Pearl Grove"]);
    let others = sc.cards(C, Battlefield, &["Test Pearl Guard", "Test Pearl Cub"]);
    let lamp = sc.card(B, Battlefield, "Test Pearl Lamp");
    let mut s = Script::new(sc.build());
    s.activate("Test Pearl Regent").pay().pass_all();
    for (p, saved) in [(A, ours[0]), (C, others[1])] {
        assert_eq!(s.who(), A);
        assert_eq!(
            s.kind(),
            ChoiceKind::KeepPermanent {
                controller: p,
                kind: CardType::Creature
            }
        );
        assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
        keep(&mut s, saved);
    }
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 2);
    for id in [lamp, judge, ours[0], others[1]] {
        assert!(s.st.objects.contains_key(&id));
    }
    assert!(s.find(A, Graveyard, "Test Pearl Grove").is_some());
    assert!(s.find(C, Graveyard, "Test Pearl Guard").is_some());
    for bad in [
        KEEPER.replace("Defined$ You", "Defined$ Player"),
        KEEPER.replace("Creature.!", "Permanent.!"),
        KEEPER.replace("ImprintChosen$ True", "ImprintChosen$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}

// D-1873. Choosing for everyone does not pool their creature types.
const CULL:&str="Name:Test Kindred Gathering
ManaCost:0
Types:Sorcery
A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Pick | SubAbility$ Classify | SpellDescription$ Text.
SVar:Pick:DB$ ChooseCard | Defined$ You | Choices$ Creature | ControlledByPlayer$ Remembered | RememberChosen$ True | Mandatory$ True | Reveal$ True
SVar:Classify:DB$ RepeatEach | DefinedCards$ Remembered | ClearRemembered$ True | RepeatSubAbility$ Mark | SubAbility$ Cull
SVar:Mark:DB$ Pump | ImprintCards$ Valid Creature.!IsRemembered+ControlledBy RememberedController+!sharesCreatureTypeWith Remembered
SVar:Cull:DB$ SacrificeAll | ValidCards$ Creature.IsImprinted | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True
Oracle:Text.";
const BOTH: &str = "Name:Test Pearl Idol\nManaCost:2\nTypes:Creature Golem Bear\nPT:2/3\nOracle:";
const ALL: &str = "Name:Test Pearl Mirror\nManaCost:1\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
const NONE: &str = "Name:Test Pearl Mist\nManaCost:1\nTypes:Creature\nPT:1/1\nOracle:";

#[test]
fn cr_205_3m_share_only_with_your_own_chosen_creature() {
    for save_changeling in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[CULL, GOLEM, BEAR, BOTH, ALL, NONE, RELIC], &[]),
            1873,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B, C] {
            sc.library(p, "Island", 7);
        }
        let spell = sc.card(A, Hand, "Test Kindred Gathering");
        let a = sc.cards(
            A,
            Battlefield,
            &[
                "Test Pearl Guard",
                "Test Pearl Idol",
                "Test Pearl Cub",
                "Test Pearl Mirror",
            ],
        );
        let b = sc.cards(
            B,
            Battlefield,
            &[
                "Test Pearl Cub",
                "Test Pearl Guard",
                "Test Pearl Idol",
                "Test Pearl Lamp",
            ],
        );
        let c = sc.cards(
            C,
            Battlefield,
            &[
                "Test Pearl Mist",
                "Test Pearl Mirror",
                "Test Pearl Mist",
                "Test Pearl Cub",
            ],
        );
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            words.contains("you choose a creature") && words.contains("share a creature type"),
            "{words}"
        );
        s.cast("Test Kindred Gathering").pay().pass_all();
        assert_eq!(
            (s.who(), s.kind()),
            (
                A,
                ChoiceKind::KeepPermanent {
                    controller: A,
                    kind: CardType::Creature
                }
            )
        );
        keep(&mut s, a[0]);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            for (p, id) in [(B, b[0]), (C, c[usize::from(save_changeling)])] {
                assert_eq!(
                    (g.who(), g.kind()),
                    (
                        A,
                        ChoiceKind::KeepPermanent {
                            controller: p,
                            kind: CardType::Creature
                        }
                    )
                );
                assert!(g.st.objects.contains_key(&a[2]));
                assert_eq!(g.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
                keep(g, id);
            }
            for id in [a[0], a[1], a[3], b[0], b[2], b[3]] {
                assert!(g.st.objects.contains_key(&id));
            }
            for id in [a[2], b[1], c[2]] {
                assert!(!g.st.objects.contains_key(&id));
            }
            assert_eq!(g.st.objects.contains_key(&c[0]), !save_changeling);
            assert_eq!(g.st.objects.contains_key(&c[1]), save_changeling);
            assert_eq!(g.st.objects.contains_key(&c[3]), save_changeling);
            assert_eq!(
                g.count(|e| matches!(e, Event::Sacrificed { .. })),
                if save_changeling { 4 } else { 5 }
            );
            g.st.check_invariants().unwrap();
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn reject_other_choosers_inverted_filters_or_different_cleanup() {
    assert!(forge_test_blockers(CULL).is_empty());
    for bad in [
        CULL.replace("Defined$ You", "Defined$ Remembered"),
        CULL.replace("ControlledBy RememberedController+", ""),
        CULL.replace("!sharesCreatureTypeWith", "sharesCreatureTypeWith"),
        CULL.replace("Creature.IsImprinted", "Card.IsImprinted"),
        CULL.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

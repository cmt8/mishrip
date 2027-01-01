//! D-239. See docs/rules-notes/d239-tap-mana.md. Invented scripts only.
use engine_core::events::TapCause;
use engine_core::mana::ManaType::{self, Blue, Colorless, Green, Red};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DRUM: &str = "Name:Test Gong\nManaCost:1\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ T tapXType<1/Creature> | Produced$ Any | SpellDescription$ Text.\nOracle:Text.";
const ELF: &str = "Name:Test Reed Player\nManaCost:G\nTypes:Creature Elf\nPT:1/1\n\
    A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const FINCH: &str = "Name:Test Finch\nManaCost:W\nTypes:Creature Bird\nPT:1/1\nOracle:";
const PAIR: &str = "Name:Test Choir\nManaCost:3\nTypes:Creature Elf\nPT:2/2\n\
    A:AB$ Mana | Cost$ tapXType<2/Creature> | Produced$ Any | SpellDescription$ Text.\nOracle:Text.";
const HORN: &str = "Name:Test Horn\nManaCost:1\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ tapXType<1/Elf> | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
const LENS: &str = "Name:Test Lens\nManaCost:2\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ 1 T | Produced$ U R | SpellDescription$ Text.\nOracle:Text.";

fn spell(cost: &str) -> String {
    format!(
        "Name:Test Chorus\nManaCost:{cost}\nTypes:Sorcery\n\
        A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text."
    )
}

fn setup(extra: &[&str]) -> Scenario {
    let mut all = vec![DRUM, ELF, FINCH, HORN, PAIR, LENS];
    all.extend_from_slice(extra);
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 239);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn offered(s: &Script, id: ObjectId, t: ManaType) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,mana,..} if *source==id && *mana==t))
}
fn can_pick(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Card{card} if *card==id))
}
fn choose(s: &mut Script, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
    s.pick(
        "tap this permanent",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==id),
    );
}
fn pool(s: &Script, t: ManaType) -> u32 {
    s.st.player(A).mana_pool.amounts[t.index()]
}

#[test]
fn a_single_elf_cannot_supply_green_and_pay_the_other_tap() {
    for bird in [false, true] {
        let mut sc = setup(&[&spell("G U")]);
        let gong = sc.card(A, Battlefield, "Test Gong");
        let elf = sc.card(A, Battlefield, "Test Reed Player");
        let their = sc.card(B, Battlefield, "Test Finch");
        let tapped = sc.card(A, Battlefield, "Test Finch");
        sc.tapped(tapped);
        let ours = bird.then(|| sc.card(A, Battlefield, "Test Finch"));
        if let Some(id) = ours {
            sc.sick(id);
        }
        sc.card(A, Hand, "Test Chorus");
        let mut s = Script::new(sc.build());
        assert!(offered(&s, gong, Blue));
        assert_eq!(s.can_cast("Test Chorus"), bird);
        if let Some(id) = ours {
            s.cast("Test Chorus");
            assert!(offered(&s, elf, Green));
            assert!(offered(&s, gong, Blue));
            assert!(!offered(&s, gong, Red));
            s.tap("Test Gong", Blue);
            for other in [elf, their, tapped] {
                assert!(!can_pick(&s, other));
            }
            choose(&mut s, id);
            s.pay().pass_all();
            assert_eq!(s.st.player(A).life, 43);
            assert!(s.st.object(gong).tapped && s.st.object(elf).tapped && s.st.object(id).tapped);
            assert!(!s.st.object(their).tapped);
        }
    }
}

#[test]
fn tap_symbol_and_written_cost_exclude_each_other_and_only_symbol_needs_haste() {
    let copy = DRUM
        .replace("Test Gong", "Test Gong Bird")
        .replace("Types:Artifact", "Types:Creature Bird\nPT:1/1");
    for (sick, other) in [(false, false), (false, true), (true, true)] {
        let mut sc = setup(&[&copy]);
        let bird = sc.card(A, Battlefield, "Test Gong Bird");
        if sick {
            sc.sick(bird);
        }
        let finch = other.then(|| sc.card(A, Battlefield, "Test Finch"));
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, bird, Green), other && !sick);
        if !sick && let Some(id) = finch {
            s.tap("Test Gong Bird", Green);
            assert!(!can_pick(&s, bird));
            choose(&mut s, id);
            assert_eq!(pool(&s, Green), 1);
            assert_eq!(
                s.count(
                    |e| matches!(e,Event::Tapped {object,cause:TapCause::Mana} if *object==bird)
                ),
                1
            );
            assert_eq!(
                s.count(|e| matches!(e,Event::Tapped {object,cause:TapCause::Cost} if *object==id)),
                1
            );
        }
    }
}

#[test]
fn repeated_groups_can_tap_their_own_new_source_and_resume_mid_payment() {
    for n in 1..=4 {
        let mut sc = setup(&[&spell("U R")]);
        let source = sc.card(A, Battlefield, "Test Choir");
        sc.sick(source);
        let birds: Vec<_> = (0..n - 1)
            .map(|_| sc.card(A, Battlefield, "Test Finch"))
            .collect();
        sc.card(A, Hand, "Test Chorus");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Chorus"), n == 4);
        assert_eq!(offered(&s, source, Red), n >= 2);
        if n == 4 {
            s.cast("Test Chorus").tap("Test Choir", Blue);
            choose(&mut s, source);
            assert!(!can_pick(&s, source));
            assert!(!s.st.object(source).tapped);
            let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
            for game in [&mut s, &mut resumed] {
                choose(game, birds[0]);
                assert!(game.st.object(source).tapped);
                assert!(offered(game, source, Red));
                game.tap("Test Choir", Red);
                choose(game, birds[1]);
                choose(game, birds[2]);
                game.pay().pass_all();
                assert_eq!(game.st.player(A).life, 43);
                assert_eq!(
                    game.count(|e| matches!(
                        e,
                        Event::Tapped {
                            cause: TapCause::Mana,
                            ..
                        }
                    )),
                    0
                );
                assert!(!offered(game, source, Red));
            }
            assert_eq!(s.st.state_hash(), resumed.st.state_hash());
        }
    }
}

#[test]
fn overlapping_groups_preserve_the_only_elf_on_either_activation_order() {
    for horn_first in [true, false] {
        let mut sc = setup(&[&spell("U R")]);
        sc.cards(A, Battlefield, &["Test Gong", "Test Horn"]);
        let elf = sc.card(A, Battlefield, "Test Reed Player");
        let bird = sc.card(A, Battlefield, "Test Finch");
        sc.card(A, Hand, "Test Chorus");
        let mut s = Script::new(sc.build());
        s.cast("Test Chorus");
        if horn_first {
            s.tap("Test Horn", Red);
            choose(&mut s, elf);
        }
        s.tap("Test Gong", Blue);
        assert!(!can_pick(&s, elf));
        choose(&mut s, bird);
        if !horn_first {
            s.tap("Test Horn", Red);
            choose(&mut s, elf);
        }
        s.pay().pass_all();
        assert_eq!(s.st.player(A).life, 43);
    }
}

#[test]
fn mana_taps_are_reserved_alongside_the_abilitys_own_tap_cost() {
    const BOOK: &str = "Name:Test Songbook\nManaCost:2\nTypes:Artifact\n\
        A:AB$ Draw | Cost$ U T tapXType<1/Elf> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
    for extra in [false, true] {
        let mut sc = setup(&[BOOK]);
        let book = sc.card(A, Battlefield, "Test Songbook");
        sc.card(A, Battlefield, "Test Gong");
        let elf = sc.card(A, Battlefield, "Test Reed Player");
        let finch = extra.then(|| sc.card(A, Battlefield, "Test Finch"));
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==book)),
            extra
        );
        if let Some(finch) = finch {
            s.activate("Test Songbook").tap("Test Gong", Blue);
            assert!(!can_pick(&s, elf));
            choose(&mut s, finch);
            s.pay();
            choose(&mut s, elf);
            s.pass_all();
            assert!(s.st.object(book).tapped);
            assert_eq!(s.st.zones.hands[0].len(), 1);
        }
    }
}

#[test]
fn a_written_tap_can_supply_a_mana_abilitys_own_mana_cost() {
    let mut sc = setup(&[&spell("U R")]);
    sc.cards(A, Battlefield, &["Test Gong", "Test Lens"]);
    let bird = sc.card(A, Battlefield, "Test Finch");
    sc.card(A, Hand, "Test Chorus");
    let mut s = Script::new(sc.build());
    s.cast("Test Chorus").tap("Test Gong", Green);
    choose(&mut s, bird);
    s.pay().pass_all();
    assert_eq!(s.st.player(A).life, 43);
}

#[test]
fn written_taps_trigger_as_a_group_but_do_not_count_as_tapped_for_mana() {
    const BONUS: &str = "Name:Test Refrain\nManaCost:1\nTypes:Enchantment\n\
        T:Mode$ TapsForMana | ValidCard$ Creature | Activator$ You | Execute$ More | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\n\
        SVar:More:DB$ Mana | Produced$ G | Amount$ 1\n\
        T:Mode$ Taps | ValidCard$ Creature.YouCtrl | IsPresent$ Creature.YouCtrl+untapped | PresentCompare$ EQ0 | Execute$ Gain | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
        SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
    let mut sc = setup(&[BONUS]);
    sc.card(A, Battlefield, "Test Refrain");
    let a = sc.card(A, Battlefield, "Test Choir");
    let b = sc.card(A, Battlefield, "Test Finch");
    let mut s = Script::new(sc.build());
    s.tap("Test Choir", Blue);
    choose(&mut s, a);
    choose(&mut s, b);
    assert_eq!(pool(&s, Blue), 1);
    assert_eq!(pool(&s, Green), 0);
    assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 2);
    let pos = s
        .events
        .iter()
        .position(|e| matches!(e, Event::Triggered { .. }))
        .unwrap();
    assert_eq!(
        s.events[..pos]
            .iter()
            .filter(|e| matches!(e, Event::Tapped { .. }))
            .count(),
        2
    );
}

#[test]
fn multiple_units_obey_the_restriction_on_the_resulting_mana() {
    let plate = HORN.replace("Test Horn", "Test Plate").replace(
        "Produced$ R",
        "Produced$ C | Amount$ 2 | RestrictValid$ Spell.Artifact",
    );
    let mut sc = setup(&[&plate, &spell("2")]);
    sc.cards(A, Battlefield, &["Test Plate", "Test Reed Player"]);
    sc.cards(A, Hand, &["Test Chorus", "Test Lens"]);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Chorus"));
    s.cast("Test Lens").tap("Test Plate", Colorless);
    let elf = s.find(A, Battlefield, "Test Reed Player").unwrap();
    choose(&mut s, elf);
    s.pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Lens").is_some());
}

#[test]
fn do_not_drop_extra_costs_or_unhandled_qualifiers() {
    for c in [
        "T tapXType<0/Creature>",
        "T tapXType<X/Creature>",
        "1 T tapXType<1/Creature>",
        "T tapXType<1/Creature> PayLife<1>",
        "T tapXType<1/Creature> | ValidCards$ Artifact",
    ] {
        assert!(
            !forge_test_blockers(&DRUM.replace("T tapXType<1/Creature>", c)).is_empty(),
            "{c}"
        );
    }
}

// Follow every offered branch in a small payment, including a choice
// inside the mana ability and the taps for payment that follow it.
fn completions(s: &Script) -> usize {
    if s.kind() == ChoiceKind::Priority {
        let mut game = Script::new(s.st.clone());
        game.pass_all();
        assert_eq!(game.st.player(A).life, 43);
        return 1;
    }
    assert!(matches!(
        s.kind(),
        ChoiceKind::PayMana | ChoiceKind::TapForCost
    ));
    assert!(!s.options().is_empty());
    let mut total = 0;
    for i in 0..s.options().len() {
        let mut game = Script::new(s.st.clone());
        game.respond(engine_core::Response::Pick(vec![i]));
        total += completions(&game);
    }
    total
}

#[test]
fn convoke_and_improvise_share_the_same_untapped_resources() {
    for keyword in ["Convoke", "Improvise"] {
        let card = spell("1 U").replace("A:SP", &format!("K:{keyword}\nA:SP"));
        for enough in [false, true] {
            let mut sc = setup(&[&card]);
            let gong = sc.card(A, Battlefield, "Test Gong");
            sc.card(A, Battlefield, "Test Finch");
            if enough {
                sc.card(
                    A,
                    Battlefield,
                    if keyword == "Convoke" {
                        "Test Finch"
                    } else {
                        "Test Horn"
                    },
                );
            }
            sc.card(A, Hand, "Test Chorus");
            let mut s = Script::new(sc.build());
            assert_eq!(s.can_cast("Test Chorus"), enough);
            if enough {
                s.cast("Test Chorus");
                assert!(
                    !s.has(|_, o| matches!(o,OptionDesc::TapToPay{source,..} if *source==gong))
                );
                // CR 601.2g–h. The Gong must make blue first.
                // With convoke either Finch can be tapped for its
                // activation. With improvise there is only one Finch.
                assert!(s.options().iter().all(
                    |o| matches!(o,OptionDesc::TapForMana{source,mana:Blue,..}if *source==gong)
                ));
                assert_eq!(completions(&s), if keyword == "Convoke" { 2 } else { 1 });
            }
        }
    }
}

#[test]
fn the_creature_tapped_for_mana_can_then_be_sacrificed_to_the_spell() {
    use engine_core::zones::Zone::Graveyard;
    let sacrifice = spell("U").replace("LifeAmount$", "Cost$ U Sac<1/Creature> | LifeAmount$");
    let mut sc = setup(&[&sacrifice]);
    sc.card(A, Battlefield, "Test Gong");
    let id = sc.card(A, Battlefield, "Test Finch");
    sc.card(A, Hand, "Test Chorus");
    let mut s = Script::new(sc.build());
    s.cast("Test Chorus").tap("Test Gong", Blue);
    choose(&mut s, id);
    s.pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    s.pick(
        "sacrifice the tapped bird",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==id),
    )
    .pass_all();
    assert!(s.find(A, Graveyard, "Test Finch").is_some());
    assert_eq!(s.st.player(A).life, 43);
}

#[test]
fn preserve_the_only_matching_permanent_after_the_first_pick_of_a_pair() {
    let mut sc = setup(&[&spell("U R")]);
    let pair = sc.card(A, Battlefield, "Test Choir");
    sc.card(A, Battlefield, "Test Horn");
    let b = sc.card(A, Battlefield, "Test Finch");
    let c = sc.card(A, Battlefield, "Test Finch");
    sc.card(A, Hand, "Test Chorus");
    let mut s = Script::new(sc.build());
    s.cast("Test Chorus").tap("Test Choir", Blue);
    assert!(!can_pick(&s, pair));
    choose(&mut s, b);
    assert!(!can_pick(&s, pair));
    assert_eq!(s.options().len(), 1);
    choose(&mut s, c);
    s.tap("Test Horn", Red);
    choose(&mut s, pair);
    s.pay().pass_all();
    assert_eq!(s.st.player(A).life, 43);
}

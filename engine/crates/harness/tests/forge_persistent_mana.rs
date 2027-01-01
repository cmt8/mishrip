//! D-400. Invented scripts. See docs/rules-notes/d400-persistent-mana.md.
use engine_core::mana::ManaType::{Colorless, Green, Red};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FURNACE: &str = "Name:Test Amber Furnace\nManaCost:2\nTypes:Artifact\n\
    T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Glow | TriggerDescription$ Text.\n\
    SVar:Glow:DB$ Mana | Produced$ R | PersistentMana$ True\nOracle:Text.";
const DRAGON: &str = "Name:Test Ember Dragon\nManaCost:2 R\nTypes:Creature Dragon\nPT:3/3\n\
    T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Glow | TriggerDescription$ Text.\n\
    SVar:Glow:DB$ Mana | Produced$ Combo Any | Amount$ N | PersistentMana$ True | RestrictValid$ Spell\n\
    SVar:N:Count$Valid Creature.attacking$CardPower\nOracle:Text.";
const SPELL: &str = "Name:Test Sparkle\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const RED: &str = "Name:Test Ember Salve\nManaCost:R\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const PRICE: &str = "Name:Test Flint\nManaCost:1\nTypes:Sorcery\n\
    A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const STONE: &str = "Name:Test Glowing Glass\nManaCost:1\nTypes:Artifact\n\
    A:AB$ GainLife | Cost$ 1 | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Quench\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn setup(producer: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[producer, SPELL, RED, PRICE, STONE, KILL], &[]),
        400,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn go(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..80 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(Vec::new()))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("missed {step:?}");
}

#[test]
fn cr_500_5_only_this_mana_survives_and_it_expires_in_cleanup() {
    let mut sc = setup(FURNACE);
    sc.cards(A, Battlefield, &["Test Amber Furnace", "Mountain"]);
    sc.card(A, Hand, "Test Sparkle");
    sc.card(B, Hand, "Test Quench");
    let mut s = Script::new(sc.build());
    s.cast("Test Sparkle");
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    s.pass()
        .cast("Test Quench")
        .target("Test Amber Furnace")
        .pass_all()
        .pass_all()
        .pass_all();
    s.tap("Mountain", Red);
    assert_eq!(s.st.player(A).mana_pool.total(), 2);
    for p in [A, B] {
        let v = player_view(&s.st, p);
        let notes = &v.players[0].carried_mana;
        assert_eq!(notes.len(), 1);
        assert!(notes[0].persistent);
        assert!(!notes[0].restricted);
        assert_eq!(notes[0].mana, Red);
    }
    go(&mut s, A, Step::End);
    assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], 1);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::ManaEmptied {
                player: A,
                amount: 1
            }
        )),
        1
    );
    go(&mut s, B, Step::Upkeep);
    assert!(s.st.player(A).rider_mana.is_empty());
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::ManaEmptied {
                player: A,
                amount: 1
            }
        )),
        2
    );
}

#[test]
fn cr_601_2h_choose_which_red_unit_to_spend() {
    for keep in [true, false] {
        let mut sc = setup(FURNACE);
        sc.cards(A, Battlefield, &["Test Amber Furnace", "Mountain"]);
        sc.cards(A, Hand, &["Test Sparkle", "Test Ember Salve"]);
        sc.card(B, Hand, "Test Quench");
        let mut s = Script::new(sc.build());
        s.cast("Test Sparkle").pass_all().pass_all().pass();
        s.cast("Test Quench")
            .target("Test Amber Furnace")
            .pass_all();
        s.tap("Mountain", Red).cast("Test Ember Salve");
        assert_eq!(s.kind(), ChoiceKind::SpendMana { mana: Red });
        s.respond(Response::Allocate(if keep {
            vec![1, 0]
        } else {
            vec![0, 1]
        }))
        .pass_all();
        go(&mut s, A, Step::BeginningOfCombat);
        assert_eq!(s.st.player(A).mana_pool.total(), u32::from(keep));
    }
}

#[test]
fn cr_106_6_allocate_attack_mana_and_spend_it_only_on_spells() {
    let mut sc = setup(DRAGON);
    sc.turn(A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, "Test Ember Dragon");
    let glass = sc.card(A, Battlefield, "Test Glowing Glass");
    sc.card(A, Hand, "Test Ember Salve");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::ManaCombination);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        let shares = g
            .options()
            .iter()
            .map(|o| match o {
                OptionDesc::Mana { mana: Red } => 1,
                OptionDesc::Mana { mana: Green } => 2,
                _ => 0,
            })
            .collect();
        g.respond(Response::Allocate(shares));
        go(g, A, Step::PostcombatMain);
        let v = player_view(&g.st, B);
        assert_eq!(v.players[0].restricted_mana[Red.index()], 1);
        assert_eq!(v.players[0].restricted_mana[Green.index()], 2);
        assert!(!g.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==glass)));
        g.cast("Test Ember Salve").pay().pass_all();
        assert_eq!(g.st.player(A).life, 21);
        go(g, B, Step::Upkeep);
        assert!(g.st.player(A).restricted_mana.is_empty());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn cr_106_6_colorless_mana_can_pay_for_artifacts_and_activated_abilities() {
    let source = FURNACE.replace(
        "Produced$ R",
        "Produced$ C | RestrictValid$ CantCastNonArtifactSpells",
    );
    for activate in [true, false] {
        let mut sc = setup(&source);
        let glass = sc.card(A, Battlefield, "Test Glowing Glass");
        sc.card(A, Battlefield, "Test Amber Furnace");
        sc.cards(
            A,
            Hand,
            &["Test Sparkle", "Test Flint", "Test Glowing Glass"],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Sparkle").pass_all().pass_all();
        go(&mut s, A, Step::PostcombatMain);
        assert_eq!(
            player_view(&s.st, B).players[0].restricted_mana[Colorless.index()],
            1
        );
        assert!(s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==glass)));
        assert!(!s.can_cast("Test Flint"));
        assert!(s.can_cast("Test Glowing Glass"));
        if activate {
            s.activate("Test Glowing Glass").pass_all();
            assert_eq!(s.st.player(A).life, 23);
        } else {
            s.cast("Test Glowing Glass");
            assert!(s.st.player(A).restricted_mana.is_empty());
        }
    }
}

fn filter_setup(nested: bool) -> Script {
    let source = FURNACE.replace(
        "Produced$ R",
        "Produced$ C | RestrictValid$ CantCastNonArtifactSpells",
    );
    let finisher = PRICE.replace(
        "ManaCost:1",
        if nested { "ManaCost:1 R" } else { "ManaCost:1" },
    );
    let filter = "Name:Test Glass Lens\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ 1 T | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
    let bottle = "Name:Test Glass Bottle\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&source, SPELL, &finisher, filter, bottle], &[]),
        402,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Battlefield,
        &["Test Amber Furnace", "Test Glass Lens", "Test Glass Bottle"],
    );
    sc.cards(A, Hand, &["Test Sparkle", "Test Flint"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Sparkle")
        .pass_all()
        .pass_all()
        .tap("Test Glass Bottle", Colorless);
    s
}

#[test]
fn cr_605_3a_spending_retained_and_ordinary_colorless_on_a_mana_ability() {
    for keep in [true, false] {
        let mut s = filter_setup(false);
        s.tap("Test Glass Lens", Red);
        assert_eq!(s.kind(), ChoiceKind::SpendMana { mana: Colorless });
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            let allocation = g
                .options()
                .iter()
                .map(|o| match o {
                    OptionDesc::PoolMana {
                        restricted,
                        persistent,
                        ..
                    } => {
                        assert_eq!(restricted, persistent);
                        u32::from(*restricted != keep)
                    }
                    _ => panic!("wrong mana option"),
                })
                .collect();
            g.respond(Response::Allocate(allocation));
            assert_eq!(g.st.player(A).mana_pool.amounts[Red.index()], 1);
            go(g, A, Step::PostcombatMain);
            assert_eq!(g.st.player(A).restricted_mana.len(), usize::from(keep));
            assert_eq!(g.st.player(A).mana_pool.total(), 0);
            assert!(!g.can_cast("Test Flint"));
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}

#[test]
fn cr_601_2g_filter_on_the_way_to_a_nonartifact_spell_must_leave_it_payable() {
    let mut s = filter_setup(true);
    s.cast("Test Flint").tap("Test Glass Lens", Red);
    // Only the retained restricted unit can be spent on the filter.
    // The ordinary unit is needed for the generic part of the spell.
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.player(A).restricted_mana.is_empty());
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 23);
}

#[test]
fn cr_106_4_all_colors_in_a_fixed_bundle_persist() {
    let source = FURNACE.replace("Produced$ R", "Produced$ R R G");
    let mut sc = setup(&source);
    sc.card(A, Battlefield, "Test Amber Furnace");
    sc.card(A, Hand, "Test Sparkle");
    let mut s = Script::new(sc.build());
    s.cast("Test Sparkle").pass_all().pass_all();
    go(&mut s, A, Step::End);
    assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], 2);
    assert_eq!(s.st.player(A).mana_pool.amounts[Green.index()], 1);
}

#[test]
fn unsupported_durations_recipients_and_spending_stay_blocked() {
    for bad in [
        FURNACE.replace("PersistentMana$ True", "PersistentMana$ Maybe"),
        FURNACE.replace("Produced$ R", "Produced$ R | Defined$ Opponent"),
        DRAGON.replace("RestrictValid$ Spell", "RestrictValid$ Activated"),
        FURNACE.replace("Produced$ R", "Produced$ R | SubAbility$ Later")
            + "\nSVar:Later:DB$ GainLife | LifeAmount$ 1",
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

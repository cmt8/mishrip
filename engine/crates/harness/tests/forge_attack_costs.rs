//! Costs to attack (D-099): "creatures can't attack you unless their controller pays …".
//! Invented cards in Forge's format. Rules text:
//! docs/rules-notes/508.1g-j-509.1d-f-costs-to-attack.md (CR 508.1, 508.1d, 508.1h–j, 734.1,
//! 118.3).

use engine_core::client::{EventView, Seat};
use engine_core::declaration::Refusal;
use engine_core::events::Event;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, GameConfig, GameState, ObjectId, OptionDesc, PlayerId, Primitive, Response,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const P3: PlayerId = PlayerId(3);

const TAX: &str = "Name:Test Tax Wall\nManaCost:2 W\nTypes:Enchantment\n\
    S:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 2 | Description$ Creatures can't attack you unless their controller pays {2} for each creature they control that's attacking you.\n\
    Oracle:Creatures can't attack you unless their controller pays {2} for each creature they control that's attacking you.";
const PRISON: &str = "Name:Test Prison Wall\nManaCost:2 W\nTypes:Enchantment\n\
    S:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You,Planeswalker.YouCtrl | Cost$ 1 | Description$ Creatures can't attack you or planeswalkers you control unless their controller pays {1} for each of those creatures.\n\
    Oracle:Creatures can't attack you or planeswalkers you control unless their controller pays {1} for each of those creatures.";
const SPHERE: &str = "Name:Test Tax Sphere\nManaCost:4 W\nTypes:Enchantment\n\
    S:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You,Planeswalker.YouCtrl | Cost$ X | Description$ Creatures can't attack you or planeswalkers you control unless their controller pays {X} for each of those creatures, where X is the number of enchantments you control.\n\
    SVar:X:Count$Valid Enchantment.YouCtrl\n\
    Oracle:Creatures can't attack you or planeswalkers you control unless their controller pays {X} for each of those creatures, where X is the number of enchantments you control.";
const TOLL: &str = "Name:Test Toll Ogre\nManaCost:1 R\nTypes:Creature Ogre\nPT:4/4\n\
    S:Mode$ CantAttackUnless | ValidCard$ Card.Self | Cost$ 1 | Description$ CARDNAME can't attack unless its controller pays {1}.\n\
    Oracle:This creature can't attack unless its controller pays {1}.";
const PLAIN: &str = "Name:Test Toll Bear\nManaCost:1 G\nTypes:Creature Bear\nPT:2/2\nOracle:";

fn scenario(players: usize, cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(players as u8),
        forge_test_catalog(cards, &[]),
        51,
    );
    for p in 0..players {
        sc.library(PlayerId(p as u8), "Forest", 20);
    }
    sc
}

/// Pass priority, and answer anything else with the least it allows, until `done`.
fn drive_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..5_000 {
        if s.next.is_none() || done(s) {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
            continue;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("never got there");
}

fn about(o: &OptionDesc) -> Option<ObjectId> {
    match o {
        OptionDesc::Attack { attacker, .. } | OptionDesc::AttackPlaneswalker { attacker, .. } => {
            Some(*attacker)
        }
        _ => None,
    }
}

fn to_question(s: &mut Script, creature: ObjectId) {
    drive_until(s, |s| {
        s.kind() == ChoiceKind::DeclareAttackers
            && s.options().first().and_then(about) == Some(creature)
    });
}

/// To the end of the declaration: the attack questions past, at the next other decision.
fn asked(s: &Script, creature: ObjectId) -> bool {
    s.kind() == ChoiceKind::DeclareAttackers
        && s.options().first().and_then(about) == Some(creature)
}

fn min(s: &Script) -> usize {
    match s.decision().prim {
        Primitive::PickN { min, .. } => min,
        _ => panic!("a pick"),
    }
}

fn defenders(s: &Script) -> Vec<PlayerId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Attack { defender, .. } => Some(*defender),
            _ => None,
        })
        .collect()
}

fn attack(s: &mut Script, defender: PlayerId) {
    s.pick(
        "attack",
        |_, o| matches!(o, OptionDesc::Attack { defender: d, .. } if *d == defender),
    );
}

fn untapped_lands(st: &GameState, p: PlayerId) -> usize {
    st.zones
        .battlefield
        .iter()
        .filter(|id| {
            let o = st.object(**id);
            o.controller == p && !o.tapped && st.card_def(**id).name == "Mountain"
        })
        .count()
}

// CR 508.1h–j (2026-11-06): attacking a player with "can't attack you unless their controller
// pays {2} for each creature" costs {2} a creature; the total is determined once every
// attacker is chosen, then paid (mana abilities included). CR 118.3: with three lands only one
// attack can be paid for, so the second creature isn't asked; the payment can't fail.
#[test]
fn cr_508_1h_a_tax_is_paid_for_the_whole_declaration() {
    let mut sc = scenario(2, &[TAX, PLAIN]);
    sc.card(P1, Zone::Battlefield, "Test Tax Wall");
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain", "Mountain"]);
    let a = sc.card(P0, Zone::Battlefield, "Test Toll Bear");
    let b = sc.card(P0, Zone::Battlefield, "Test Toll Bear");
    sc.turn(P0, Step::PrecombatMain);
    let start = sc.build();
    let mut s = Script::new(start.clone());
    to_question(&mut s, a);
    // A client is told the cost before answering (the preview and the rules).
    let v = engine_core::player_view(&s.st, P0);
    assert_eq!(v.declaration[0].costs, [2]);
    let rules = v.declaration_rules.clone().unwrap().rules;
    assert_eq!(rules.creatures[0].choices[0].cost, 2);
    assert_eq!(rules.budget, 3);
    assert_eq!(
        rules.judge(&[Some(0), Some(0)]),
        Err(Refusal::CantPay { cost: 4, budget: 3 })
    );
    assert_eq!(min(&s), 0, "not required to pay (508.1d)");
    attack(&mut s, P1);
    assert!(!asked(&s, b), "a second attack couldn't be paid for");
    assert!(s.count(|e| matches!(e, Event::AttackCost { player, total: 2 } if *player == P0)) == 1);
    assert_eq!(s.kind(), ChoiceKind::PayMana, "an ordinary payment");
    s.pay();
    assert_eq!(untapped_lands(&s.st, P0), 1);
    assert!(
        s.count(|e| matches!(e, Event::ManaPaid { player, amount: 2, .. } if *player == P0)) == 1
    );
    assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
    // The defending player is told what was paid for the attack.
    let theirs = EventView::new(&start, Seat::Player(P1)).redact(&s.events);
    assert!(
        theirs
            .iter()
            .any(|e| matches!(e, Event::AttackCost { total: 2, .. }))
    );
}

// CR 508.1h: several such abilities add up; each creature attacking pays its own.
#[test]
fn cr_508_1h_taxes_add_up() {
    let mut sc = scenario(2, &[TAX, PLAIN]);
    sc.cards(P1, Zone::Battlefield, &["Test Tax Wall", "Test Tax Wall"]);
    sc.cards(P0, Zone::Battlefield, &["Mountain"; 4]);
    let a = sc.card(P0, Zone::Battlefield, "Test Toll Bear");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    to_question(&mut s, a);
    assert_eq!(
        engine_core::player_view(&s.st, P0).declaration[0].costs,
        [4]
    );
    attack(&mut s, P1);
    s.pay();
    assert_eq!(untapped_lands(&s.st, P0), 0);
}

// Who is taxed: "you or planeswalkers you control" is on that player only — another
// opponent can be attacked for free; the tax is shown per option.
#[test]
fn a_tax_is_on_the_player_who_imposes_it() {
    let mut sc = scenario(4, &[PRISON, PLAIN]);
    sc.card(P2, Zone::Battlefield, "Test Prison Wall");
    sc.card(P0, Zone::Battlefield, "Mountain");
    let a = sc.card(P0, Zone::Battlefield, "Test Toll Bear");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    to_question(&mut s, a);
    assert_eq!(defenders(&s), [P1, P2, P3]);
    assert_eq!(
        engine_core::player_view(&s.st, P0).declaration[0].costs,
        [0, 1, 0]
    );
}

// "{X}, where X is the number of enchantments you control" — counted for its controller as
// the cost is determined.
#[test]
fn a_tax_counted_for_its_controller() {
    let mut sc = scenario(2, &[SPHERE, TAX, PLAIN]);
    sc.cards(P1, Zone::Battlefield, &["Test Tax Sphere", "Test Tax Wall"]);
    sc.cards(P0, Zone::Battlefield, &["Mountain"; 5]);
    let a = sc.card(P0, Zone::Battlefield, "Test Toll Bear");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    to_question(&mut s, a);
    // 2 enchantments → {2}, plus {2} for the Tax Wall.
    assert_eq!(
        engine_core::player_view(&s.st, P0).declaration[0].costs,
        [4]
    );
}

// "This creature can't attack unless its controller pays {1}": attacking anyone costs; with
// no mana it isn't asked.
#[test]
fn a_creature_that_costs_to_attack_with() {
    let mut sc = scenario(2, &[TOLL]);
    let ogre = sc.card(P0, Zone::Battlefield, "Test Toll Ogre");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::DeclareAttackers || s.st.turn.step == Step::EndOfCombat
    });
    assert!(!asked(&s, ogre), "can't pay, so can't attack");
    // With a land, it may.
    let mut sc = scenario(2, &[TOLL]);
    sc.card(P0, Zone::Battlefield, "Mountain");
    let ogre = sc.card(P0, Zone::Battlefield, "Test Toll Ogre");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    to_question(&mut s, ogre);
    assert_eq!(
        engine_core::player_view(&s.st, P0).declaration[0].costs,
        [1]
    );
    // Invariant 12: an attack that isn't offered is rejected before any mutation.
    let mut c = s.st.clone();
    let before = c.state_hash();
    assert!(engine_core::step(&mut c, Response::Pick(vec![1])).is_err());
    assert_eq!(c.state_hash(), before);
}

fn goaded(mut st: GameState, c: ObjectId, by: &[PlayerId]) -> GameState {
    st.objects.get_mut(&c).unwrap().goaded = by.to_vec();
    st
}

// CR 508.1d: "If a creature can't attack unless a player pays a cost, that player is not
// required to pay that cost, even if attacking with that creature would increase the number
// of requirements being obeyed." Goaded by the only opponent, who taxes attacks: it needn't
// attack — but may, paying.
#[test]
fn cr_508_1d_a_requirement_that_needs_a_cost_is_not_one() {
    let mut sc = scenario(2, &[TAX, PLAIN]);
    sc.card(P1, Zone::Battlefield, "Test Tax Wall");
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
    let a = sc.card(P0, Zone::Battlefield, "Test Toll Bear");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(goaded(sc.build(), a, &[P1]));
    to_question(&mut s, a);
    assert_eq!(min(&s), 0, "not forced to pay");
    attack(&mut s, P1);
    s.pay();
    assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
}

// CR 508.1d with a free choice: goaded by P2, P1 taxed, P3 free. The most requirements obeyed
// without paying is 2 (attacking P3); attacking P1 and paying obeys 2 too (legal); attacking
// P2 (the goader) obeys 1 (not offered); staying home isn't.
#[test]
fn cr_508_1d_paying_may_obey_requirements_too() {
    let mut sc = scenario(4, &[TAX, PLAIN]);
    sc.card(P1, Zone::Battlefield, "Test Tax Wall");
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
    let a = sc.card(P0, Zone::Battlefield, "Test Toll Bear");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(goaded(sc.build(), a, &[P2]));
    to_question(&mut s, a);
    assert_eq!(min(&s), 1);
    assert_eq!(defenders(&s), [P1, P3]);
}

// Invariant 15: the shapes not built stay blocked, by name.
#[test]
fn what_is_not_built_stays_blocked() {
    let shapes = [
        ("Cost$ PayLife<2>", "CantAttackUnless cost PayLife"),
        ("Cost$ Sac<1/Land>", "CantAttackUnless cost Sac"),
        ("Cost$ 2 WP", "CantAttackUnless cost"),
        ("Cost$ WP | FutureConstraint$ True", "FutureConstraint"),
    ];
    for (cost, blocker) in shapes {
        let card = format!(
            "Name:Test Odd Tax\nManaCost:W\nTypes:Enchantment\n\
            S:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | {cost} | Description$ Text.\nOracle:Text."
        );
        let b = forge_test_blockers(&card);
        assert!(b.iter().any(|x| x.contains(blocker)), "{cost}: {b:?}");
    }
    let block_tax = "Name:Test Block Tax\nManaCost:W\nTypes:Enchantment\n\
        S:Mode$ CantBlockUnless | ValidCard$ Creature | Attacker$ Creature.YouCtrl | Cost$ 2 | Description$ Text.\nOracle:Text.";
    assert!(
        !forge_test_blockers(block_tax).is_empty(),
        "nonuniform cost to block"
    );
    let exert = "Name:Test Exerter\nManaCost:W\nTypes:Creature Cat\nPT:2/2\n\
        S:Mode$ OptionalAttackCost | ValidCard$ Card.Self | Cost$ Exert<2/CARDNAME> | Description$ Text.\nOracle:Text.";
    assert!(
        !forge_test_blockers(exert).is_empty(),
        "exert more than one permanent"
    );
    let conditional = "Name:Test Cond Tax\nManaCost:W\nTypes:Enchantment\n\
        S:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 1 | Condition$ UnknownStory | Description$ Text.\nOracle:Text.";
    assert!(!forge_test_blockers(conditional).is_empty());
}

const TAX1: &str = "Name:Test Toll Wall\nManaCost:1 W\nTypes:Enchantment\n\
    S:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 1 | Description$ Creatures can't attack you unless their controller pays {1} for each creature they control that's attacking you.\n\
    Oracle:Creatures can't attack you unless their controller pays {1} for each creature they control that's attacking you.";
const ELF: &str = "Name:Test Toll Elf\nManaCost:G\nTypes:Creature Elf Druid\nPT:1/1\n\
    A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Add {G}.\nOracle:{T}: Add {G}.";
const WATCHER: &str = "Name:Test Toll Watcher\nManaCost:G\nTypes:Creature Elf Druid\nPT:1/1\n\
    K:Vigilance\n\
    A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Add {G}.\nOracle:Vigilance\\n{T}: Add {G}.";

// CR 508.1f (2026-11-06): "The active player taps the chosen creatures." — before the total
// cost is determined (508.1h) and mana abilities can be activated to pay it (508.1i–j). An
// attacking mana creature without vigilance is tapped by then: with a tax of {1} and only that
// creature to make mana, attacking with it can't be paid for, so it isn't asked.
#[test]
fn cr_508_1f_an_attacking_mana_creature_cant_pay() {
    let mut sc = scenario(2, &[TAX1, ELF]);
    sc.card(P1, Zone::Battlefield, "Test Toll Wall");
    let elf = sc.card(P0, Zone::Battlefield, "Test Toll Elf");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::DeclareAttackers || s.st.turn.step == Step::EndOfCombat
    });
    assert!(!asked(&s, elf));
    assert!(s.st.combat.as_ref().is_none_or(|c| c.attackers.is_empty()));
}

// CR 508.1f, 508.1i: it may stay home and tap for mana to pay for another attacker — and the
// view says what each attacker would take away (`Creature::mana`). The defending player sees
// the attacker tapped, then the cost, then the payment (CR 508.1f, h, j in that order).
#[test]
fn cr_508_1f_a_mana_creature_at_home_pays_for_another() {
    let mut sc = scenario(2, &[TAX1, ELF, PLAIN]);
    sc.card(P1, Zone::Battlefield, "Test Toll Wall");
    let elf = sc.card(P0, Zone::Battlefield, "Test Toll Elf");
    let bear = sc.card(P0, Zone::Battlefield, "Test Toll Bear");
    sc.turn(P0, Step::PrecombatMain);
    let start = sc.build();
    let mut s = Script::new(start.clone());
    to_question(&mut s, bear);
    let v = engine_core::player_view(&s.st, P0);
    let p = v.declaration_rules.unwrap();
    let elf_rules = p
        .rules
        .creatures
        .iter()
        .find(|c| c.creature == elf)
        .unwrap();
    assert_eq!((p.rules.budget, elf_rules.mana), (1, 1));
    assert_eq!(
        p.rules.judge(&[Some(0), Some(0)]),
        Err(Refusal::CantPay { cost: 2, budget: 0 })
    );
    assert_eq!(
        p.answered,
        [None],
        "the elf wasn't asked: alone it couldn't pay either"
    );
    attack(&mut s, P1);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    s.pay();
    assert!(s.st.object(elf).tapped, "tapped for mana");
    assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
    let theirs = EventView::new(&start, Seat::Player(P1)).redact(&s.events);
    let at = |f: &dyn Fn(&Event) -> bool| theirs.iter().position(f).expect("said");
    let tapped = at(
        &|e| matches!(e, Event::Tapped { object, cause: engine_core::events::TapCause::Attack } if *object == bear),
    );
    let cost = at(&|e| matches!(e, Event::AttackCost { total: 1, .. }));
    let paid = at(&|e| matches!(e, Event::ManaPaid { amount: 1, .. }));
    assert!(tapped < cost && cost < paid, "{tapped} {cost} {paid}");
}

const AWAKENER: &str = "Name:Test Grove Awakener\nManaCost:G\nTypes:Enchantment\n\
    S:Mode$ Continuous | Affected$ Forest.YouCtrl | AddType$ Creature | SetPower$ 2 | SetToughness$ 3 | Description$ Forests you control are 2/3 creatures in addition to their other types.\n\
    Oracle:Forests you control are 2/3 creatures in addition to their other types.";
/// (A test catalog knows the subtypes its own scripts name.)
const GROVE_LAND: &str = "Name:Test Grove Land\nManaCost:no cost\nTypes:Land Forest\nOracle:";

// CR 508.1f with CR 305.6: a Forest made a creature has "{T}: Add {G}" from its land type —
// attacking, it is tapped and can't pay. With a tax of {2} and only two such Forests, neither
// may attack (one attacking leaves one mana); found by a soak (D-111): the declaration
// counted only mana abilities a permanent has as abilities of its own.
#[test]
fn cr_508_1f_a_land_creature_attacking_cant_pay() {
    let mut sc = scenario(2, &[TAX, AWAKENER, GROVE_LAND]);
    sc.card(P1, Zone::Battlefield, "Test Tax Wall");
    sc.card(P0, Zone::Battlefield, "Test Grove Awakener");
    let forests = sc.cards(P0, Zone::Battlefield, &["Forest", "Forest"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::DeclareAttackers || s.st.turn.step == Step::EndOfCombat
    });
    for f in forests {
        assert!(
            !asked(&s, f) || !defenders(&s).contains(&P1),
            "{f:?} can't pay {{2}}"
        );
    }
    drive_until(&mut s, |s| s.st.turn.step == Step::EndOfCombat);
    assert!(s.st.combat.as_ref().is_none_or(|c| c.attackers.is_empty()));
}

// CR 508.1f, 702.20b: a creature with vigilance isn't tapped as it attacks — it can tap for
// mana to pay its own cost to attack.
#[test]
fn cr_508_1f_a_vigilant_mana_creature_attacks_and_pays() {
    let mut sc = scenario(2, &[TAX1, WATCHER]);
    sc.card(P1, Zone::Battlefield, "Test Toll Wall");
    let w = sc.card(P0, Zone::Battlefield, "Test Toll Watcher");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    to_question(&mut s, w);
    attack(&mut s, P1);
    s.pay();
    assert!(s.st.object(w).tapped, "tapped for mana, not by attacking");
    assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
}

// D-899. CR 107.4f, 508.1d,f–j. See docs/rules-notes/d899-attack-symbols.md.
const GATE: &str = "Name:Test Shining Gate\nManaCost:3\nTypes:Artifact\n\
    S:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You,Planeswalker.YouCtrl | Cost$ WP | Description$ Text.\nOracle:Text.";
const FIXED: &str = "Name:Test Stasis\nManaCost:1\nTypes:Artifact\n\
    S:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";

#[test]
fn cr_107_4f_generic_and_phyrexian_in_one_locked_attack_price() {
    let mut sc = scenario(2, &[GATE, TAX1, PLAIN]);
    sc.cards(
        P1,
        Zone::Battlefield,
        &["Test Shining Gate", "Test Toll Wall"],
    );
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains", "Plains"]);
    let bears = sc.cards(P0, Zone::Battlefield, &["Test Toll Bear"; 2]);
    sc.life(P0, 5);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    to_question(&mut s, bears[0]);
    let v = engine_core::player_view(&s.st, P0);
    assert_eq!(v.declaration[0].costs, [1]);
    assert_eq!(v.declaration[0].phyrexian, [vec![card_model::Color::White]]);
    assert!(harness::text::option_line(&v, &s.options()[0]).contains("{1}{W/P}"));
    let picks = bears
        .iter()
        .map(|&attacker| {
            (
                attacker,
                OptionDesc::Attack {
                    attacker,
                    defender: P1,
                },
            )
        })
        .collect();
    assert_eq!(
        harness::text::planned_price(&v, &picks).as_deref(),
        Some("{2}{W/P}{W/P}")
    );
    assert_eq!(min(&s), 0);
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![99])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    attack(&mut s, P1);
    attack(&mut s, P1);
    assert_eq!(s.kind(), ChoiceKind::ChoosePhyrexian);
    assert_eq!(s.options().len(), 2);
    assert_eq!(s.count(|e| matches!(e,Event::AttackManaCost{player,cost} if *player==P0 && cost.to_text()=="{2}{W/P}{W/P}")),1);
    assert!(bears.iter().all(|id| s.st.object(*id).tapped));
    assert!(s.st.combat.is_none());
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick(
            "two life",
            |_, o| matches!(o,OptionDesc::PhyrexianMana{choice} if choice.life==2),
        )
        .pay();
        assert_eq!(g.st.player(P0).life, 3);
        assert_eq!(g.st.combat.as_ref().unwrap().attackers.len(), 2);
        assert_eq!(
            g.count(|e| matches!(e, Event::ManaPaid { amount: 3, .. })),
            1
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_119_4a_an_untaxed_opponent_stays_legal_at_one_life_or_when_life_is_fixed() {
    for (life, fixed, land, can) in [
        (1, false, "Mountain", false),
        (1, false, "Plains", true),
        (3, true, "Mountain", false),
        (3, false, "Mountain", true),
        (2, false, "Mountain", true),
    ] {
        let mut sc = scenario(3, &[GATE, PLAIN, FIXED]);
        let gate = sc.card(P1, Zone::Battlefield, "Test Shining Gate");
        sc.card(P0, Zone::Battlefield, land);
        if fixed {
            sc.card(P0, Zone::Battlefield, "Test Stasis");
        }
        let a = sc.card(P0, Zone::Battlefield, "Test Toll Bear");
        sc.turn(P0, Step::PrecombatMain);
        sc.life(P0, life);
        let mut s = Script::new(sc.build());
        to_question(&mut s, a);
        assert!(
            card_model::describe::rules_text(s.st.card_def(gate))
                .join(" ")
                .contains("{W/P}")
        );
        assert_eq!(
            card_model::color_identity(s.st.card_def(gate)),
            [card_model::Color::White]
        );
        assert_eq!(defenders(&s).contains(&P1), can);
        assert!(defenders(&s).contains(&P2));
        if can && life != 2 {
            attack(&mut s, P1);
            s.pay();
            assert_eq!(s.st.player(P0).life, 1);
        }
    }
}

#[test]
fn cr_508_1f_tapping_the_only_white_source_and_vigilance_are_counted_before_payment() {
    let elf = ELF.replace("Produced$ G", "Produced$ W");
    let watch = WATCHER.replace("Produced$ G", "Produced$ W");
    for (name, can) in [("Test Toll Elf", false), ("Test Toll Watcher", true)] {
        let mut sc = scenario(3, &[GATE, &elf, &watch]);
        sc.card(P1, Zone::Battlefield, "Test Shining Gate");
        let a = sc.card(P0, Zone::Battlefield, name);
        sc.turn(P0, Step::PrecombatMain);
        sc.life(P0, 1);
        let mut s = Script::new(sc.build());
        to_question(&mut s, a);
        assert_eq!(defenders(&s).contains(&P1), can);
        assert!(defenders(&s).contains(&P2));
        if can {
            attack(&mut s, P1);
            s.pay();
            assert!(s.st.object(a).tapped);
            assert_eq!(s.st.player(P0).life, 1);
        }
    }
}

#[test]
fn cr_508_1h_activated_mana_and_symbols_share_the_life_budget() {
    let rock = "Name:Test Toll Lamp\nManaCost:0\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ T PayLife<1> | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
    for life in [2, 4] {
        let mut sc = scenario(3, &[GATE, TAX1, PLAIN, rock]);
        sc.cards(
            P1,
            Zone::Battlefield,
            &["Test Shining Gate", "Test Toll Wall"],
        );
        sc.card(P0, Zone::Battlefield, "Test Toll Lamp");
        let a = sc.card(P0, Zone::Battlefield, "Test Toll Bear");
        sc.life(P0, life);
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        to_question(&mut s, a);
        assert_eq!(defenders(&s).contains(&P1), life == 4);
        if life == 4 {
            attack(&mut s, P1);
            s.pay();
            assert_eq!(s.st.player(P0).life, 1);
        }
    }
}

#[test]
fn cr_508_1_mixed_price_judgments_and_each_next_choice_match_exhaustive_payments() {
    let elf = ELF.replace("Produced$ G", "Produced$ W");
    for life in [1, 2, 4] {
        let mut sc = scenario(3, &[GATE, TAX1, PLAIN, &elf]);
        sc.cards(
            P1,
            Zone::Battlefield,
            &["Test Shining Gate", "Test Toll Wall"],
        );
        sc.card(P2, Zone::Battlefield, "Test Toll Wall");
        sc.card(P0, Zone::Battlefield, "Mountain");
        let bodies = sc.cards(
            P0,
            Zone::Battlefield,
            &["Test Toll Elf", "Test Toll Bear", "Test Toll Elf"],
        );
        sc.life(P0, life);
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        to_question(&mut s, bodies[0]);
        let rules = engine_core::player_view(&s.st, P0)
            .declaration_rules
            .unwrap()
            .rules;
        let all = [None, Some(0usize), Some(1usize)];
        let mut possible = Vec::new();
        for a in all {
            for b in all {
                for c in all {
                    let plan = [a, b, c];
                    let available = i32::from(a.is_none()) + i32::from(c.is_none());
                    let generic = plan.iter().flatten().count() as i32;
                    let white =
                        (plan.iter().filter(|x| **x == Some(0)).count() as i32 - life / 2).max(0);
                    let legal = white <= available && white + generic <= 1 + available;
                    assert_eq!(rules.judge(&plan).is_ok(), legal, "{plan:?} with {life}");
                    if legal {
                        possible.push(plan);
                    }
                }
            }
        }
        for complete in &possible {
            for i in 0..3 {
                let prefix: Vec<_> = complete[..i].iter().copied().map(Some).collect();
                let offered = rules.legal(&prefix, i);
                for a in all {
                    let can = possible
                        .iter()
                        .any(|plan| plan[..i] == complete[..i] && plan[i] == a);
                    assert_eq!(
                        a.map_or(offered.none, |k| offered.choices[k]),
                        can,
                        "{prefix:?} / {a:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn cr_508_1d_goad_cannot_force_the_all_life_price() {
    let mut sc = scenario(2, &[GATE, PLAIN]);
    sc.card(P1, Zone::Battlefield, "Test Shining Gate");
    let a = sc.card(P0, Zone::Battlefield, "Test Toll Bear");
    sc.life(P0, 3);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(goaded(sc.build(), a, &[P1]));
    to_question(&mut s, a);
    assert_eq!(min(&s), 0);
    let v = engine_core::player_view(&s.st, P0);
    assert!(v.declaration_rules.unwrap().rules.prices.is_none());
    assert_eq!(v.declaration[0].phyrexian, [vec![card_model::Color::White]]);
    attack(&mut s, P1);
    s.pay();
    assert_eq!(s.st.player(P0).life, 1);
    assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
}

#[test]
fn cr_107_4f_colors_reserve_life_for_one_another() {
    let red = GATE
        .replace("Shining", "Fiery")
        .replace("Cost$ WP", "Cost$ RP");
    for (mana, can) in [("Forest", false), ("Mountain", true), ("Plains", true)] {
        let mut sc = scenario(3, &[GATE, &red, PLAIN]);
        sc.cards(
            P1,
            Zone::Battlefield,
            &["Test Fiery Gate", "Test Shining Gate"],
        );
        sc.card(P0, Zone::Battlefield, mana);
        let a = sc.card(P0, Zone::Battlefield, "Test Toll Bear");
        sc.life(P0, 3);
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        to_question(&mut s, a);
        assert_eq!(defenders(&s).contains(&P1), can);
        if can {
            attack(&mut s, P1);
            s.pay();
            assert_eq!(s.st.player(P0).life, 1);
            assert_eq!(untapped_lands(&s.st, P0), 0);
            assert_eq!(
                s.count(
                    |e| matches!(e,Event::AttackManaCost{cost,..} if cost.to_text()=="{W/P}{R/P}")
                ),
                1
            );
        }
    }
}
// D-1709. Three historic objects only for the second defender.
#[test]
fn cr_508_1h_only_the_defender_with_an_enduring_story_charges_a_toll() {
    let toll = "Name:Test Bronze Book\nManaCost:0\nTypes:Artifact\nK:Storied\n\
    S:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 2 | Condition$ EnduringStory | Description$ Text.\nOracle:Text.";
    let stone = "Name:Test Black Stone\nManaCost:0\nTypes:Artifact\nOracle:";
    let mut sc = scenario(3, &[PLAIN, toll, stone]);
    sc.cards(
        P1,
        Zone::Battlefield,
        &["Test Bronze Book", "Test Black Stone"],
    );
    sc.cards(
        P2,
        Zone::Battlefield,
        &["Test Bronze Book", "Test Black Stone", "Test Black Stone"],
    );
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
    let bear = sc.card(P0, Zone::Battlefield, "Test Toll Bear");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    to_question(&mut s, bear);
    assert_eq!(defenders(&s), [P1, P2]);
    assert_eq!(
        engine_core::player_view(&s.st, P0).declaration[0].costs,
        [0, 2]
    );
    assert!(
        !forge_test_blockers(
            &toll.replace("EnduringStory", "EnduringStory | IsPresent$ Card.Self")
        )
        .is_empty()
    );
}

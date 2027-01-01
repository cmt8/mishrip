//! D-855. CR 702.173a. Measure the creature and controller at combat damage.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const STUDY: &str = "Name:Test Alley Study\nManaCost:3 U\nTypes:Sorcery\nK:Freerunning:U\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Freerunning {U}\\nDraw two cards.";
const FIGHT: &str = "Name:Test Alley Stand\nManaCost:3 U\nTypes:Sorcery\nK:Freerunning:1 U\nA:SP$ UntapAll | ValidCards$ Creature.YouCtrl+attackedThisTurn | SubAbility$ Next | SpellDescription$ Text.\nSVar:Next:DB$ AddPhase | ExtraPhase$ Combat | FollowedBy$ Main2 | ConditionPhases$ Main1,Main2 | ConditionPlayerTurn$ True\nOracle:Freerunning {1}{U}";
const ESCAPE: &str = "Name:Test Alley Dodge\nManaCost:4 U\nTypes:Instant\nK:Freerunning:Return<1/Creature.Blue/blue creature>\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Freerunning—Return a blue creature you control to its owner's hand.\\nReturn target creature to its owner's hand.";
const CAT: &str = "Name:Test Alley Shadow\nManaCost:U\nTypes:Creature Cat Assassin\nPT:2/3\nA:AB$ DealDamage | Cost$ 0 | NumDmg$ 1 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const KING: &str =
    "Name:Test Alley King\nManaCost:U\nTypes:Legendary Creature Cat Noble\nPT:2/2\nOracle:";
const ANY: &str = "Name:Test Alley Mask\nManaCost:U\nTypes:Creature Shapeshifter\nPT:2/3\nK:Changeling\nOracle:Changeling";
const INFECT: &str =
    "Name:Test Alley Drone\nManaCost:B\nTypes:Creature Assassin\nPT:2/3\nK:Infect\nOracle:Infect";
const TAKE: &str = "Name:Test Alley Turn\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | LoseControl$ EOT | Untap$ True | AddKWs$ Haste | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Alley Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Alley Hide\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Player | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const PW: &str = "Name:Test Alley Hero\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                STUDY, FIGHT, ESCAPE, CAT, KING, ANY, INFECT, TAKE, KILL, WARD, PW,
            ],
            &[],
        ),
        855,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 14);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Island"; 4]);
    sc.cards(
        A,
        Hand,
        &["Test Alley Study", "Test Alley Stand", "Test Alley Dodge"],
    );
    sc
}
fn until(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..100 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("missed {step:?}");
}
fn attack(s: &mut Script, id: ObjectId) {
    s.pass_all().pass_all();
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
    until(s, A, Step::PostcombatMain);
}
#[test]
fn public_history_survives_source_loss_and_is_reset_for_the_next_turn() {
    for name in ["Test Alley Shadow", "Test Alley Mask", "Test Alley Drone"] {
        let mut sc = scene();
        let attacker = sc.card(A, Battlefield, name);
        sc.card(A, Hand, "Test Alley Cut");
        let mut s = Script::new(sc.build());
        let study = s.find(A, Hand, "Test Alley Study").unwrap();
        let words = rules_text(s.st.card_def(study)).join(" ");
        assert!(
            words.contains("Freerunning {U}") && words.contains("Assassin or commander"),
            "{words}"
        );
        assert!(s.can_cast("Test Alley Study") && !s.can_cast_with("Test Alley Study"));
        attack(&mut s, attacker);
        if name == "Test Alley Drone" {
            assert_eq!(s.st.player(B).life, 40);
        }
        s.cast("Test Alley Cut").target_object(attacker).pass_all();
        assert!(s.can_cast("Test Alley Study") && s.can_cast_with("Test Alley Study"));
        assert!(player_view(&s.st, C).players[A.index()].enabled_freerunning_this_turn);
        s.cast_with("Test Alley Study");
        assert_eq!(s.kind(), ChoiceKind::PayMana);
        assert!(player_view(&s.st, C).decision.is_none());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pay().pass_all();
            until(g, B, Step::Upkeep);
            assert!(!g.st.player(A).enabled_freerunning_this_turn);
        }
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::ManaPaid {
                    player: A,
                    amount: 1,
                    ..
                }
            )),
            1
        );
        assert_eq!(&s.events[mark..], saved.events.as_slice());
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn borrowed_commander_qualifies_for_its_controller_and_can_attack_again() {
    let mut sc = scene();
    let king = sc.commander(C, Battlefield, "Test Alley King");
    sc.card(A, Hand, "Test Alley Turn");
    let mut s = Script::new(sc.build());
    s.cast("Test Alley Turn").target_object(king).pass_all();
    attack(&mut s, king);
    assert!(s.st.object(king).tapped);
    assert!(!s.st.player(C).enabled_freerunning_this_turn);
    s.cast_with("Test Alley Stand").pay().pass_all();
    assert!(!s.st.object(king).tapped);
    s.pass_all().pass_all();
    s.pick("again", |_, o| {
        *o == OptionDesc::Attack {
            attacker: king,
            defender: B,
        }
    });
    until(&mut s, A, Step::PostcombatMain);
    assert_eq!(s.st.player(B).life, 36);
    assert!(s.can_cast_with("Test Alley Study"));
}
#[test]
fn target_before_the_return_payment_and_only_blue_creatures_qualify() {
    let mut sc = scene();
    let cat = sc.card(A, Battlefield, "Test Alley Shadow");
    let king = sc.card(B, Battlefield, "Test Alley King");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast_with("Test Alley Dodge"));
    attack(&mut s, cat);
    s.cast_with("Test Alley Dodge").target_object(king);
    assert_eq!(s.kind(), ChoiceKind::ReturnToHand);
    assert_eq!(s.options(), [OptionDesc::Card { card: cat }]);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Hand, "Test Alley Shadow").is_some());
    assert!(s.st.still_there(king));
    s.pass_all();
    assert!(s.find(B, Hand, "Test Alley King").is_some());
    let mut sc = scene();
    let drone = sc.card(A, Battlefield, "Test Alley Drone");
    let mut s = Script::new(sc.build());
    attack(&mut s, drone);
    assert!(s.can_cast_with("Test Alley Study") && !s.can_cast_with("Test Alley Dodge"));
}
#[test]
fn no_discount_for_noncombat_damage_prevented_damage_or_a_planeswalker() {
    for walker in [true, false] {
        let mut sc = scene();
        let cat = sc.card(A, Battlefield, "Test Alley Shadow");
        let pw = sc.card(B, Battlefield, "Test Alley Hero");
        sc.counters(pw, CounterKind::LOYALTY, 5);
        sc.card(A, Hand, "Test Alley Hide");
        let mut s = Script::new(sc.build());
        s.activate("Test Alley Shadow").target_player(B).pass_all();
        assert!(!s.can_cast_with("Test Alley Study"));
        if walker {
            s.pass_all().pass_all();
            s.pick("walker", |_, o| {
                *o == OptionDesc::AttackPlaneswalker {
                    attacker: cat,
                    planeswalker: pw,
                }
            });
            until(&mut s, A, Step::PostcombatMain);
            assert_eq!(s.st.object(pw).counters_of(CounterKind::LOYALTY), 3);
        } else {
            s.cast("Test Alley Hide").target_player(B).pass_all();
            attack(&mut s, cat);
        }
        assert_eq!(s.st.player(B).life, 39);
        assert!(
            !s.can_cast_with("Test Alley Study") && !s.st.player(A).enabled_freerunning_this_turn
        );
    }
}
#[test]
fn legendary_alone_is_insufficient_and_unsupported_prices_stay_blocked() {
    let mut sc = scene();
    let king = sc.card(A, Battlefield, "Test Alley King");
    let mut s = Script::new(sc.build());
    attack(&mut s, king);
    assert!(!s.can_cast_with("Test Alley Study"));
    for bad in [
        "X U",
        "U:extra",
        "Return<2/Creature>",
        "PayLife<1>",
        "Return<1/Creature.OppCtrl>",
    ] {
        let script = STUDY.replace("Freerunning:U", &format!("Freerunning:{bad}"));
        assert!(!forge_test_blockers(&script).is_empty(), "{bad}");
    }
}

// D-1537. The restriction is about a spell with the ability.
const HALL: &str = "Name:Test Alley Hall\nManaCost:no cost\nTypes:Land\n\
A:AB$ Mana | Cost$ T | Produced$ Any | Amount$ 1 | RestrictValid$ Spell.Assassin,Spell.withFreerunning,Activated.Assassin | SpellDescription$ Text.\nOracle:Text.";
const HALL_NAME: &str = "Test Alley Hall";

#[test]
fn funds_the_regular_price_even_without_combat_and_tracks_the_actual_source() {
    use engine_core::mana::ManaType::Blue;
    let study = STUDY.replace("ManaCost:3 U", "ManaCost:U");
    let lens = "Name:Test Alley Lens\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ U T | Produced$ U U | SpellDescription$ Text.\nOracle:Text.";
    for floated in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::constructed_1v1(),
            forge_test_catalog(&[HALL, &study, ANY, CAT, KING, lens], &[]),
            1537,
        );
        for player in [A, B] {
            sc.library(player, "Forest", 8);
        }
        sc.turn(A, Step::PrecombatMain);
        let hall = sc.card(A, Battlefield, HALL_NAME);
        sc.card(A, Battlefield, "Test Alley Lens");
        sc.cards(
            A,
            Hand,
            &[
                "Test Alley Shadow",
                "Test Alley Mask",
                "Test Alley King",
                "Test Alley Study",
            ],
        );
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(hall))
                .join(" ")
                .contains("cast spells with freerunning")
        );
        if floated {
            s.tap(HALL_NAME, Blue);
        }
        assert!(s.can_cast("Test Alley Shadow") && s.can_cast("Test Alley Mask"));
        assert!(!s.can_cast("Test Alley King"));
        assert!(!s.can_cast_with("Test Alley Study"));
        assert!(s.can_cast("Test Alley Study"));
        s.cast("Test Alley Study");
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.pay().pass_all();
            assert!(g.find(A, Graveyard, "Test Alley Study").is_some());
            assert!(!g.can_cast("Test Alley Shadow"));
        }
        assert_eq!(save_json(&s.st), save_json(&copy.st));
    }
}

#[test]
fn the_ability_branch_tests_assassin_sources_independently() {
    let cat = CAT.replace("Cost$ 0", "Cost$ U");
    let other = cat
        .replace("Test Alley Shadow", "Test Alley Visitor")
        .replace("Cat Assassin", "Cat")
        .replace("PT:2/3", "PT:2/3\nK:Freerunning:U");
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[HALL, &cat, &other], &[]),
        1537,
    );
    for player in [A, B] {
        sc.library(player, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    let ids = sc.cards(
        A,
        Battlefield,
        &[HALL_NAME, "Test Alley Shadow", "Test Alley Visitor"],
    );
    let mut s = Script::new(sc.build());
    let offers =
        |id| s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id));
    assert!(offers(ids[1]));
    assert!(!offers(ids[2]));
    s.activate("Test Alley Shadow")
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(B).life, 19);
}

#[test]
fn reject_other_keyword_and_activation_filters() {
    for changed in [
        "Activated.withFreerunning",
        "Spell.withFreerunning+Blue",
        "Spell.withUnknownKeyword",
    ] {
        assert!(
            !forge_test_blockers(&HALL.replace("Spell.withFreerunning", changed)).is_empty(),
            "{changed}"
        );
    }
}

// D-2734. Freerunning is a spell ability, independent of which cost is paid.
const TUTOR: &str = "Name:Test Alley Tutor\nManaCost:0\nTypes:Creature Human\nPT:1/1\n\
S:Mode$ Continuous | Affected$ Card.Assassin+YouCtrl+wasCast | AffectedZone$ Stack | AddKeyword$ Freerunning:B B\n\
Oracle:Assassin spells you cast have freerunning {B}{B}.";
const TRICK: &str = "Name:Test Alley Trick\nManaCost:5 U\nTypes:Kindred Instant Assassin\nK:Freerunning:U\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Freerunning {U}";
const APPRENTICE: &str =
    "Name:Test Alley Student\nManaCost:6\nTypes:Creature Assassin\nPT:3/3\nOracle:Text.";

fn with_tutor(grant: &str) -> Scenario {
    let hall = HALL.replace(
        "Spell.Assassin,Spell.withFreerunning,Activated.Assassin",
        "Spell.withFreerunning",
    );
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[grant, TRICK, APPRENTICE, CAT, ANY, KING, &hall], &[]),
        2734,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn a_late_grant_adds_a_second_price_to_a_kindred_spell() {
    let mut sc = with_tutor(TUTOR);
    let attacker = sc.card(A, Battlefield, "Test Alley Shadow");
    sc.cards(A, Battlefield, &["Swamp", "Swamp", "Island"]);
    sc.cards(
        A,
        Hand,
        &["Test Alley Tutor", "Test Alley Mask", "Test Alley King"],
    );
    let id = sc.card(A, Hand, "Test Alley Trick");
    let mut s = Script::new(sc.build());
    attack(&mut s, attacker);
    assert!(s.can_cast_with("Test Alley Trick"));
    assert!(!s.can_cast_with("Test Alley Mask"));
    s.cast("Test Alley Tutor").pay().pass_all();
    let tutor = s.find(A, Battlefield, "Test Alley Tutor").unwrap();
    assert!(
        rules_text(s.st.card_def(tutor))
            .join(" ")
            .contains("Assassin spells you cast have freerunning {B}{B}.")
    );
    assert!(s.can_cast_with("Test Alley Mask"));
    assert!(!s.can_cast_with("Test Alley King"));
    for grant in [true, false] {
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        copy.pick("choose a price",|_,o|matches!(o,OptionDesc::CastWith{card,ability,..} if *card==id && ability.granted==grant)).pay();
        assert_eq!(copy.st.stack.last().unwrap().alt.unwrap().granted, grant);
        copy.pass_all();
        let island = copy.find(A, Battlefield, "Island").unwrap();
        assert_eq!(copy.st.object(island).tapped, !grant);
        assert_eq!(copy.st.player(A).life, 42);
    }
}

#[test]
fn a_source_sacrificed_for_mana_does_not_change_the_locked_price() {
    let grant = TUTOR.replace(
        "S:Mode",
        "A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ B | SpellDescription$ Text.\nS:Mode",
    );
    let mut sc = with_tutor(&grant);
    let attacker = sc.card(A, Battlefield, "Test Alley Shadow");
    sc.cards(
        A,
        Battlefield,
        &["Test Alley Tutor", "Swamp", "Swamp", "Swamp"],
    );
    sc.cards(A, Hand, &["Test Alley Student"; 2]);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast_with("Test Alley Student"));
    attack(&mut s, attacker);
    s.cast_with("Test Alley Student")
        .tap("Test Alley Tutor", engine_core::mana::ManaType::Black);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Alley Student").is_some());
    assert!(s.find(A, Graveyard, "Test Alley Tutor").is_some());
    assert!(!s.can_cast_with("Test Alley Student"));
}

#[test]
fn a_mana_source_can_recognize_granted_freerunning_before_combat() {
    for player in [A, B] {
        let mut sc = with_tutor(TUTOR);
        sc.card(player, Battlefield, "Test Alley Tutor");
        sc.card(A, Battlefield, HALL_NAME);
        sc.card(A, Hand, "Test Alley Shadow");
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast_with("Test Alley Shadow"));
        assert_eq!(s.can_cast("Test Alley Shadow"), player == A);
        if player == A {
            s.cast("Test Alley Shadow").pay().pass_all();
            assert!(s.find(A, Battlefield, "Test Alley Shadow").is_some());
        }
    }
}

#[test]
fn a_granted_freerunning_price_needs_a_fixed_cost_and_an_exact_stack_scope() {
    assert!(
        forge_test_blockers(TUTOR).is_empty(),
        "{:?}",
        forge_test_blockers(TUTOR)
    );
    for bad in [
        TUTOR.replace("Stack", "Hand"),
        TUTOR.replace("YouCtrl", "YouOwn"),
        TUTOR.replace("Card.Assassin", "Card.Assassin+Blue"),
        TUTOR.replace("B B", "Return<1/Creature.Blue/blue creature>"),
        TUTOR.replace("B B", "X B"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2735. The payment is conditional, both triggers are independent.
const DUEL: &str = "T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Pay\n\
SVar:Pay:DB$ ImmediateTrigger | ConditionCheckSVar$ Points | ConditionSVarCompare$ LE10 | UnlessCost$ W U B R G | UnlessSwitched$ True | UnlessPayer$ You | Execute$ Lose\n\
SVar:Points:TriggeredTarget$LifeTotal\n\
SVar:Lose:DB$ LosesGame | Defined$ Spawner>TriggeredTarget\n";
const HEAL: &str =
    "Name:Test Alley Rest\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 5\nOracle:Text.";
const WOUND: &str = "Name:Test Alley Pin\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | NumDmg$ 2 | ValidTgts$ Player\nOracle:Text.";

fn duel_script() -> String {
    TUTOR
        .replace("Types:Creature Human", "Types:Creature Human Assassin")
        .replace("PT:1/1", "PT:3/2")
        .replace("Oracle:", &format!("{DUEL}Oracle:"))
}
fn duel(life: i32, all_colors: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[&duel_script(), KILL, HEAL, WOUND, APPRENTICE], &[]),
        2735,
    );
    for player in [A, B, C] {
        sc.library(player, "Forest", 8);
    }
    sc.life(B, life);
    sc.turn(A, Step::BeginningOfCombat);
    let source = sc.card(A, Battlefield, "Test Alley Tutor");
    sc.cards(
        A,
        Battlefield,
        &[
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            if all_colors { "Forest" } else { "Swamp" },
        ],
    );
    sc.cards(
        A,
        Hand,
        &["Test Alley Cut", "Test Alley Pin", "Test Alley Student"],
    );
    sc.card(B, Hand, "Test Alley Rest");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(text.contains("may pay {W}{U}{B}{R}{G} if that player has 10 or less life. When you do, that player loses the game."),"{text}");
    s.pass_all()
        .pick("attack B", |_, o| {
            *o == OptionDesc::Attack {
                attacker: source,
                defender: B,
            }
        })
        .pass_all()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(B).life, life - 3);
    s
}

#[test]
fn a_life_change_before_resolution_opens_the_payment_but_a_later_change_cannot_stop_the_loss() {
    let mut s = duel(15, true);
    s.cast("Test Alley Pin").target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 10);
    s.cast("Test Alley Cut")
        .target("Test Alley Tutor")
        .pass_all()
        .pass_all();
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::PayUnlessCost));
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut copy] {
        s.pick("pay", |_, o| {
            matches!(o, OptionDesc::PayCost { .. } | OptionDesc::Accept)
        })
        .pay();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.stack.len(), 1);
        assert!(s.st.stack[0].targets.iter().all(Vec::is_empty));
        assert!(s.st.in_game(B));
        s.pass().cast("Test Alley Rest").pay().pass_all();
        assert_eq!(s.st.player(B).life, 15);
        s.pass_all();
        assert!(!s.st.in_game(B));
        assert!(s.st.in_game(A) && s.st.in_game(C));
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn no_reflexive_loss_after_a_decline_life_gain_or_missing_color() {
    for (gain, all_colors) in [(false, true), (true, true), (false, false)] {
        let mut s = duel(13, all_colors);
        if gain {
            s.pass().cast("Test Alley Rest").pay().pass_all();
        }
        s.pass_all();
        if !gain && all_colors {
            assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert!(s.st.in_game(B));
        until(&mut s, A, Step::PostcombatMain);
        assert_eq!(s.can_cast_with("Test Alley Student"), !all_colors);
    }
}

#[test]
fn reject_an_unbound_damaged_player_or_altered_condition() {
    let good = duel_script();
    assert!(
        forge_test_blockers(&good).is_empty(),
        "{:?}",
        forge_test_blockers(&good)
    );
    for bad in [
        good.replace("CombatDamage$ True", "CombatDamage$ False"),
        good.replace("TriggeredTarget$LifeTotal", "You$LifeTotal"),
        good.replace("Spawner>TriggeredTarget", "Spawner>TriggeredSource"),
        good.replace("LE10", "GE10"),
        good.replace("UnlessPayer$ You", "UnlessPayer$ Opponent"),
        good.replace("UnlessSwitched$ True", "UnlessSwitched$ False"),
        good.replace("W U B R G", "X"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

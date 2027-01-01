//! D-270. CR 508.1b–d, 508.4c and 508.5. Invented cards.
//! See docs/rules-notes/d270-attack-destinations.md.
use card_model::CounterKind;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, player_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BEAR: &str = "Name:Test Cove Bear\nManaCost:2 G\nTypes:Creature Bear\nPT:3/3\nOracle:";
const WALKER: &str = "Name:Test Cove Shield\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Cove Lock\nManaCost:3 W\nTypes:Enchantment\nS:Mode$ CantAttack | ValidCard$ Creature | Target$ You | Description$ Text.\nOracle:Creatures can't attack you.";
const WAR: &str = "Name:Test Cove Rush\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ w_1_1_test_cove_soldier | TokenAttacking$ True | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "w_1_1_test_cove_soldier",
    "Name:Test Cove Soldier\nManaCost:no cost\nColors:white\nTypes:Creature Soldier\nPT:1/1\nOracle:Text.",
);

fn scenario(cards: &[&str]) -> Scenario {
    let mut list = vec![
        BEAR,
        WALKER,
        WAR,
        "Name:Test Cove Island\nManaCost:no cost\nTypes:Land Island\nOracle:",
    ];
    list.extend_from_slice(cards);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&list, &[TOKEN]),
        270,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn shield(sc: &mut Scenario, p: PlayerId) -> ObjectId {
    let pw = sc.card(p, Zone::Battlefield, "Test Cove Shield");
    sc.counters(pw, CounterKind::LOYALTY, 5);
    pw
}
fn serpent(test: &str) -> String {
    format!(
        "Name:Test Cove Serpent\nManaCost:4 U\nTypes:Creature Serpent\nPT:4/4\nS:Mode$ CantAttack | ValidCard$ Card.Self | UnlessDefender$ {test} | Description$ Text.\nOracle:Text."
    )
}
fn attack(attacker: ObjectId, defender: PlayerId) -> OptionDesc {
    OptionDesc::Attack { attacker, defender }
}
fn walker(attacker: ObjectId, planeswalker: ObjectId) -> OptionDesc {
    OptionDesc::AttackPlaneswalker {
        attacker,
        planeswalker,
    }
}

#[test]
fn each_destination_is_filtered_in_both_the_decision_and_clients_plan() {
    for (target, player, pw) in [
        ("You", false, true),
        ("You,Planeswalker.YouCtrl", false, false),
        ("Planeswalker.YouCtrl", true, false),
    ] {
        let lock = LOCK.replace("Target$ You", &format!("Target$ {target}"));
        let mut sc = scenario(&[&lock]);
        let bear = sc.card(A, Zone::Battlefield, "Test Cove Bear");
        sc.card(B, Zone::Battlefield, "Test Cove Lock");
        let b = shield(&mut sc, B);
        let c = shield(&mut sc, C);
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
        let mut want = Vec::new();
        if player {
            want.push(attack(bear, B));
        }
        if pw {
            want.push(walker(bear, b));
        }
        want.extend([attack(bear, C), walker(bear, c)]);
        assert_eq!(s.options(), want);
        let v = player_view(&s.st, A);
        let rules = v.declaration_rules.as_ref().unwrap();
        let choices = &rules.rules.creatures[0].choices;
        assert_eq!(
            choices
                .iter()
                .map(|opt| opt.option.clone())
                .collect::<Vec<_>>(),
            want
        );
        assert_eq!(v.declaration[0].options, want);
        assert!(player_view(&s.st, B).declaration.is_empty());
        let loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        assert_eq!(loaded.options(), want);
    }
}

#[test]
fn restrictions_take_precedence_over_goad_and_other_duties() {
    for both in [false, true] {
        let mut sc = scenario(&[LOCK]);
        let bear = sc.card(A, Zone::Battlefield, "Test Cove Bear");
        sc.card(B, Zone::Battlefield, "Test Cove Lock");
        if both {
            sc.card(C, Zone::Battlefield, "Test Cove Lock");
        }
        let mut st = sc.build();
        st.objects.get_mut(&bear).unwrap().goaded = vec![C];
        let mut s = Script::new(st);
        s.pass_all();
        if both {
            assert_ne!(s.kind(), ChoiceKind::DeclareAttackers);
            assert!(!s.st.object(bear).tapped);
        } else {
            assert_eq!(s.options(), [attack(bear, C)]);
            assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
            for agents in [harness::Agents::Heuristic, harness::Agents::Random] {
                let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
                let mut bot = agents.make(270, 0, &copy.st.catalog);
                let decision = bot.decide(&player_view(&copy.st, A), copy.decision());
                copy.respond(decision);
                assert_eq!(copy.st.combat.as_ref().unwrap().attackers[0].defender, C);
            }
        }
    }
}

#[test]
fn the_aura_controller_restricts_only_the_enchanted_creature() {
    let aura = "Name:Test Cove Oath\nManaCost:W\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ CantAttack | ValidCard$ Creature.EnchantedBy | Target$ You,Planeswalker.YouCtrl\nOracle:Enchant creature\\nEnchanted creature can't attack you or planeswalkers you control.";
    let mut sc = scenario(&[aura]);
    let first = sc.card(A, Zone::Battlefield, "Test Cove Bear");
    let second = sc.card(A, Zone::Battlefield, "Test Cove Bear");
    let oath = sc.card(B, Zone::Battlefield, "Test Cove Oath");
    sc.attach(oath, first);
    let b = shield(&mut sc, B);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.options(), [attack(first, C)]);
    s.pick("attack", |_, o| *o == attack(first, C));
    assert_eq!(
        s.options(),
        [attack(second, B), walker(second, b), attack(second, C)]
    );
}

#[test]
fn conditions_on_the_defender_include_attacking_their_planeswalker() {
    for test in [
        "controlsIsland",
        "!controlsLand.untapped",
        "IsPoisoned",
        "isMonarch",
        "HasCardsInGraveyard_Card_GE7",
        "hasFewerCreaturesInPlayThanYou",
        "hasFewerLandsInPlayThanYou",
        "controlsCreature.withFlying",
        "!controlsCreature.untapped+powerGE3",
        "controlsEnchantment,Permanent.enchanted",
    ] {
        let flyer = BEAR
            .replace("Cove Bear", "Cove Bird")
            .replace("Oracle:", "K:Flying\nOracle:Flying");
        let mut sc = scenario(&[&serpent(test), &flyer, LOCK]);
        let snake = sc.card(A, Zone::Battlefield, "Test Cove Serpent");
        let b = shield(&mut sc, B);
        shield(&mut sc, C);
        match test {
            "controlsIsland" => {
                sc.card(B, Zone::Battlefield, "Island");
                sc.card(C, Zone::Battlefield, "Forest");
            }
            "!controlsLand.untapped" => {
                let land = sc.card(B, Zone::Battlefield, "Island");
                sc.tapped(land);
                sc.card(C, Zone::Battlefield, "Island");
            }
            "IsPoisoned" => {
                sc.st.players[1].counters.insert(CounterKind::POISON, 1);
            }
            "isMonarch" => sc.st.monarch = Some(B),
            "HasCardsInGraveyard_Card_GE7" => {
                sc.cards(B, Zone::Graveyard, &["Island"; 7]);
                sc.cards(C, Zone::Graveyard, &["Island"; 6]);
            }
            "hasFewerCreaturesInPlayThanYou" | "!controlsCreature.untapped+powerGE3" => {
                sc.card(C, Zone::Battlefield, "Test Cove Bear");
            }
            "hasFewerLandsInPlayThanYou" => {
                sc.card(A, Zone::Battlefield, "Island");
                sc.card(C, Zone::Battlefield, "Island");
            }
            "controlsCreature.withFlying" => {
                sc.card(B, Zone::Battlefield, "Test Cove Bird");
                sc.card(C, Zone::Battlefield, "Test Cove Bear");
            }
            "controlsEnchantment,Permanent.enchanted" => {
                sc.card(B, Zone::Battlefield, "Test Cove Lock");
            }
            _ => unreachable!(),
        }
        let mut s = Script::new(sc.build());
        s.pass_all();
        let mut want = vec![walker(snake, b)];
        if test != "controlsEnchantment,Permanent.enchanted" {
            want.insert(0, attack(snake, B));
        }
        assert_eq!(s.options(), want, "{test}");
    }
}

#[test]
fn direct_entry_into_combat_ignores_attack_restrictions() {
    let mut sc = scenario(&[LOCK]);
    sc.card(B, Zone::Battlefield, "Test Cove Lock");
    sc.card(A, Zone::Hand, "Test Cove Rush");
    let mut s = Script::new(sc.build());
    s.cast("Test Cove Rush").pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::ChooseDefender { .. }));
    s.pick("attack restricted player", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    assert_eq!(s.st.combat.as_ref().unwrap().attackers[0].defender, B);
    assert!(s.st.player(B).attacked_by_this_turn.is_empty());
}

#[test]
fn unrecognized_destinations_and_nondefender_contexts_stay_blocked() {
    for text in [
        "You,Planeswalker",
        "You,Opponent",
        "Player.attackedBySourceThisTurn",
        "You | Secondary$ Maybe",
    ] {
        assert!(
            !forge_test_blockers(&LOCK.replace("Target$ You", &format!("Target$ {text}")))
                .is_empty(),
            "{text}"
        );
    }
    for text in [
        "!",
        "controls",
        "controlsCreature.YouCtrl",
        "HasCardsInGraveyard_Card_LT4",
        "IsPoisoned | Unknown$ True",
    ] {
        assert!(!forge_test_blockers(&serpent(text)).is_empty(), "{text}");
    }
    assert!(!forge_test_blockers(&LOCK.replace("CantAttack", "CantBlock")).is_empty());
}

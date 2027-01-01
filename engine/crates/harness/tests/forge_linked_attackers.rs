//! D-1203. See docs/rules-notes/d1203-linked-attackers.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Sand Captain";
const WOLF: &str = "Test Red Wolf";
const ELF: &str = "Test Bronze Elf";

const HOST: &str = "Name:Test Sand Captain\nManaCost:0\nTypes:Creature Orc Soldier\nPT:2/5\nK:Haste\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Destination$ Battlefield | Origin$ Any | Execute$ Away | TriggerDescription$ Text.\n\
 SVar:Away:DB$ ChangeZone | ValidTgts$ Creature.Other+YouCtrl | TargetMax$ 1 | TargetMin$ 0 | Origin$ Battlefield | Destination$ Exile | Duration$ UntilHostLeavesPlay\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Deploy | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Deploy:DB$ RepeatEach | ChangeZoneTable$ True | RepeatSubAbility$ Mirror | RepeatPlayers$ Opponent\n\
 SVar:Mirror:DB$ CopyPermanent | TokenTapped$ True | TokenAttacking$ RememberedPlayer | Defined$ ValidExile Card.ExiledWithSource | AtEOT$ YourSacrifice\nOracle:Mark up to one other target creature you control. Create copies during an attack.";
const MIST: &str = "Name:Test Silver Mist\nManaCost:1\nTypes:Creature Elemental\nPT:1/3\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Wake | TriggerDescription$ Text.\nSVar:Wake:DB$ GainLife | Defined$ You | LifeAmount$ 2\nOracle:Text.";
const HOUND: &str = "Name:Test Red Wolf\nManaCost:1 G\nTypes:Creature Wolf\nPT:2/3\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Heal | TriggerDescription$ Text.\nSVar:Heal:DB$ GainLife | LifeAmount$ 9\nOracle:Text.";
const BEAR: &str = "Name:Test Bronze Elf\nManaCost:1 G\nTypes:Creature Elf\nPT:1/1\nOracle:";
const ARMY: &str = "Name:Test Sand Market\nManaCost:3\nTypes:Enchantment\nR:Event$ CreateToken | ValidToken$ Card.YouCtrl | ActiveZones$ Battlefield | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const KILL: &str = "Name:Test Sandstorm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const LEND: &str = "Name:Test Red Soil\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Land.YouCtrl | Types$ Creature | Power$ 4 | Toughness$ 5 | SpellDescription$ Text.\nOracle:Target land you control becomes a creature.";
const DOUBLE: &str = "Name:Test Copper Echo\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
const CLAIM: &str = "Name:Test Red Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[HOST, HOUND, MIST, BEAR, ARMY, KILL, LEND, DOUBLE, CLAIM],
            &[],
        ),
        1203,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Test Sandstorm"]);
    sc
}
fn enter(sc: Scenario, card: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().target_object(card).pass_all();
    s
}
fn attack(s: &mut Script) {
    let leader = s.find(A, Battlefield, NAME).unwrap();
    s.pass_all().pass_all().pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{attacker,defender:B} if *attacker==leader),
    );
    assert_eq!(s.st.stack.len(), 1);
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
fn to_end(s: &mut Script) {
    for _ in 0..22 {
        if s.st.turn.step == Step::End {
            break;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    assert_eq!(s.st.turn.step, Step::End);
}

#[test]
fn cr_508_4_doubled_copies_attack_each_player_and_have_only_copiable_values() {
    let mut sc = setup();
    let wolf = sc.card(A, Battlefield, WOLF);
    sc.counters(wolf, CounterKind::PlusOne, 3);
    sc.card(A, Battlefield, "Test Sand Market");
    let mut s = enter(sc, wolf);
    let source = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("up to one")
            && text.contains("until")
            && text.contains("for each opponent")
            && text.contains("attacking that opponent")
            && text.contains("end step")
            && text.contains("sacrifice those tokens"),
        "{text}"
    );
    attack(&mut s);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let combat = g.st.combat.as_ref().unwrap();
        assert_eq!(combat.attackers.len(), 5);
        for p in [B, C] {
            let mut n = 0;
            for attack in combat
                .attackers
                .iter()
                .filter(|a| a.attacker != source && a.defender == p)
            {
                let object = g.st.object(attack.attacker);
                assert!(object.is_token && object.tapped);
                assert_eq!(g.name(object.id), WOLF);
                assert_eq!(chars(&g.st, object.id).power, Some(2));
                n += 1;
            }
            assert_eq!(n, 2);
        }
        assert_eq!(g.st.player(A).attackers_declared_this_turn.len(), 1);
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.delayed.len(), 1);
        to_end(g);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert!(tokens(g).is_empty());
        assert_eq!(g.st.player(A).life, 40);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_603_6a_copied_entry_abilities_trigger_for_each_new_creature() {
    let mut sc = setup();
    let mist = sc.card(A, Battlefield, "Test Silver Mist");
    let mut s = enter(sc, mist);
    attack(&mut s);
    s.pass_all();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![1, 0]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 44);
}

#[test]
fn cr_607_3_copied_entry_creates_one_copy_per_link_for_each_opponent() {
    let mut sc = setup();
    let wolf = sc.card(A, Battlefield, WOLF);
    let elf = sc.card(A, Battlefield, ELF);
    sc.card(A, Battlefield, "Test Copper Echo");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().target_object(wolf);
    let trigger = s.st.stack[0].id;
    s.activate("Test Copper Echo")
        .target_object(trigger)
        .pay()
        .pass_all()
        .target_object(elf)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    attack(&mut s);
    s.pass_all();
    for p in [B, C] {
        for kind in [WOLF, ELF] {
            assert_eq!(
                s.st.combat
                    .as_ref()
                    .unwrap()
                    .attackers
                    .iter()
                    .filter(|a| a.defender == p && s.name(a.attacker) == kind)
                    .count(),
                1
            );
        }
    }
    assert_eq!(s.st.delayed.len(), 1);
    s.cast("Test Sandstorm").target(NAME).pay().pass_all();
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(tokens(&s).len(), 4);
    to_end(&mut s);
    s.pass_all();
    assert!(tokens(&s).is_empty());
}

#[test]
fn cr_610_3b_departure_before_entry_or_attack_resolution_prevents_copies() {
    for early in [true, false] {
        let mut sc = setup();
        let wolf = sc.card(A, Battlefield, WOLF);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().target_object(wolf);
        if !early {
            s.pass_all();
            attack(&mut s);
        }
        s.cast("Test Sandstorm")
            .target(NAME)
            .pay()
            .pass_all()
            .pass_all();
        let back = s.find(A, Battlefield, WOLF).unwrap();
        assert_eq!(back == wolf, early);
        assert!(tokens(&s).is_empty() && s.st.zones.exile.is_empty());
    }
}

#[test]
fn cr_707_2_an_animated_land_has_tapped_nonattacking_copies() {
    let mut sc = setup();
    let land = sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, "Test Red Soil");
    let mut s = Script::new(sc.build());
    s.cast("Test Red Soil").target_object(land).pay().pass_all();
    s.cast(NAME).pass_all().target_object(land).pass_all();
    attack(&mut s);
    s.pass_all();
    assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
    assert_eq!(tokens(&s).len(), 2);
    for id in tokens(&s) {
        assert!(s.st.object(id).tapped);
        assert_eq!(s.name(id), "Forest");
    }
}

#[test]
fn cr_701_21a_sacrifice_only_tokens_you_still_control() {
    let mut sc = setup();
    let wolf = sc.card(A, Battlefield, WOLF);
    sc.card(B, Hand, "Test Red Theft");
    let mut s = enter(sc, wolf);
    attack(&mut s);
    s.pass_all();
    to_end(&mut s);
    let chosen = tokens(&s)[0];
    s.pass()
        .cast("Test Red Theft")
        .target_object(chosen)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(tokens(&s), [chosen]);
    assert_eq!(chars(&s.st, chosen).controller, B);
}

#[test]
fn cr_601_2c_skipping_the_target_makes_no_attackers() {
    let mut sc = setup();
    let wolf = sc.card(A, Battlefield, WOLF);
    sc.sick(wolf);
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pass_all()
        .respond(Response::Pick(vec![]))
        .pass_all();
    assert!(s.st.zones.exile.is_empty());
    attack(&mut s);
    s.pass_all();
    assert!(tokens(&s).is_empty());
}

#[test]
fn reject_unlinked_exile_or_mismatched_defender() {
    for bad in [
        HOST.replace(
            "Defined$ ValidExile Card.ExiledWithSource",
            "Defined$ Imprinted",
        ),
        HOST.replace("TokenAttacking$ RememberedPlayer", "TokenAttacking$ True"),
        HOST.replace("YourSacrifice", "YourSacrificeCombat"),
        HOST.replace("Duration$ UntilHostLeavesPlay", "Duration$ Permanent"),
        HOST.replace("ChangeZoneTable$ True", "ChangeZoneTable$ False"),
        HOST.replace("TokenTapped$ True", "TokenTapped$ False"),
        HOST.replace("RepeatPlayers$ Opponent", "RepeatPlayers$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

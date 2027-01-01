//! D-819. CR 101.2, 118.3, 120.3d, 122.5–6, 614.12 and 702.136.
use card_model::{CardType, CounterKind as C, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CALM: &str = "Name:Test Summer Sunset\nManaCost:0\nTypes:Enchantment\n\
 S:Mode$ CantPutCounter | ValidPlayer$ Player | Description$ Text.\n\
 S:Mode$ CantPutCounter | AffectedZone$ Battlefield | ValidCard$ Creature.inZoneBattlefield,Artifact.inZoneBattlefield,Land.inZoneBattlefield | Description$ Text.\nOracle:Text.";
const HAWK: &str = "Name:Test Summer Hawk\nManaCost:0\nTypes:Creature Bird\nPT:2/3\n\
 S:Mode$ CantPutCounter | ValidCard$ Creature.YouCtrl | CounterType$ M1M1 | Description$ Text.\nOracle:Text.";
const WALL: &str = "Name:Test Summer Wall\nManaCost:0\nTypes:Creature Wall\nPT:0/3\n\
 S:Mode$ CantPutCounter | ValidCard$ Creature.OppCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
const CASTLE: &str = "Name:Test Summer Castle\nManaCost:0\nTypes:Artifact\nK:etbCounter:CHARGE:3\n\
 S:Mode$ CantPutCounter | ValidCard$ Card.Self+inZoneBattlefield | Description$ Text.\nOracle:Text.";
const CUB: &str = "Name:Test Summer Cub\nManaCost:0\nTypes:Creature Bear\nPT:1/3\nK:etbCounter:P1P1:2\n\
 A:AB$ Untap | Cost$ AddCounter<1/M1M1> | SpellDescription$ Text.\nOracle:Text.";
const TWINS: &str = "Name:Test Summer Twin\nManaCost:0\nTypes:Creature Illusion\nPT:1/1\n\
 K:ETBReplacement:Copy:Find:Optional\nSVar:Find:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str =
    "Name:Test Summer Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nK:Riot\nOracle:Text.";
const MOUSE: &str =
    "Name:Test Summer Mouse\nManaCost:0\nTypes:Creature Mouse\nPT:1/1\nK:Fabricate:2\nOracle:Text.";
const SERVO: (&str, &str) = (
    "c_1_1_a_servo",
    "Name:Test Summer Cog\nManaCost:no cost\nTypes:Artifact Creature Servo\nPT:1/1\nOracle:",
);
const MAGE: &str = "Name:Test Summer Walker\nManaCost:0\nTypes:Legendary Planeswalker Toy\nLoyalty:4\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const METAL: &str = "Name:Test Summer Metal\nManaCost:0\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Planeswalker | AddType$ Artifact | Description$ Text.\nOracle:Text.";
const BITE: &str = "Name:Test Summer Bite\nManaCost:0\nTypes:Creature Snake\nPT:2/2\nK:Wither\n\
 A:AB$ DealDamage | Cost$ T | ValidTgts$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const GROW: &str = "Name:Test Summer Grow\nManaCost:0\nTypes:Instant\n\
 A:SP$ PutCounter | ValidTgts$ Permanent | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const RECALL: &str = "Name:Test Summer Recall\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const SHIFT: &str = "Name:Test Summer Shift\nManaCost:0\nTypes:Artifact\n\
 A:AB$ MoveCounter | Cost$ T | ValidTgts$ Permanent.YouCtrl | TargetMin$ 2 | TargetMax$ 2 | CounterType$ Any | CounterNum$ Any | SpellDescription$ Text.\nOracle:Move counters between permanents you control.";
const SHATTER: &str = "Name:Test Summer Break\nManaCost:0\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(
            &[
                CALM, HAWK, WALL, CASTLE, CUB, TWINS, FOX, MOUSE, MAGE, METAL, BITE, GROW, RECALL,
                SHIFT, SHATTER,
            ],
            &[SERVO],
        ),
        819,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.cards(
        A,
        Hand,
        &["Test Summer Break", "Test Summer Grow", "Test Summer Grow"],
    );
    sc
}

#[test]
fn cr_118_3_a_counter_cost_must_be_possible_and_existing_counters_remain() {
    let mut sc = scene();
    let hawk = sc.card(A, Battlefield, "Test Summer Hawk");
    let cub = sc.card(A, Battlefield, "Test Summer Cub");
    sc.tapped(cub);
    sc.counters(cub, C::MinusOne, 1);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(hawk)).join(" ");
    assert!(
        text.contains("Creatures you control can't have -1/-1 counters put on them"),
        "{text}"
    );
    assert_eq!(s.st.object(cub).counters_of(C::MinusOne), 1);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==cub)));
    s.cast("Test Summer Break")
        .target_object(hawk)
        .pay()
        .pass_all();
    s.activate("Test Summer Cub").pay().pass_all();
    assert!(!s.st.object(cub).tapped);
    assert_eq!(s.st.object(cub).counters_of(C::MinusOne), 2);
}

#[test]
fn cr_120_3d_wither_does_not_mark_damage_when_its_counter_is_prohibited() {
    for player in [A, B] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Summer Hawk");
        let bite = sc.card(A, Battlefield, "Test Summer Bite");
        let cub = sc.card(player, Battlefield, "Test Summer Cub");
        let mut s = Script::new(sc.build());
        s.activate("Test Summer Bite").target_object(cub).pass_all();
        assert_eq!(
            s.count(|e| matches!(e,Event::DamageDealt{source,amount:2,..} if *source==bite)),
            1
        );
        assert_eq!(s.st.object(cub).damage_marked, 0);
        assert_eq!(
            s.st.object(cub).counters_of(C::MinusOne),
            if player == A { 0 } else { 2 }
        );
        if player == A {
            s.cast("Test Summer Grow")
                .target_object(cub)
                .pay()
                .pass_all();
            assert_eq!(s.st.object(cub).counters_of(C::PlusOne), 1);
        }
    }
}

#[test]
fn cr_122_5_only_permitted_kinds_can_move() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Summer Wall");
    sc.card(A, Battlefield, "Test Summer Shift");
    let from = sc.card(A, Battlefield, "Forest");
    sc.counters(from, C::PlusOne, 3);
    sc.counters(from, C::CHARGE, 2);
    let cub = sc.card(A, Battlefield, "Test Summer Cub");
    let mut s = Script::new(sc.build());
    s.activate("Test Summer Shift")
        .target_object(from)
        .target_object(cub)
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::MoveCounters);
    assert!(s.options().iter().all(|o| matches!(
        o,
        OptionDesc::CounterMove {
            kind: C::CHARGE,
            ..
        }
    )));
    s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.respond(engine_core::Response::Allocate(vec![2, 0]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.object(from).counters_of(C::PlusOne), 3);
    assert_eq!(s.st.object(cub).counters_of(C::PlusOne), 0);
    assert_eq!(s.st.object(cub).counters_of(C::CHARGE), 2);
}

#[test]
fn cr_614_12_an_entrant_can_protect_itself_and_a_copy_sees_its_final_abilities() {
    let self_ban=CUB.replace("A:AB$ Untap","S:Mode$ CantPutCounter | ValidCard$ Card.Self+inZoneBattlefield | Description$ Text.\nA:AB$ Untap");
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[&self_ban, TWINS, CASTLE, GROW], &[]),
        819,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[
            "Test Summer Cub",
            "Test Summer Twin",
            "Test Summer Castle",
            "Test Summer Grow",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Summer Cub").pass_all();
    let cub = s.find(A, Battlefield, "Test Summer Cub").unwrap();
    s.cast("Test Summer Twin")
        .pass_all()
        .pick("copy", |_, o| *o == OptionDesc::Card { card: cub });
    let twin = s.find(A, Battlefield, "Test Summer Twin").unwrap();
    assert_eq!(chars(&s.st, twin).name, "Test Summer Cub");
    s.cast("Test Summer Castle").pass_all();
    let castle = s.find(A, Battlefield, "Test Summer Castle").unwrap();
    s.cast("Test Summer Grow")
        .target_object(castle)
        .pay()
        .pass_all();
    for id in [cub, twin, castle] {
        assert!(s.st.object(id).counters.is_empty());
    }
}

#[test]
fn cr_614_12_a_simultaneously_entering_source_does_not_prohibit_entry_counters() {
    let guard = WALL.replace("Creature.OppCtrl", "Creature.YouCtrl");
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[&guard, CUB, RECALL, GROW], &[]),
        819,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Graveyard, &["Test Summer Wall", "Test Summer Cub"]);
    sc.cards(A, Hand, &["Test Summer Recall", "Test Summer Grow"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Summer Recall").pass_all();
    let cub = s.find(A, Battlefield, "Test Summer Cub").unwrap();
    assert_eq!(s.st.object(cub).counters_of(C::PlusOne), 2);
    s.cast("Test Summer Grow")
        .target_object(cub)
        .pay()
        .pass_all();
    assert_eq!(s.st.object(cub).counters_of(C::PlusOne), 2);
}

#[test]
fn cr_614_12_apply_the_type_list_to_the_prospective_permanent() {
    for metallic in [true, false] {
        let mut sc = scene();
        let calm = sc.card(A, Battlefield, "Test Summer Sunset");
        if metallic {
            sc.card(A, Battlefield, "Test Summer Metal");
        }
        sc.card(A, Hand, "Test Summer Walker");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(calm)).join(" ");
        assert!(
            text.contains("Players can't get counters")
                && text.contains("Counters can't be put on"),
            "{text}"
        );
        s.cast("Test Summer Walker").pass_all();
        if metallic {
            assert!(s.find(A, Graveyard, "Test Summer Walker").is_some());
        } else {
            let id = s.find(A, Battlefield, "Test Summer Walker").unwrap();
            assert!(chars(&s.st, id).is(CardType::Planeswalker));
            assert_eq!(s.st.object(id).counters_of(C::LOYALTY), 4);
        }
    }
}

#[test]
fn cr_702_136a_riot_gets_haste_and_fabricate_creates_tokens_without_counter_choices() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Summer Sunset");
    sc.cards(A, Hand, &["Test Summer Fox", "Test Summer Mouse"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Summer Fox").pass_all();
    let fox = s.find(A, Battlefield, "Test Summer Fox").unwrap();
    assert!(chars(&s.st, fox).has(Keyword::Haste));
    s.cast("Test Summer Mouse").pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).is_token)
            .count(),
        2
    );
    assert_eq!(s.count(|e| matches!(e, Event::CountersPut { .. })), 0);
}

#[test]
fn cr_616_1c_token_copies_use_the_existing_prohibition_before_replacements() {
    let copy = "Name:Test Summer Mirror\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let twice = "Name:Test Summer Spring\nManaCost:1\nTypes:Enchantment\n\
    R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | EffectOnly$ True | ValidCounterType$ P1P1 | ReplaceWith$ More | Description$ Text.\n\
    SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
    for blocked in [true, false] {
        let mut sc = Scenario::new(
            GameConfig::free_for_all(2),
            forge_test_catalog(&[copy, CUB, WALL, twice], &[]),
            819,
        );
        sc.turn(A, Step::PrecombatMain);
        let cub = sc.card(B, Battlefield, "Test Summer Cub");
        sc.card(A, Hand, "Test Summer Mirror");
        let spring = sc.card(A, Battlefield, "Test Summer Spring");
        if blocked {
            sc.card(B, Battlefield, "Test Summer Wall");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Summer Mirror")
            .target_object(cub)
            .pay()
            .pass_all();
        let id = *s
            .st
            .zones
            .battlefield
            .iter()
            .find(|&&id| s.st.object(id).is_token)
            .unwrap();
        assert_eq!(
            s.st.object(id).counters_of(C::PlusOne),
            if blocked { 0 } else { 4 }
        );
        assert_eq!(
            s.count(|e| matches!(e,Event::Replaced{source} if *source==spring)),
            usize::from(!blocked)
        );
    }
}

#[test]
fn ambiguous_scopes_and_other_zones_block() {
    for bad in [
        CALM.replace("AffectedZone$ Battlefield", "AffectedZone$ Graveyard"),
        HAWK.replace("Creature.YouCtrl", "Creature.YouCtrl,Artifact.OppCtrl"),
        WALL.replace("Creature.OppCtrl", "Creature.OppCtrl+Green"),
        CASTLE.replace("Card.Self+inZoneBattlefield", "Card.Self+inZoneExile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

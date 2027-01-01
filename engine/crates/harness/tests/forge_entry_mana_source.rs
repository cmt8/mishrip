//! D-1147. The mana spent on the incoming creature spell.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, mana::ManaType::Green, player_view,
    testing::Scenario, zones::Zone::*,
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script,
    text::option_line,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GRANT: &str = "Name:Test Tin Mold\nManaCost:3\nTypes:Artifact\n\
 K:ETBReplacement:Other:Boost:Mandatory:Battlefield:Creature.YouCtrl\n\
 SVar:Boost:DB$ PutCounter | ETB$ True | Defined$ ReplacedCard | CounterType$ P1P1 | CounterNum$ N | SpellDescription$ Text.\n\
 SVar:N:ReplacedCard$CastTotalManaSpent Artifact\nOracle:Text.";
const CHIP: &str = "Name:Test Tin Chip\nManaCost:0\nTypes:Artifact Treasure\n\
 A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const CELL: &str = "Name:Test Tin Battery\nManaCost:1\nTypes:Artifact Creature Construct\nPT:1/1\n\
 A:AB$ Mana | Cost$ T | Produced$ G | Amount$ 2 | RestrictValid$ Spell.Creature | SpellDescription$ Text.\nOracle:Text.";
const SMALL: &str = "Name:Test Wood Pup\nManaCost:G\nTypes:Creature Dog\nPT:1/1\nOracle:";
const LARGE: &str = "Name:Test Wood Hound\nManaCost:G G G\nTypes:Creature Dog\nPT:2/2\nOracle:";
const COPY: &str = "Name:Test Wood Echo\nManaCost:0\nTypes:Instant\n\
 A:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
const DOUBLE: &str = "Name:Test Tin Mirror\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.\n\
 SVar:Twice:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ Total\nSVar:Total:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn scene(grant: &str, owner: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[grant, CHIP, CELL, SMALL, LARGE, COPY, DOUBLE], &[]),
        1147,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(owner, Battlefield, "Test Tin Mold");
    sc.cards(
        A,
        Hand,
        &["Test Wood Pup", "Test Wood Hound", "Test Wood Echo"],
    );
    sc
}
#[test]
fn choose_a_unit_after_a_sacrifice_and_keep_only_its_public_source_class() {
    for spent in [true, false] {
        let mut sc = scene(GRANT, A);
        sc.cards(A, Battlefield, &["Test Tin Chip", "Forest"]);
        let mut s = Script::new(sc.build());
        let mold = s.find(A, Battlefield, "Test Tin Mold").unwrap();
        let text = rules_text(s.st.card_def(mold)).join(" ");
        assert!(
            text.contains("an additional +1/+1 counter")
                && text.contains("an artifact source spent to cast it"),
            "{text}"
        );
        s.tap("Test Tin Chip", Green)
            .tap("Forest", Green)
            .cast("Test Wood Pup");
        assert_eq!(s.kind(), ChoiceKind::SpendMana { mana: Green });
        let view = player_view(&s.st, A);
        assert!(
            matches!(s.options()[1],OptionDesc::PoolMana{origin,..} if origin.artifact && origin.source.is_none())
        );
        assert!(option_line(&view, &s.options()[1]).contains("from an artifact"));
        assert_ne!(
            option_line(&view, &s.options()[1]),
            option_line(&view, &s.options()[0])
        );
        let mut repeat = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut repeat] {
            g.respond(Response::Allocate(if spent {
                vec![0, 1]
            } else {
                vec![1, 0]
            }));
            assert_eq!(g.st.stack[0].facts.paid_from.artifact, u32::from(spent));
            g.pass_all();
            let id = g.find(A, Battlefield, "Test Wood Pup").unwrap();
            assert_eq!(g.st.object(id).counters_of(PlusOne), u32::from(spent));
        }
        assert_eq!(s.st.state_hash(), repeat.st.state_hash());
    }
}
#[test]
fn count_restricted_units_not_sources_and_apply_counter_replacements() {
    for (source, expected) in [("Artifact", 3), ("Creature", 2), ("Treasure", 1)] {
        let mut sc = scene(
            &GRANT.replace("Spent Artifact", &format!("Spent {source}")),
            A,
        );
        sc.cards(
            A,
            Battlefield,
            &["Test Tin Chip", "Test Tin Battery", "Test Tin Mirror"],
        );
        let mut s = Script::new(sc.build());
        s.tap("Test Tin Chip", Green)
            .tap("Test Tin Battery", Green)
            .cast("Test Wood Hound")
            .pay();
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        let id = s.find(A, Battlefield, "Test Wood Hound").unwrap();
        assert_eq!(s.st.object(id).counters_of(PlusOne), 2 * expected);
    }
}
#[test]
fn another_player_and_a_direct_spell_copy_have_no_claim_to_the_payment() {
    for owner in [A, B] {
        let mut sc = scene(GRANT, owner);
        sc.card(A, Battlefield, "Test Tin Chip");
        let mut s = Script::new(sc.build());
        s.tap("Test Tin Chip", Green)
            .cast("Test Wood Pup")
            .pay()
            .cast("Test Wood Echo")
            .target("Test Wood Pup")
            .pay()
            .pass_all();
        assert_eq!(s.st.stack[0].facts.paid_from.artifact, 1);
        assert_eq!(s.st.stack[1].facts.paid_from.artifact, 0);
        s.pass_all();
        let copy = s.find(A, Battlefield, "Test Wood Pup").unwrap();
        assert_eq!(s.st.object(copy).counters_of(PlusOne), 0);
        s.pass_all();
        let original =
            s.st.zones
                .battlefield
                .iter()
                .copied()
                .find(|&id| id != copy && s.name(id) == "Test Wood Pup")
                .unwrap();
        assert_eq!(
            s.st.object(original).counters_of(PlusOne),
            u32::from(owner == A)
        );
    }
}
#[test]
fn reject_unknown_sources_and_other_events() {
    for bad in [
        GRANT.replace("Spent Artifact", "Spent Land"),
        GRANT.replace("Spent Artifact", "Spent Artifact.YouCtrl"),
        GRANT.replace("ReplacedCard$Cast", "TriggeredCard$Cast"),
        GRANT.replace("Defined$ ReplacedCard", "Defined$ Self"),
        GRANT.replace("CounterNum$ N", "CounterNum$ N | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
// D-1262. CR 106.3, 400.7d. Explicit entry replacement form.
const TREASURES: &str = "Name:Test Tin Mold\nManaCost:1\nTypes:Artifact\n\
 R:Event$ Moved | Destination$ Battlefield | ValidCard$ Creature.YouCtrl+Other | ActiveZones$ Battlefield | ReplacementResult$ Updated | ReplaceWith$ Bonus | Description$ Text.\n\
 SVar:Bonus:DB$ PutCounter | ETB$ True | Defined$ ReplacedCard | CounterNum$ Units | CounterType$ P1P1\n\
 SVar:Units:ReplacedCardLKI$CastTotalManaSpent Treasure\nOracle:Text.";
#[test]
fn choose_whether_to_spend_a_treasure_unit_and_never_grant_counters_to_a_copy() {
    for spent in [false, true] {
        let mut sc = scene(TREASURES, A);
        sc.cards(A, Battlefield, &["Test Tin Chip", "Forest"]);
        let mut s = Script::new(sc.build());
        let grant = s.find(A, Battlefield, "Test Tin Mold").unwrap();
        let text = rules_text(s.st.card_def(grant)).join(" ");
        assert!(
            text.contains("other creature") && text.contains("from a Treasure spent to cast"),
            "{text}"
        );
        s.tap("Test Tin Chip", Green)
            .tap("Forest", Green)
            .cast("Test Wood Pup");
        assert_eq!(s.kind(), ChoiceKind::SpendMana { mana: Green });
        let view = player_view(&s.st, A);
        assert_eq!(s.options().len(), 2);
        let payment = s
            .options()
            .iter()
            .map(|o| u32::from(option_line(&view, o).contains("from a Treasure") == spent))
            .collect();
        s.respond(Response::Allocate(payment))
            .cast("Test Wood Echo")
            .target("Test Wood Pup")
            .pay()
            .pass_all();
        assert_eq!(s.st.stack[0].facts.paid_from.treasure, u32::from(spent));
        assert_eq!(s.st.stack[1].facts.paid_from.treasure, 0);
        s.pass_all();
        let copy = s.find(A, Battlefield, "Test Wood Pup").unwrap();
        assert_eq!(s.st.object(copy).counters_of(PlusOne), 0);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        let original =
            s.st.zones
                .battlefield
                .iter()
                .copied()
                .find(|&id| id != copy && s.name(id) == "Test Wood Pup")
                .unwrap();
        assert_eq!(s.st.object(original).counters_of(PlusOne), u32::from(spent));
    }
}
#[test]
fn a_source_filter_requires_a_payment_on_the_incoming_card() {
    for bad in [
        TREASURES.replace("Treasure", "Food"),
        TREASURES.replace("ReplacedCardLKI$", "TriggeredCard$"),
        TREASURES.replace("Defined$ ReplacedCard", "Defined$ Self"),
        TREASURES.replace("ETB$ True", "ETB$ False"),
        TREASURES.replace("CounterNum$ Units", "CounterNum$ Units | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

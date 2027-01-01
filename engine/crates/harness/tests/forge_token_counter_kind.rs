//! D-2183. See docs/rules-notes/d2183-token-counter-search.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const STAG: &str = "Name:Test Bark Stag\nManaCost:no cost\nTypes:Creature Elk\nPT:2/2\nOracle:";
const CALL: &str = "Name:Test Bark Horn\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
A:AB$ Token | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | TokenScript$ test_bark_stag | TokenOwner$ You | RememberTokens$ True | SubAbility$ Pick | SpellDescription$ Text.\n\
SVar:Pick:DB$ PutCounter | Defined$ Remembered | CounterType$ Vigilance,Reach,Trample | CounterNum$ 1 | SubAbility$ Done\n\
SVar:Done:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const DOUBLE: &str = "Name:Test Bark Echo\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Edit | Description$ Text.\nSVar:Edit:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const SEARCH: &str = "Name:Test Bark Seer\nManaCost:2\nTypes:Legendary Planeswalker Jace\nLoyalty:3\n\
A:AB$ Effect | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | Ultimate$ True | Triggers$ Once | SpellDescription$ Text.\n\
SVar:Once:Mode$ SpellCast | ValidCard$ Creature | ValidActivatingPlayer$ You | OneOff$ True | TriggerZones$ Command | Execute$ Find | TriggerDescription$ Text.\n\
SVar:Find:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Creature.cmcLTValue | ChangeNum$ 1\n\
SVar:Value:TriggeredSpellAbility$CardManaCostLKI\nOracle:Text.";
const CAT: &str = "Name:Test Bark Cat\nManaCost:G\nTypes:Creature Cat\nPT:1/2\nOracle:";
const FOX: &str = "Name:Test Bark Fox\nManaCost:1 G\nTypes:Creature Fox\nPT:3/1\nOracle:";
const SPELL: &str = "Name:Test Bark Boon\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Bark Snare\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[CALL, DOUBLE, SEARCH, CAT, FOX, SPELL, STOP],
            &[("test_bark_stag", STAG)],
        ),
        2183,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 4);
    }
    sc
}
#[test]
fn cr_614_6_replaced_token_creation_shares_one_kind_of_counter() {
    for twice in [true, false] {
        let mut sc = scene();
        if twice {
            sc.card(A, Battlefield, "Test Bark Echo");
        }
        let source = sc.card(A, Battlefield, "Test Bark Horn");
        sc.counters(source, card_model::CounterKind::LOYALTY, 3);
        let mut s = Script::new(sc.build());
        s.activate("Test Bark Horn").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCounter);
        assert_eq!(s.options().len(), 3);
        let ids: Vec<_> =
            s.st.zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| s.name(id) == "Test Bark Stag")
                .collect();
        assert_eq!(ids.len(), if twice { 2 } else { 1 });
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("reach",|_,o|matches!(o,OptionDesc::ExistingCounter{kind,..} if kind.keyword()==Some(Keyword::Reach)));
            assert_eq!(g.kind(), ChoiceKind::Priority);
            for &id in &ids {
                assert!(chars(&g.st, id).has(Keyword::Reach));
            }
        }
    }
}
#[test]
fn cr_603_7_only_the_next_creature_and_only_a_lower_mana_value() {
    for counter in [true, false] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, "Test Bark Seer");
        sc.counters(source, card_model::CounterKind::LOYALTY, 3);
        sc.cards(A, Battlefield, &["Forest", "Forest", "Forest"]);
        sc.cards(
            A,
            Hand,
            &[
                "Test Bark Fox",
                "Test Bark Cat",
                "Test Bark Snare",
                "Test Bark Boon",
            ],
        );
        sc.cards(
            A,
            Library,
            &["Test Bark Cat", "Test Bark Fox", "Test Bark Boon"],
        );
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(text.contains("mana value less than"), "{text}");
        s.activate("Test Bark Seer").pay().pass_all();
        s.cast("Test Bark Boon").pass_all();
        assert!(s.st.stack.is_empty());
        s.cast("Test Bark Fox").pay();
        assert_eq!(s.st.stack.len(), 2);
        if counter {
            s.cast("Test Bark Snare").target("Test Bark Fox").pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.options().len(), 1);
        s.respond(Response::Pick(vec![0]));
        assert!(s.find(A, Battlefield, "Test Bark Cat").is_some());
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        if !counter {
            s.pass_all();
        }
        s.cast("Test Bark Cat").pay();
        assert_eq!(s.st.stack.len(), 1);
    }
}
#[test]
fn reject_repeated_cast_triggers_wrong_comparisons_and_other_token_counts() {
    for bad in [
        SEARCH.replace("OneOff$ True", "OneOff$ False"),
        SEARCH.replace("cmcLT", "cmcLE"),
        SEARCH.replace("CardManaCostLKI", "CardPower"),
        CALL.replace(
            "RememberTokens$ True",
            "RememberTokens$ True | TokenAmount$ 2",
        ),
    ] {
        let lib = card_db::forge::Library::build(
            &[("test".into(), bad)],
            &[("test_bark_stag".into(), STAG.into())],
            None,
        );
        assert!(!lib.blocked.is_empty());
    }
    assert!(
        !forge_test_blockers(&SEARCH.replace("ValidCard$ Creature", "ValidCard$ Land")).is_empty()
    );
}

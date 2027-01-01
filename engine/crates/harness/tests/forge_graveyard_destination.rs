//! D-904. CR 400.3, 614.1a, 614.6 and 616.1.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FIELD: &str = "Name:Test Quiet Garden\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Clear | TriggerDescription$ Text.\n\
 SVar:Clear:DB$ ChangeZoneAll | ChangeType$ Card | Origin$ Graveyard | Destination$ Exile\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Send | Description$ Text.\n\
 SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\n\
 Oracle:When Test Quiet Garden enters, exile all graveyards.\\nIf a card or token would be put into a graveyard from anywhere, exile it instead.";
const BIRD: &str = "Name:Test Quiet Tern\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
const RETURN: &str = "Name:Test Quiet Kite\nManaCost:1\nTypes:Creature Bird\nPT:1/1\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Spin | Description$ Text.\n\
 SVar:Spin:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Library | Shuffle$ True\nOracle:If Test Quiet Kite would die, shuffle it into its owner's library instead.";
const WATCH: &str = "Name:Test Quiet Bell\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ ChangesZone | ValidCard$ Creature | Origin$ Battlefield | Destination$ Graveyard | Execute$ Prize | TriggerDescription$ Text.\n\
 SVar:Prize:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const TAKE: &str = "Name:Test Quiet Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Quiet Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Quiet Storm\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const MILL: &str = "Name:Test Quiet River\nManaCost:0\nTypes:Instant\nA:SP$ Mill | NumCards$ 1 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const TOSS: &str = "Name:Test Quiet Gust\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Mode$ Random | ValidTgts$ Player | NumCards$ 1 | SpellDescription$ Text.\nOracle:Target player discards a card at random.";
const MAKE: &str = "Name:Test Quiet Nest\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_quiet | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: &str =
    "Name:Test Quiet Fledgling\nManaCost:no cost\nTypes:Creature Bird\nPT:1/1\nOracle:";
fn setup(filter: &str) -> Scenario {
    let field = FIELD.replace("ValidCard$ Card |", &format!("ValidCard$ {filter} |"));
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                &field, BIRD, RETURN, WATCH, TAKE, BREAK, SWEEP, MILL, TOSS, MAKE,
            ],
            &[("test_quiet", TOKEN)],
        ),
        904,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Quiet Fall",
            "Test Quiet River",
            "Test Quiet Loan",
            "Test Quiet Storm",
            "Test Quiet Gust",
            "Test Quiet Nest",
        ],
    );
    sc
}
#[test]
fn replacement_operates_during_the_entry_trigger_and_catches_discard_mill_and_resolved_spells() {
    let mut sc = setup("Card");
    sc.card(A, Hand, "Test Quiet Garden");
    sc.card(B, Hand, "Test Quiet Tern");
    sc.card(A, Graveyard, "Forest");
    sc.card(B, Graveyard, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Quiet Garden").pass_all();
    let field = s.find(A, Battlefield, "Test Quiet Garden").unwrap();
    let text = rules_text(s.st.card_def(field)).join(" ");
    assert!(
        text.contains("a card or token would be put into a graveyard from anywhere"),
        "{text}"
    );
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Quiet Gust").target_player(B).pass_all();
    assert!(s.find(B, Exile, "Test Quiet Tern").is_some());
    assert!(s.find(A, Exile, "Test Quiet Gust").is_some());
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e, Event::Discarded { player: B, .. }))
    );
    for p in [A, B] {
        assert!(s.find(p, Graveyard, "Forest").is_some());
    }
    s.pass_all();
    for p in [A, B] {
        assert!(s.find(p, Graveyard, "Forest").is_none());
    }
    s.cast("Test Quiet River").target_player(B).pass_all();
    assert!(s.find(A, Exile, "Test Quiet River").is_some());
    assert_eq!(
        s.st.objects
            .values()
            .filter(|o| o.owner == B && o.zone == Exile)
            .count(),
        3
    );
}
#[test]
fn simultaneous_destruction_exiles_the_replacement_source_too() {
    let mut sc = setup("Card");
    sc.card(A, Battlefield, "Test Quiet Garden");
    sc.card(B, Battlefield, "Test Quiet Tern");
    let mut s = Script::new(sc.build());
    s.cast("Test Quiet Storm").pass_all();
    assert!(s.find(A, Exile, "Test Quiet Garden").is_some());
    assert!(s.find(B, Exile, "Test Quiet Tern").is_some());
    assert!(s.find(A, Graveyard, "Test Quiet Storm").is_some());
}
#[test]
fn tokens_still_cease_to_exist_but_only_trigger_death_if_they_went_to_the_graveyard() {
    for (filter, to) in [
        ("Card", Exile),
        ("Card.YouOwn", Exile),
        ("Card.!token+YouOwn", Graveyard),
        ("Instant,Sorcery", Graveyard),
    ] {
        let mut sc = setup(filter);
        sc.cards(A, Battlefield, &["Test Quiet Garden", "Test Quiet Bell"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Quiet Nest").pass_all();
        let bird = s.find(A, Battlefield, "Test Quiet Fledgling").unwrap();
        s.cast("Test Quiet Fall").target_object(bird).pass_all();
        assert!(
            s.events
                .iter()
                .any(|e| matches!(e,Event::ZoneChange{old,to:zone,..}if *old==bird && *zone==to))
        );
        assert!(s.find(A, to, "Test Quiet Fledgling").is_none());
        assert_eq!(s.st.stack.len(), usize::from(to == Graveyard));
        assert!(s.find(A, Exile, "Test Quiet Fall").is_some());
    }
}
#[test]
fn ownership_survives_theft_and_a_creature_filter_ignores_spells_of_other_types() {
    for (filter, to, spell) in [
        ("Card.YouOwn", Graveyard, Exile),
        ("Card.Creature+!token+OppOwn", Exile, Graveyard),
        ("Instant,Sorcery", Graveyard, Exile),
    ] {
        let mut sc = setup(filter);
        sc.card(A, Battlefield, "Test Quiet Garden");
        let bird = sc.card(B, Battlefield, "Test Quiet Tern");
        let mut s = Script::new(sc.build());
        s.cast("Test Quiet Loan").target_object(bird).pass_all();
        assert_eq!(engine_core::layers::controller_of(&s.st, bird), A);
        s.cast("Test Quiet Fall").target_object(bird).pass_all();
        assert!(s.find(B, to, "Test Quiet Tern").is_some());
        assert!(s.find(A, spell, "Test Quiet Fall").is_some());
    }
}
#[test]
fn the_affected_controller_chooses_one_replacement_and_can_resume_that_choice() {
    for banish in [true, false] {
        let mut sc = setup("Card");
        let field = sc.card(A, Battlefield, "Test Quiet Garden");
        let bird = sc.card(B, Battlefield, "Test Quiet Kite");
        let mut s = Script::new(sc.build());
        s.cast("Test Quiet Fall").target_object(bird).pass_all();
        assert_eq!((s.who(), s.kind()), (B, ChoiceKind::ChooseReplacement));
        assert!(player_view(&s.st, A).decision.is_none());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pick(
                "choose replacement",
                |_, o| matches!(o,OptionDesc::Replacement{source,..} if (*source==field)==banish),
            );
            assert!(
                g.find(B, if banish { Exile } else { Library }, "Test Quiet Kite")
                    .is_some()
            );
            assert!(g.find(B, Graveyard, "Test Quiet Kite").is_none());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn unsupported_filters_zones_and_compound_replacements_remain_blocked() {
    for bad in [
        FIELD.replace("ValidCard$ Card |", "ValidCard$ Card.YouCtrl |"),
        FIELD.replace("ValidCard$ Card |", "ValidCard$ Card.YouOwn+Other |"),
        FIELD.replace("ValidCard$ Card |", "ValidLKI$ Card |"),
        FIELD.replace("ActiveZones$ Battlefield", "ActiveZones$ Graveyard"),
        FIELD.replace(
            "Defined$ ReplacedCard",
            "Defined$ ReplacedCard | WithCountersType$ VOID",
        ),
        FIELD.replace("Origin$ All", "Origin$ Hand"),
        FIELD.replace(
            "Origin$ All | Destination$ Exile",
            "Origin$ All | Destination$ Library | Shuffle$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1531. The exile decision reads the old object, including
// changed colors. The independent trigger looks in graveyards.
const PRISM: &str = "Name:Test Quiet Prism\nManaCost:0\nTypes:Creature Human\nPT:2/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Clear | TriggerDescription$ Text.\n\
 SVar:Clear:DB$ ChangeZoneAll | ChangeType$ Card.Black,Card.Red | Origin$ Graveyard | Destination$ Exile\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidLKI$ Card.Black,Card.Red | ReplaceWith$ Send | Description$ Text.\n\
 SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const DARK: &str = "Name:Test Quiet Crow\nManaCost:B\nTypes:Creature Bird\nPT:1/1\nOracle:";
const BRIGHT: &str = "Name:Test Quiet Drake\nManaCost:U R\nTypes:Creature Drake\nPT:2/1\nOracle:";
const DYE: &str = "Name:Test Quiet Tint\nManaCost:2\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Creature | SetColor$ Blue | Description$ Text.\nOracle:Creatures are blue.";
const WASH: &str = "Name:Test Quiet Waves\nManaCost:R\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Destroy all creatures.";
const FADE: &str = "Name:Test Quiet Fog\nManaCost:B\nTypes:Sorcery\nA:SP$ PumpAll | ValidCards$ Creature | NumAtt$ -3 | NumDef$ -3 | SpellDescription$ Text.\nOracle:All creatures get -3/-3 until end of turn.";
fn prism_scene() -> Scenario {
    let token = TOKEN.replace("Types:Creature", "Colors:red\nTypes:Creature");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                PRISM, DARK, BRIGHT, DYE, WASH, FADE, WATCH, MAKE, BIRD, BREAK, MILL, TOSS, SWEEP,
            ],
            &[("test_quiet", &token)],
        ),
        1531,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Swamp", "Mountain"]);
    sc.cards(
        A,
        Hand,
        &[
            "Test Quiet Fall",
            "Test Quiet River",
            "Test Quiet Gust",
            "Test Quiet Nest",
            "Test Quiet Storm",
        ],
    );
    sc
}

#[test]
fn cr_614_1a_filter_existing_cards_discard_mill_and_replaced_token_death() {
    let mut sc = prism_scene();
    sc.card(A, Hand, "Test Quiet Prism");
    sc.card(A, Graveyard, "Test Quiet Crow");
    sc.cards(B, Graveyard, &["Test Quiet Drake", "Test Quiet Tern"]);
    sc.card(B, Hand, "Test Quiet Crow");
    sc.card(A, Library, "Test Quiet Drake");
    sc.card(A, Battlefield, "Test Quiet Bell");
    let mut s = Script::new(sc.build());
    s.cast("Test Quiet Prism").pass_all();
    let id = s.find(A, Battlefield, "Test Quiet Prism").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("black or red permanent, spell, or card")
            && text.contains("exile it instead"),
        "{text}"
    );
    s.cast("Test Quiet Gust").target_player(B).pass_all();
    assert!(s.find(B, Exile, "Test Quiet Crow").is_some());
    assert!(s.find(A, Graveyard, "Test Quiet Gust").is_some());
    assert!(s.find(A, Graveyard, "Test Quiet Crow").is_some());
    s.pass_all();
    assert!(s.find(A, Exile, "Test Quiet Crow").is_some());
    assert!(s.find(B, Exile, "Test Quiet Drake").is_some());
    assert!(s.find(B, Graveyard, "Test Quiet Tern").is_some());
    s.cast("Test Quiet River").target_player(A).pass_all();
    assert!(s.find(A, Exile, "Test Quiet Drake").is_some());
    s.cast("Test Quiet Nest").pass_all();
    let bird = s.find(A, Battlefield, "Test Quiet Fledgling").unwrap();
    s.cast("Test Quiet Fall").target_object(bird).pass_all();
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e,Event::ZoneChange{old,to:Exile,..}if *old==bird))
    );
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Exile, "Test Quiet Fledgling").is_none());
}
#[test]
fn cr_704_4_source_removed_by_the_spell_or_only_after_it_finishes() {
    for (spell, dest) in [("Test Quiet Waves", Graveyard), ("Test Quiet Fog", Exile)] {
        let mut sc = prism_scene();
        sc.card(A, Battlefield, "Test Quiet Prism");
        sc.card(B, Battlefield, "Test Quiet Drake");
        sc.card(A, Hand, spell);
        let mut s = Script::new(sc.build());
        s.cast(spell).pay();
        let mut again = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut again] {
            g.pass_all();
            assert!(g.find(A, Graveyard, "Test Quiet Prism").is_some());
            assert!(g.find(B, Exile, "Test Quiet Drake").is_some());
            assert!(g.find(A, dest, spell).is_some(), "{spell}");
        }
        assert_eq!(s.st.state_hash(), again.st.state_hash());
    }
}
#[test]
fn cr_614_6_departing_color_effect_applies_before_the_batch() {
    for tint in [true, false] {
        let mut sc = prism_scene();
        sc.card(A, Battlefield, "Test Quiet Prism");
        sc.card(B, Battlefield, "Test Quiet Crow");
        if tint {
            sc.card(A, Battlefield, "Test Quiet Tint");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Quiet Storm").pass_all();
        let dest = if tint { Graveyard } else { Exile };
        assert!(s.find(B, dest, "Test Quiet Crow").is_some());
    }
}
#[test]
fn colored_replacement_checks_valid_lki_and_requires_plain_exile() {
    assert!(
        forge_test_blockers(PRISM).is_empty(),
        "{:?}",
        forge_test_blockers(PRISM)
    );
    for (a, b) in [
        (
            "ValidLKI$ Card.Black,Card.Red",
            "ValidLKI$ Creature.Black,Card.Red",
        ),
        (
            "ValidLKI$ Card.Black,Card.Red",
            "ValidLKI$ Card.Black,Card.Red,Card.Green",
        ),
        (
            "ValidLKI$ Card.Black,Card.Red",
            "ValidLKI$ Card.Black,Card.Red+OppOwn",
        ),
        ("ValidLKI$", "ValidCard$"),
        ("ActiveZones$ Battlefield", "ActiveZones$ Hand"),
        (
            "Defined$ ReplacedCard",
            "Defined$ ReplacedCard | WithCountersType$ VOID",
        ),
    ] {
        assert!(!forge_test_blockers(&PRISM.replace(a, b)).is_empty(), "{b}");
    }
}

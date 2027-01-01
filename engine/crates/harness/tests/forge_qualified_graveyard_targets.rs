//! D-2198. Invented scripts. See docs/rules-notes/d2198-qualified-graveyard-targets.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const GUIDE: &str = "Name:Test Clay Guide\nManaCost:4\nTypes:Legendary Creature Scout\nPT:1/3\n\
 S:Mode$ Continuous | AffectedDefined$ Self | IsPresent$ Card.Historic+YouOwn | PresentZone$ Graveyard | PresentCompare$ GE4 | AddKeyword$ Indestructible\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self,Creature.Legendary+YouCtrl+Other | Execute$ Find | TriggerDescription$ Text.\n\
 SVar:Find:DB$ ChangeZone | ValidTgts$ Creature.Legendary+cmcLTP+YouOwn | Origin$ Graveyard | Destination$ Battlefield | Tapped$ True\n\
 SVar:P:TriggeredCard$CardManaCost\nOracle:Return a target with lesser mana value.";
const MASK: &str = "Name:Test Clay Mask\nManaCost:1\nTypes:Legendary Creature Shapeshifter\nPT:1/1\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CAT: &str = "Name:Test Clay Cat\nManaCost:4\nTypes:Legendary Creature Cat\nPT:2/2\nOracle:";
const OWL: &str =
    "Name:Test Clay Owl\nManaCost:X 3\nTypes:Legendary Creature Bird\nPT:2/2\nOracle:";
const KILL: &str = "Name:Test Clay Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ATTACKER: &str = "Name:Test Clay Crane\nManaCost:2\nTypes:Creature Bird\nPT:2/4\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Repeat | TriggerDescription$ Text.\n\
 SVar:Repeat:DB$ Play | TgtZone$ Graveyard | ValidTgts$ Instant.YouCtrl+cmcLEX,Sorcery.YouCtrl+cmcLEX | ValidSA$ Spell | WithoutManaCost$ True | Optional$ True | ReplaceGraveyard$ Exile\n\
 SVar:X:Count$CardPower\nOracle:Text.";
const SONG: &str = "Name:Test Clay Song\nManaCost:2\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SUN: &str = "Name:Test Clay Sun\nManaCost:3\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Clay Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const SHRINK: &str = "Name:Test Clay Fade\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -3 | SpellDescription$ Text.\nOracle:Text.";

fn setup(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &[]),
        2198,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Hand, "Test Clay Cut");
    sc
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}

#[test]
fn only_historic_cards_count_for_the_static_condition() {
    let relic = "Name:Test Clay Urn\nManaCost:2\nTypes:Legendary Artifact\nOracle:";
    for fourth in [false, true] {
        let mut sc = setup(&[GUIDE, CAT, OWL, ATTACKER, KILL, relic]);
        let guide = sc.card(A, Battlefield, "Test Clay Guide");
        sc.cards(
            A,
            Graveyard,
            &[
                "Test Clay Cat",
                "Test Clay Owl",
                "Test Clay Urn",
                "Forest",
                "Test Clay Crane",
            ],
        );
        sc.card(B, Graveyard, "Test Clay Urn");
        if fourth {
            sc.card(A, Graveyard, "Test Clay Cat");
        }
        let s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(guide)).join(" ");
        assert!(text.contains("four or more historic cards"), "{text}");
        assert_eq!(
            engine_core::layers::chars(&s.st, guide).has(card_model::Keyword::Indestructible),
            fourth
        );
    }
}

#[test]
fn a_death_uses_the_departed_legend_and_requires_a_cheaper_legend() {
    for dead in ["Test Clay Guide", "Test Clay Cat", "Test Clay Crane"] {
        let mut sc = setup(&[GUIDE, CAT, OWL, ATTACKER, KILL]);
        let guide = sc.card(A, Battlefield, "Test Clay Guide");
        sc.cards(A, Battlefield, &["Test Clay Cat", "Test Clay Crane"]);
        let cheap = sc.card(A, Graveyard, "Test Clay Owl");
        sc.cards(A, Graveyard, &["Test Clay Cat", "Test Clay Crane"]);
        sc.card(B, Graveyard, "Test Clay Owl");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(guide)).join(" ");
        assert!(
            text.contains("legendary creature card") && text.contains("lesser mana value"),
            "{text}"
        );
        s.cast("Test Clay Cut").target(dead).pass_all();
        if dead == "Test Clay Crane" {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.st.stack.is_empty());
        } else {
            assert_eq!(s.options(), [target(cheap)]);
            s.target_object(cheap).pass_all();
            let id = s.find(A, Battlefield, "Test Clay Owl").unwrap();
            assert!(s.st.object(id).tapped);
        }
    }
}

#[test]
fn the_dead_copy_can_itself_be_the_new_cheaper_legendary_card() {
    let mut sc = setup(&[GUIDE, MASK, CAT, KILL]);
    sc.cards(A, Battlefield, &["Test Clay Guide", "Test Clay Mask"]);
    let cat = sc.card(B, Battlefield, "Test Clay Cat");
    let mut s = Script::new(sc.build());
    let mask = s.find(A, Battlefield, "Test Clay Mask").unwrap();
    s.activate("Test Clay Mask")
        .target_object(cat)
        .pay()
        .pass_all()
        .cast("Test Clay Cut")
        .target_object(mask)
        .pass_all();
    let id = s.find(A, Graveyard, "Test Clay Mask").unwrap();
    assert_ne!(mask, id);
    assert_eq!(s.options(), [target(id)]);
    s.target_object(id).pass_all();
    let new = s.find(A, Battlefield, "Test Clay Mask").unwrap();
    assert!(s.st.object(new).tapped);
}

fn attack() -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = setup(&[ATTACKER, SONG, SUN, STOP, SHRINK, KILL]);
    sc.turn(A, Step::BeginningOfCombat);
    let bird = sc.card(A, Battlefield, "Test Clay Crane");
    let song = sc.card(A, Graveyard, "Test Clay Song");
    let stop = sc.card(A, Graveyard, "Test Clay Stop");
    sc.cards(A, Graveyard, &["Test Clay Sun", "Test Clay Crane"]);
    sc.card(B, Graveyard, "Test Clay Song");
    sc.card(A, Hand, "Test Clay Fade");
    sc.card(B, Hand, "Test Clay Stop");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(bird)).join(" ");
    assert!(
        text.contains("power")
            && text.contains("instant or sorcery")
            && text.contains("exile it instead"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options(), [target(song), target(stop)]);
    (s, bird, song, stop)
}

#[test]
fn after_an_attack_changing_or_losing_the_power_source_rechecks_both_card_types() {
    for kill in [false, true] {
        for zero in [false, true] {
            let (mut s, bird, song, stop) = attack();
            let id = if zero { stop } else { song };
            s.target_object(id)
                .cast("Test Clay Fade")
                .target_object(bird)
                .pass_all();
            if kill {
                s.cast("Test Clay Cut").target_object(bird).pass_all();
            }
            s.pass_all();
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.st.stack.is_empty());
            assert!(s.st.still_there(id));
        }
    }
}

#[test]
fn an_optional_cast_uses_last_known_power_and_exiles_only_that_spell() {
    for action in ["decline", "counter", "resolve"] {
        let (mut s, bird, song, stop) = attack();
        s.target_object(song)
            .cast("Test Clay Cut")
            .target_object(bird)
            .pass_all()
            .pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            if action == "decline" {
                g.respond(Response::Pick(vec![]));
                assert!(g.st.still_there(song));
            } else {
                g.pick("cast the sorcery", |_, o| {
                    *o == OptionDesc::Card { card: song }
                });
                if action == "counter" {
                    g.pass().cast("Test Clay Stop").target("Test Clay Song");
                }
                g.pass_all();
                assert!(g.find(A, Exile, "Test Clay Song").is_some());
            }
            assert!(g.st.still_there(stop));
            assert_eq!(
                g.st.player(A).life,
                if action == "resolve" { 42 } else { 40 }
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn the_mana_limit_and_its_source_must_apply_to_every_alternative() {
    for bad in [
        GUIDE.replace("TriggeredCard$CardManaCost", "Count$CardPower"),
        GUIDE.replace("Legendary+cmcLT", "Legendary+Flying+cmcLT"),
        ATTACKER.replace("CardPower", "CardToughness"),
        ATTACKER.replace("Sorcery.YouCtrl+cmcLEX", "Sorcery.YouCtrl"),
        ATTACKER.replace("Instant.YouCtrl+cmcLEX", "Instant.OppCtrl+cmcLEX"),
        ATTACKER.replace("Sorcery.YouCtrl+cmcLEX", "Sorcery.YouCtrl+cmcLTY"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2706. An unrestricted target has no cap from the attacker's power.
const MAGE: &str = "Test Clay Mage";
const OPEN: &str = "Name:Test Clay Mage\nManaCost:5\nTypes:Creature Wizard\nPT:1/3\n\
 S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ X | EffectZone$ All | Description$ Text.\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Replay | TriggerDescription$ Text.\n\
 SVar:Replay:DB$ Play | TgtZone$ Graveyard | ValidTgts$ Instant.YouOwn,Sorcery.YouOwn | ValidSA$ Spell | WithoutManaCost$ True | Optional$ True | ReplaceGraveyard$ Exile\n\
 SVar:X:Count$ValidGraveyard Instant.YouOwn,Sorcery.YouOwn\nOracle:Text.";
const VARIABLE: &str = "Name:Test Clay Hymn\nManaCost:X 4\nTypes:Sorcery\n\
 A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const TAXED: &str = "Name:Test Clay Truce\nManaCost:4\nTypes:Instant\n\
 A:SP$ GainLife | Cost$ 4 PayLife<3> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn the_discount_counts_only_own_instants_and_sorceries_and_preserves_mana_value() {
    for lands in [2, 3] {
        let mut sc = setup(&[OPEN, SONG, SUN, CAT, KILL]);
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Hand, MAGE);
        sc.cards(
            A,
            Graveyard,
            &["Test Clay Song", "Test Clay Sun", "Test Clay Cat", "Island"],
        );
        sc.card(B, Graveyard, "Test Clay Song");
        sc.cards(A, Battlefield, &vec!["Forest"; lands]);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(MAGE), lands == 3);
        if lands == 3 {
            s.cast(MAGE).pay();
            let spell = s.st.stack.last().unwrap();
            assert_eq!(engine_core::layers::chars(&s.st, spell.id).mana_value(), 5);
        }
    }
}

#[test]
fn attack_can_cast_above_power_and_exiles_only_the_recast_spell() {
    for action in ["resolve", "counter", "decline", "tax", "variable"] {
        let mut sc = setup(&[OPEN, SONG, SUN, CAT, SHRINK, STOP, KILL, VARIABLE, TAXED]);
        sc.turn(A, Step::BeginningOfCombat);
        sc.card(A, Battlefield, MAGE);
        sc.card(A, Hand, "Test Clay Fade");
        sc.card(B, Hand, "Test Clay Stop");
        sc.card(A, Graveyard, "Test Clay Cat");
        sc.card(B, Graveyard, "Test Clay Song");
        let song = sc.card(A, Graveyard, "Test Clay Song");
        let sun = sc.card(A, Graveyard, "Test Clay Sun");
        let variable = sc.card(A, Graveyard, "Test Clay Hymn");
        let tax = sc.card(A, Graveyard, "Test Clay Truce");
        let mut s = Script::new(sc.build());
        s.pass_all().pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        });
        assert_eq!(s.options().len(), 4);
        for id in [song, sun, variable, tax] {
            assert!(s.options().contains(&target(id)));
        }
        let card = match action {
            "variable" => variable,
            "tax" => tax,
            _ => song,
        };
        let name = s.name(card);
        s.target_object(card)
            .cast("Test Clay Fade")
            .target(MAGE)
            .pay()
            .pass_all()
            .pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        if action == "decline" {
            s.respond(Response::Pick(vec![]));
            assert!(s.st.still_there(card));
            continue;
        }
        s.pick("free cast", |_, o| *o == OptionDesc::Card { card })
            .pay();
        assert_eq!(s.st.stack.last().unwrap().x, 0);
        if action == "counter" {
            s.pass().cast("Test Clay Stop").target(&name).pay();
        }
        s.pass_all();
        assert!(s.find(A, Exile, &name).is_some());
        assert!(s.find(A, Graveyard, "Test Clay Fade").is_some());
        assert!(s.st.still_there(sun));
        let life = match action {
            "resolve" => 42,
            "tax" => 38,
            _ => 40,
        };
        assert_eq!(s.st.player(A).life, life);
    }
}

#[test]
fn own_graveyard_cast_rejects_broader_targets_or_changed_replacements() {
    for card in [
        OPEN.replace(
            "Instant.YouOwn,Sorcery.YouOwn |",
            "Instant.OppOwn,Sorcery.OppOwn |",
        ),
        OPEN.replace("Instant.YouOwn,Sorcery.YouOwn |", "Creature.YouOwn |"),
        OPEN.replace("ReplaceGraveyard$ Exile", "ReplaceGraveyard$ Hand"),
        OPEN.replace("TgtZone$ Graveyard", "TgtZone$ Library"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

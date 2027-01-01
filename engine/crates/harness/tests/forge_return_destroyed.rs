//! D-1384. See docs/rules-notes/d1384-return-destroyed.md.
use card_model::{Color, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CHOOSE: &str = "Test Reed Tide";
const BRING: &str = "Test Reed Summons";
const MASS: &str = "Name:Test Reed Tide\nManaCost:0\nTypes:Sorcery\n\
A:SP$ DestroyAll | ValidCards$ Creature | RememberDestroyed$ True | SubAbility$ Pick | SpellDescription$ Text.\n\
SVar:Pick:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature.!token+IsRemembered | ChangeNum$ 1 | Hidden$ True | GainControl$ True | StaticEffect$ Shade | SubAbility$ Clear\n\
SVar:Shade:Mode$ Continuous | Affected$ Card.IsRemembered | AddType$ Spirit | AddColor$ Green\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Out\n\
SVar:Out:DB$ ChangeZone | Origin$ Stack | Destination$ Exile\nOracle:Put the chosen creature onto the battlefield under your control as a green Spirit.";
const SINGLE: &str = "Name:Test Reed Summons\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Creature | RememberDestroyed$ True | SubAbility$ Lift | SpellDescription$ Text.\n\
SVar:Lift:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Defined$ Remembered | ConditionDefined$ Remembered | ConditionPresent$ Card.Creature | GainControl$ True | AtEOT$ YourSacrifice | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Put the destroyed creature onto the battlefield under your control for the turn.";
const TAR: &str = "Name:Test Reed Tar\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Ash | Description$ Text.\n\
SVar:Ash:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const WATCH: &str = "Name:Test Reed Lookout\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Moved | ValidCard$ Creature.Spirit | Destination$ Battlefield | ReplaceWith$ Slow | ReplacementResult$ Updated | ActiveZones$ Battlefield | Description$ Text.\n\
SVar:Slow:DB$ Tap | ETB$ True | Defined$ ReplacedCard\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Spirit | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
SVar:Heal:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const FISH: &str = "Name:Test Reed Fish\nManaCost:U\nTypes:Creature Fish\nPT:1/2\nOracle:";
const BEAR: &str = "Name:Test Reed Bear\nManaCost:R\nTypes:Creature Bear\nPT:2/2\nOracle:";
const STONE: &str = "Name:Test Reed Stone\nManaCost:1\nTypes:Creature Spirit\nPT:1/1\nK:Indestructible\nOracle:Indestructible";
const MOTH: &str = "Name:Test Reed Ring\nManaCost:2\nTypes:Artifact\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\n\
Name:Test Reed Moth\nManaCost:no cost\nTypes:Creature Insect\nPT:1/2\nOracle:Text.";
const REGEN: &str = "Name:Test Reed Bark\nManaCost:0\nTypes:Instant\nA:SP$ Regenerate | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Reed Lure\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FIRST: &str = "Name:Test Reed Key\nManaCost:2\nTypes:Creature Elf\nPT:2/2\n\
A:AB$ Meld | Primary$ Test Reed Key | Secondary$ Test Reed Lock | Name$ Test Reed Gate | Cost$ 0 | ConditionPresent$ Card.Self+YouCtrl+YouOwn | ConditionCheckSVar$ Count | SpellDescription$ Text.\n\
SVar:Count:Count$Valid Creature.YouCtrl+YouOwn+namedTest Reed Lock\nMeldPair:Test Reed Lock\nAlternateMode:Meld\nOracle:Text.\n\nALTERNATE\n\n\
Name:Test Reed Gate\nManaCost:no cost\nTypes:Creature Elf\nPT:5/5\nOracle:Text.";
const SECOND: &str = "Name:Test Reed Lock\nManaCost:1\nTypes:Creature Elf\nPT:1/2\nMeldPair:Test Reed Key\nAlternateMode:Meld\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                MASS, SINGLE, TAR, WATCH, FISH, BEAR, STONE, MOTH, REGEN, TAKE, FIRST, SECOND,
            ],
            &[],
        ),
        1384,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Hand, &[CHOOSE, BRING, "Test Reed Bark"]);
    sc
}
#[test]
fn choose_one_new_card_and_apply_extra_color_and_type_during_entry() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Reed Lookout");
    let old = sc.card(A, Graveyard, "Test Reed Bear");
    sc.card(A, Battlefield, "Test Reed Bear");
    let original = sc.commander(B, Battlefield, "Test Reed Fish");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, CHOOSE).unwrap())).join(" ");
    assert!(
        text.contains("put into a graveyard this way")
            && text.contains("Spirit")
            && text.contains("green"),
        "{text}"
    );
    s.cast(CHOOSE).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options().len(), 2);
    assert!(!s.options().contains(&OptionDesc::Card { card: old }));
    let fish = s.find(B, Graveyard, "Test Reed Fish").unwrap();
    assert_ne!(fish, original);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("fish", |_, o| *o == OptionDesc::Card { card: fish });
        let id = g.find(B, Battlefield, "Test Reed Fish").unwrap();
        let c = chars(&g.st, id);
        assert_eq!(c.controller, A);
        assert!(c.has_subtype("Fish") && c.has_subtype("Spirit"));
        assert!(c.colors.contains(&Color::Green) && c.colors.contains(&Color::Blue));
        assert!(g.st.object(id).tapped);
        assert!(g.find(A, Exile, CHOOSE).is_some());
        g.pass_all();
        assert_eq!(g.st.player(A).life, 42);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn no_entry_still_exiles_the_sweeper() {
    for exile in [false, true] {
        let mut sc = scene();
        let id = sc.card(B, Battlefield, "Test Reed Fish");
        let stone = sc.card(A, Battlefield, "Test Reed Stone");
        if exile {
            sc.card(A, Battlefield, "Test Reed Tar");
        }
        let mut s = Script::new(sc.build());
        if !exile {
            s.cast("Test Reed Bark").target_object(id).pay().pass_all();
        }
        s.cast(CHOOSE).pay().pass_all();
        assert!(s.find(A, Exile, CHOOSE).is_some());
        assert_eq!(s.st.object(stone).zone, Battlefield);
        if exile {
            assert!(s.find(B, Exile, "Test Reed Fish").is_some());
        } else {
            assert!(s.st.object(id).tapped);
        }
    }
}
#[test]
fn a_token_or_a_noncreature_front_never_returns() {
    for token in [true, false] {
        let mut sc = scene();
        let id = sc.card(
            B,
            Battlefield,
            if token {
                "Test Reed Fish"
            } else {
                "Test Reed Ring"
            },
        );
        let o = sc.st.objects.get_mut(&id).unwrap();
        if token {
            o.is_token = true;
        } else {
            o.face = 1;
        }
        let mut s = Script::new(sc.build());
        s.cast(BRING).target_object(id).pay().pass_all();
        assert!(s.st.zones.battlefield.is_empty());
        assert!(s.st.delayed.is_empty());
        if !token {
            assert!(s.find(B, Graveyard, "Test Reed Ring").is_some());
        }
    }
}
#[test]
fn sacrifice_at_our_end_step_requires_continued_control_at_resolution() {
    for stolen in [false, true] {
        let mut sc = scene();
        let id = sc.card(B, Battlefield, "Test Reed Fish");
        sc.card(B, Hand, "Test Reed Lure");
        let mut s = Script::new(sc.build());
        s.cast(BRING).target_object(id).pay().pass_all();
        let new = s.find(B, Battlefield, "Test Reed Fish").unwrap();
        assert_eq!(chars(&s.st, new).controller, A);
        assert_eq!(s.st.delayed.len(), 1);
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        assert_eq!(s.st.stack.len(), 1);
        if stolen {
            s.pass()
                .cast("Test Reed Lure")
                .target_object(new)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.find(B, Graveyard, "Test Reed Fish").is_some(), !stolen);
        if stolen {
            assert_eq!(chars(&s.st, new).controller, B);
        }
    }
}
#[test]
fn one_melded_target_returns_both_creature_fronts_with_one_delayed_trigger() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Test Reed Key", "Test Reed Lock"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Reed Key").pay().pass_all();
    let gate = s.find(A, Battlefield, "Test Reed Gate").unwrap();
    s.cast(BRING).target_object(gate).pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::OrderMeld { .. }));
    s.respond(Response::Order(vec![1, 0]));
    assert!(s.find(A, Battlefield, "Test Reed Key").is_some());
    assert!(s.find(A, Battlefield, "Test Reed Lock").is_some());
    assert_eq!(s.st.delayed.len(), 1);
    s.pass_all().pass_all();
    assert!(s.st.zones.battlefield.is_empty());
}
#[test]
fn one_melded_permanent_yields_a_public_choice_between_two_fronts() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Test Reed Key", "Test Reed Lock"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Reed Key").pay().pass_all();
    s.cast(CHOOSE).pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::OrderMeld { .. }));
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 2);
    s.pick(
        "key",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Reed Key"),
    );
    assert!(s.find(A, Battlefield, "Test Reed Key").is_some());
    assert!(s.find(A, Graveyard, "Test Reed Lock").is_some());
}
#[test]
fn destruction_without_death_does_not_create_a_delayed_sacrifice() {
    for exile in [false, true] {
        let mut sc = scene();
        if exile {
            sc.card(A, Battlefield, "Test Reed Tar");
        }
        let id = sc.card(
            B,
            Battlefield,
            if exile {
                "Test Reed Fish"
            } else {
                "Test Reed Stone"
            },
        );
        let mut s = Script::new(sc.build());
        s.cast(BRING).target_object(id).pay().pass_all();
        assert!(s.st.delayed.is_empty());
        if exile {
            assert!(s.find(B, Exile, "Test Reed Fish").is_some());
        } else {
            assert_eq!(chars(&s.st, id).controller, B);
        }
    }
}
#[test]
fn reject_incompatible_filters_and_missing_links() {
    for bad in [
        SINGLE.replace("RememberDestroyed$ True", "RememberDestroyed$ False"),
        SINGLE.replace("YourSacrifice", "Sacrifice"),
        SINGLE.replace("ConditionPresent$ Card.Creature", "ConditionPresent$ Card"),
        MASS.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        MASS.replace("!token+IsRemembered", "!token"),
        MASS.replace("Destination$ Exile", "Destination$ Hand"),
    ] {
        let text = bad.replace("AddType$ Spirit | ", "");
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}

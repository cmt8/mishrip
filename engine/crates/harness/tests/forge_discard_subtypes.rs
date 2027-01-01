//! D-1751. See docs/rules-notes/d1751-discard-subtypes.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH:&str="Name:Test Acorn Gatherer
ManaCost:2
Types:Creature Squirrel
PT:2/2
T:Mode$ Discarded | ValidCard$ Fox.YouCtrl,Vehicle.YouCtrl,Bear.YouCtrl | TriggerZones$ Battlefield | Execute$ Gift | TriggerDescription$ Text.
SVar:Gift:DB$ Token | TokenScript$ test_copper | TokenOwner$ You | TokenTapped$ True
Oracle:Text.";
const TOKEN: &str = "Name:Test Copper\nManaCost:no cost\nTypes:Artifact Treasure\nOracle:";
const FOX: &str = "Name:Test Ice Fox\nManaCost:1\nTypes:Creature Fox Bear\nPT:2/1\nOracle:";
const MASK: &str = "Name:Test Glass Mask\nManaCost:1\nTypes:Creature Shapeshifter\nPT:1/2\nK:Changeling\nOracle:Changeling";
const SHIP: &str = "Name:Test Raft\nManaCost:2\nTypes:Artifact Vehicle\nOracle:";
const DROP: &str = "Name:Test Autumn
ManaCost:0
Types:Instant
A:SP$ Discard | Defined$ Player | Mode$ Random | NumCards$ 4 | SpellDescription$ Text.
Oracle:Each player discards four cards at random.";
const SAVE:&str="Name:Test Dry Store
ManaCost:1
Types:Artifact
R:Event$ Moved | ValidCard$ Card.YouCtrl | EffectOnly$ True | ActiveZones$ Battlefield | Discard$ True | ReplaceWith$ Store | Optional$ True | Description$ Text.
SVar:Store:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Library | NoShuffle$ True | Hidden$ True
Oracle:Text.";
const SKY:&str="Name:Test Winds
ManaCost:2
Types:Enchantment
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Send | Description$ Text.
SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard
Oracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[WATCH, FOX, MASK, SHIP, DROP, SAVE, SKY],
            &[("test_copper", TOKEN)],
        ),
        1751,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 6);
    }
    sc.card(A, Battlefield, "Test Acorn Gatherer");
    sc.card(A, Hand, "Test Autumn");
    sc
}
#[test]
fn once_per_card_even_with_multiple_subtypes_changeling_and_public_redirects() {
    for exile in [true, false] {
        let mut sc = scene();
        sc.cards(
            A,
            Hand,
            &["Test Ice Fox", "Test Glass Mask", "Test Raft", "Island"],
        );
        sc.card(B, Hand, "Test Ice Fox");
        if exile {
            sc.card(B, Battlefield, "Test Winds");
        }
        let mut s = Script::new(sc.build());
        let id = s.find(A, Battlefield, "Test Acorn Gatherer").unwrap();
        let words = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("you discard") && words.contains("Fox, Vehicle or Bear card"),
            "{words}"
        );
        s.cast("Test Autumn").pass_all().keep_graveyard_order();
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        assert_eq!(s.options().len(), 3);
        assert!(
            s.find(A, if exile { Exile } else { Graveyard }, "Test Ice Fox")
                .is_some()
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Order(vec![2, 0, 1]))
                .pass_all()
                .pass_all()
                .pass_all();
            let tokens: Vec<_> =
                g.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| g.name(id) == "Test Copper")
                    .collect();
            assert_eq!(tokens.len(), 3);
            assert!(tokens.iter().all(|&&id| g.st.object(id).tapped));
        }
    }
}
#[test]
fn hidden_discard_has_no_subtypes_for_the_trigger() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Dry Store");
    let card = sc.card(A, Hand, "Test Ice Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Autumn").pass_all();
    assert_eq!(s.kind(), ChoiceKind::DiscardOnTop);
    s.pick("hide", |_, o| *o == OptionDesc::Card { card });
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Library, "Test Ice Fox").is_some());
}
#[test]
fn require_known_subtypes_and_one_player() {
    for bad in [
        "Fox.YouCtrl,Bear.OppCtrl",
        "Fox.YouCtrl,Unsupported.YouCtrl",
        "Fox.YouCtrl,Bear",
        "Fox.YouCtrl,Creature.YouCtrl",
    ] {
        assert!(
            !forge_test_blockers(&WATCH.replace("Fox.YouCtrl,Vehicle.YouCtrl,Bear.YouCtrl", bad))
                .is_empty()
        );
    }
}

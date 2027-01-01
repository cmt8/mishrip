//! D-1238. See docs/rules-notes/d1238-each-milled-entry.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response,
    testing::Scenario,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = r#"Name:Test Sea Guide
ManaCost:0
Types:Legendary Creature Fish
PT:1/1
K:Companion:Card.cmcM20:Text.
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Turn | TriggerDescription$ Text.
SVar:Turn:DB$ Mill | Defined$ Player | NumCards$ 3 | RememberMilled$ True | SubAbility$ Rise
SVar:Rise:DB$ ChangeZone | Hidden$ True | Origin$ Graveyard,Exile | Destination$ Battlefield | ChangeNum$ 1 | ChangeType$ Card.Creature+IsRemembered+cmcM20 | GainControl$ True | Mandatory$ True | SubAbility$ Forget
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
Oracle:Companion — Text. When this enters, put a creature with even mana value onto the battlefield under your control."#;
const TEMP: &str = "Name:Test Sea Reef\nManaCost:2\nTypes:Artifact\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Lose | Description$ Text.\nSVar:Lose:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Exile | Hidden$ True\nOracle:Text.";
const SEAL: &str = "Name:Test Sea Seal\nManaCost:1\nTypes:Artifact\nR:Event$ Moved | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | ActiveZones$ Battlefield | Layer$ CantHappen | Prevent$ True | Description$ Text.\nOracle:Text.";
const ZERO: &str = "Test Sea Minnow";
const TWO: &str = "Test Sea Flounder";
const ONE: &str = "Test Sea Sprat";
const SOURCE: &str = "Test Sea Guide";
fn scene() -> Scenario {
    let fish =
        |name, cost| format!("Name:{name}\nManaCost:{cost}\nTypes:Creature Fish\nPT:1/1\nOracle:");
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                WATCH,
                TEMP,
                SEAL,
                &fish(ZERO, "X"),
                &fish(ONE, "1"),
                &fish(TWO, "2"),
            ],
            &[],
        ),
        1238,
    );
    sc.card(A, Hand, SOURCE);
    sc.card(C, Graveyard, ZERO);
    sc.card(C, Exile, TWO);
    sc.cards(C, Library, &[TWO, ONE, "Forest", ONE]);
    sc
}
fn cast(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, SOURCE).unwrap())).join(" ");
    assert!(
        text.contains("even mana value")
            && text.contains("under your control")
            && text.contains("each player mills"),
        "{text}"
    );
    s.cast(SOURCE).pay().pass_all().pass_all();
    while s.kind() == ChoiceKind::OrderGraveyard {
        s.respond(Response::Order((0..s.options().len()).rev().collect()));
    }
    s
}
#[test]
fn choose_among_all_players_milled_cards_and_take_an_opponents_zero() {
    for exile in [false, true] {
        let mut sc = scene();
        if exile {
            sc.card(A, Battlefield, "Test Sea Reef");
        }
        sc.cards(A, Library, &[ONE, TWO, "Forest"]);
        sc.card(B, Library, ZERO);
        let mut s = cast(sc);
        assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChooseCards));
        assert_eq!(s.options().len(), 2);
        for o in s.options() {
            let OptionDesc::Card { card } = o else {
                panic!("{o:?}")
            };
            let card = s.st.object(*card);
            match card.owner {
                A => assert_eq!((s.name(card.id), card.zone), (TWO.to_owned(), Graveyard)),
                B => assert_eq!(
                    (s.name(card.id), card.zone),
                    (ZERO.to_owned(), if exile { Exile } else { Graveyard })
                ),
                _ => panic!("neither old cards nor cards outside this mill qualify"),
            }
        }
        let before = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
        assert_eq!(before, s.st.state_hash());
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut loaded] {
            game.pick(
                "fish",
                |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==ZERO),
            );
            let id = game.find(B, Battlefield, ZERO).unwrap();
            assert_eq!(game.st.object(id).controller, A);
            assert!(game.find(C, Library, TWO).is_some());
            assert!(game.find(C, Graveyard, ZERO).is_some());
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn an_entry_prohibition_excludes_only_the_ordinary_graveyard_cards() {
    for exile in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Sea Seal");
        if exile {
            sc.card(A, Battlefield, "Test Sea Reef");
        }
        sc.card(A, Library, TWO);
        sc.card(B, Library, ZERO);
        let s = cast(sc);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.find(B, Battlefield, ZERO).is_some(), exile);
        assert!(s.find(A, Graveyard, TWO).is_some());
    }
}
#[test]
fn unrelated_mills_missing_control_or_unknown_parity_do_not_compile() {
    for bad in [
        WATCH.replace(" | GainControl$ True", ""),
        WATCH.replace("GainControl$ True", "GainControl$ False"),
        WATCH.replace("Defined$ Player", "Defined$ Opponent"),
        WATCH.replace("+IsRemembered", ""),
        WATCH.replace("+cmcM20", "+cmcM21"),
        WATCH.replace("Mandatory$ True", "Optional$ True"),
        WATCH.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        WATCH.replace("Card.cmcM20", "Card.cmcM21"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

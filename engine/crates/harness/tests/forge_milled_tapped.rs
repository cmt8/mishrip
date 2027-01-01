//! D-1753. See docs/rules-notes/d1753-milled-tapped.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Moss Elk";
const ELK:&str="Name:Test Moss Elk
ManaCost:1 G
Types:Creature Elk
PT:3/4
S:Mode$ Continuous | AddPower$ Size | AddToughness$ Size | AffectedDefined$ Self | Description$ Text.
SVar:Size:PlayerCountHasLost$Amount/Times.4
T:Mode$ DamageDone | ValidSource$ Card.Self | CombatDamage$ True | ValidTarget$ Player | Execute$ Rake | TriggerDescription$ Text.
SVar:Rake:DB$ Mill | Defined$ You | Optional$ True | NumCards$ Wounds | RememberMilled$ True | SubAbility$ Sow
SVar:Wounds:TriggerCount$DamageAmount
SVar:Sow:DB$ ChangeZone | ChangeType$ Land.IsRemembered | Hidden$ True | AnyNumber$ True | ChangeNum$ Total | Destination$ Battlefield | Origin$ Graveyard,Exile | Tapped$ True | SubAbility$ Clear
SVar:Total:Count$RememberedSize
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:This creature gets +4/+4 for each player who has lost the game.\\nWhenever this creature deals combat damage to a player, you may mill that many cards. Put any number of lands milled this way onto the battlefield tapped.";
const SKY:&str="Name:Test Moss Sky
ManaCost:2
Types:Enchantment
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Away | Description$ Text.
SVar:Away:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Exile | Hidden$ True
Oracle:Text.";
const LOSE: &str = "Name:Test Moss Trap\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
fn scene(elk: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[elk, SKY, LOSE], &[]),
        1753,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [B, C, D] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(A, Graveyard, "Plains");
    sc.card(A, Exile, "Swamp");
    sc
}
fn hit(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let attacker = s.find(A, Battlefield, NAME).unwrap();
    for _ in 0..40 {
        match s.kind() {
            ChoiceKind::Priority if !s.st.stack.is_empty() => return s,
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker,
                    defender: B,
                }
            }),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            k => panic!("{k:?}"),
        };
    }
    panic!("no damage trigger")
}
fn accept(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("mill", |_, o| *o == OptionDesc::Accept);
    while s.kind() == ChoiceKind::OrderGraveyard {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
}
#[test]
fn eliminations_modify_stats_but_not_the_previous_damage_total() {
    let mut sc = scene(ELK);
    sc.library(A, "Forest", 4);
    sc.life(B, 2);
    sc.life(C, 4);
    sc.card(A, Hand, "Test Moss Trap");
    let mut s = hit(sc);
    let elk = s.find(A, Battlefield, NAME).unwrap();
    let words = rules_text(s.st.card_def(elk)).join(" ");
    assert!(
        words.contains("players who have lost the game") && words.contains("battlefield tapped"),
        "{words}"
    );
    assert!(!s.st.in_game(B));
    let stats = chars(&s.st, elk);
    assert_eq!((stats.power, stats.toughness), (Some(7), Some(8)));
    s.cast("Test Moss Trap").target_player(C).pass_all();
    assert!(!s.st.in_game(C));
    let stats = chars(&s.st, elk);
    assert_eq!((stats.power, stats.toughness), (Some(11), Some(12)));
    s.pass_all();
    accept(&mut s);
    assert_eq!(s.options().len(), 3);
    assert_eq!(s.st.zones.list(Library, A).len(), 1);
}
#[test]
fn take_any_number_from_this_mill_even_after_a_public_replacement() {
    for exile in [true, false] {
        for n in 0..=2 {
            let mut sc = scene(ELK);
            sc.cards(A, Library, &["Forest", "Test Moss Trap", "Island"]);
            if exile {
                sc.card(C, Battlefield, "Test Moss Sky");
            }
            let mut s = hit(sc);
            assert_eq!(
                chars(&s.st, s.find(A, Battlefield, NAME).unwrap()).power,
                Some(3)
            );
            s.pass_all();
            accept(&mut s);
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
            for name in ["Forest", "Island"] {
                let id = s
                    .find(A, if exile { Exile } else { Graveyard }, name)
                    .unwrap();
                assert!(s.has(|_, o| *o == OptionDesc::Card { card: id }));
            }
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.respond(Response::Pick((0..n).collect()));
                let lands: Vec<_> =
                    g.st.zones
                        .battlefield
                        .iter()
                        .copied()
                        .filter(|&id| matches!(g.name(id).as_str(), "Forest" | "Island"))
                        .collect();
                assert_eq!(lands.len(), n);
                assert!(lands.iter().all(|&id| g.st.object(id).tapped));
                assert!(
                    g.find(A, Graveyard, "Plains").is_some() && g.find(A, Exile, "Swamp").is_some()
                );
                assert_eq!(g.count(|e| matches!(e, Event::LandPlayed { .. })), 0);
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}
#[test]
fn declined_or_impossible_mill_does_not_offer_existing_cards() {
    for size in [2, 3] {
        let mut sc = scene(ELK);
        sc.library(A, "Forest", size);
        let mut s = hit(sc);
        s.pass_all();
        if size == 3 {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.zones.list(Library, A).len(), size);
    }
}
#[test]
fn reject_graveyard_caps_and_inconsistent_fields() {
    for bad in [
        ELK.replace(
            "Count$RememberedSize",
            "Count$ValidGraveyard Land.YouOwn+IsRemembered",
        ),
        ELK.replace("AnyNumber$ True", "AnyNumber$ False"),
        ELK.replace("Land.IsRemembered", "Land"),
        ELK.replace("Tapped$ True", "Tapped$ False"),
        ELK.replace("PlayerCountHasLost", "PlayerCountHasWon"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn no_byte_sized_limit_on_any_number() {
    let mut sc = scene(&ELK.replace("PT:3/4", "PT:256/4"));
    sc.life(B, 400);
    sc.library(A, "Island", 256);
    let mut s = hit(sc);
    s.pass_all();
    accept(&mut s);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 256 });
    s.respond(Response::Pick(vec![]));
    assert!(s.st.stack.is_empty());
}

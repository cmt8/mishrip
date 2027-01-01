//! D-926. CR 101.4, 205.2, 608.2h and 701.9.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Scrap Reader";
const READER: &str = "Name:Test Scrap Reader\nManaCost:0\nTypes:Creature Wizard\nPT:2/4\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Discard | TriggerDescription$ Text.\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Discard | TriggerZones$ Battlefield | Secondary$ True | TriggerDescription$ Text.\n\
 SVar:Discard:DB$ Discard | Defined$ Player | NumCards$ 1 | Mode$ TgtChoose | RememberDiscarded$ True | SubAbility$ Cards\n\
 SVar:Cards:DB$ Draw | NumCards$ N | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
 A:AB$ Sacrifice | Cost$ 1 | SacValid$ Permanent | Defined$ Player.Opponent | SorcerySpeed$ True | SubAbility$ Change | SpellDescription$ Text.\n\
 SVar:Change:DB$ SetState | Defined$ Self | Mode$ Transform\n\
 SVar:N:Remembered$CardTypes\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\n\
 Name:Test Scrap Breaker\nManaCost:no cost\nColors:red\nTypes:Creature Giant\nPT:4/5\n\
 T:Mode$ LifeLost | ValidPlayer$ Opponent | PlayerTurn$ True | TriggerZones$ Battlefield | Execute$ Draw | TriggerDescription$ Text.\n\
 SVar:Draw:DB$ Draw | NumCards$ N\nSVar:N:TriggerCount$LifeAmount\nOracle:Text.";
const FOX: &str =
    "Name:Test Tin Fox\nManaCost:0\nTypes:Legendary Artifact Creature Fox\nPT:2/2\nOracle:Text.";
const BEAR: &str =
    "Name:Test Grove Bear\nManaCost:0\nTypes:Enchantment Creature Bear\nPT:2/2\nOracle:Text.";
const LOSS: &str = "Name:Test Scrap Toll\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const RULE: &str = "Name:Test Scrap Sky\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Send | Description$ Text.\n\
 SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:If a card or token would be put into a graveyard from anywhere, exile it instead.";
const MAKE: &str = "Name:Test Scrap Wind\nManaCost:X\nTypes:Instant\n\
 A:SP$ Draw | NumCards$ X | SubAbility$ Drop | SpellDescription$ Text.\n\
 SVar:Drop:DB$ Discard | Defined$ You | Mode$ TgtChoose | NumCards$ X | RememberDiscarded$ True | SubAbility$ Token\n\
 SVar:Token:DB$ Token | TokenScript$ test_scrap_fox | TokenAmount$ Y | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:X:Count$xPaid\nSVar:Y:Remembered$CardTypes\nOracle:Text.";
const TOKEN: &str =
    "Name:Test Scrap Fox\nManaCost:no cost\nColors:blue\nTypes:Creature Fox\nPT:1/1\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[READER, FOX, BEAR, LOSS, RULE, MAKE],
            &[("test_scrap_fox", TOKEN)],
        ),
        926,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn draws(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Drew { player: A, .. }))
}
fn choose(s: &mut Script) {
    while s.kind() == ChoiceKind::Discard {
        s.respond(Response::Pick(vec![0]));
    }
}
#[test]
fn private_apnap_choices_count_each_type_once_across_all_discards() {
    let mut sc = scene();
    sc.cards(A, Hand, &[NAME, "Test Tin Fox", "Forest"]);
    sc.cards(B, Hand, &["Test Grove Bear", "Test Tin Fox"]);
    sc.cards(C, Hand, &["Forest", "Test Tin Fox"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("for each card type among cards discarded this way"),
        "{text}"
    );
    s.cast(NAME).pass_all().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, A));
    s.respond(Response::Pick(vec![0]));
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, B));
    assert!(player_view(&s.st, C).decision.is_none());
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        choose(g);
        assert_eq!(draws(g), 4);
        assert_eq!(g.st.zones.hands[A.index()].len(), 5);
        assert!(g.find(A, Graveyard, "Test Tin Fox").is_some());
        assert!(g.find(B, Graveyard, "Test Grove Bear").is_some());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn empty_hands_and_a_duplicate_card_under_an_exile_replacement() {
    for present in [false, true] {
        let mut sc = scene();
        sc.card(A, Hand, NAME);
        sc.card(A, Battlefield, "Test Scrap Sky");
        if present {
            for p in [B, C] {
                sc.card(p, Hand, "Test Tin Fox");
            }
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().pass_all();
        choose(&mut s);
        assert_eq!(draws(&s), if present { 2 } else { 0 });
        assert_eq!(s.st.zones.exile.len(), if present { 2 } else { 0 });
    }
}
#[test]
fn the_attack_trigger_also_counts_discarded_cards() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    sc.card(B, Hand, "Test Grove Bear");
    let mut s = Script::new(sc.build());
    for _ in 0..40 {
        match s.kind() {
            ChoiceKind::Priority if !s.st.stack.is_empty() => {
                s.pass_all();
                choose(&mut s);
                assert_eq!(draws(&s), 2);
                return;
            }
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.pick("attack", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            }),
            k => panic!("{k:?}"),
        };
    }
    panic!("no attack");
}
#[test]
fn transform_after_sacrifices_uses_the_other_faces_trigger() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &[NAME, "Forest"]);
    sc.card(A, Hand, "Test Scrap Toll");
    for p in [B, C] {
        sc.card(p, Battlefield, "Forest");
    }
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay().pass_all();
    while s.kind() == ChoiceKind::Sacrifice {
        s.respond(Response::Pick(vec![0]));
    }
    for p in [B, C] {
        assert!(s.find(p, Graveyard, "Forest").is_some());
    }
    s.cast("Test Scrap Toll")
        .target_player(C)
        .pass_all()
        .pass_all();
    assert_eq!(draws(&s), 2);
}
#[test]
fn a_paid_x_and_the_distinct_type_count_are_independent() {
    for x in [0, 1] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Forest");
        sc.cards(A, Hand, &["Test Scrap Wind", "Test Tin Fox"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Scrap Wind").x(x).pay().pass_all();
        choose(&mut s);
        assert_eq!(draws(&s), x as usize);
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).is_token)
                .count(),
            2 * x as usize
        );
    }
}
#[test]
fn reject_unknown_counts_and_unbound_or_nondiscarded_cards() {
    for card in [
        READER.replace("Remembered$CardTypes", "Remembered$CreatureTypes"),
        READER.replace("RememberDiscarded$ True | ", ""),
        READER.replace(
            "Discard | Defined$ Player | NumCards$ 1 | Mode$ TgtChoose | RememberDiscarded",
            "Mill | Defined$ You | NumCards$ 1 | RememberMilled",
        ),
        READER.replace("Remembered$CardTypes", "Remembered$CardTypes/Twice"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

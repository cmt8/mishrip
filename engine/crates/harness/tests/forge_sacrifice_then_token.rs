//! D-2804. CR 118.12, 608.2h, 614.6, 701.21, 701.36 and 716.3d.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers_with_tokens, forge_test_catalog, load_json, save_json, script::Script,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FRONT: &str = "Test Valley Lake";
const OTHER: &str = "Test Valley Mist";
const FOX: &str = "Test Valley Fox";
const DEMON: &str = "Test Valley Shadow";
const TOKEN: &str = "Test Valley Night";
const SEED: &str = "Test Valley Seed";
const BOTH: &str = "Name:Test Valley Lake\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ End of Turn | TriggerZones$ Battlefield | ValidPlayer$ You | Execute$ Fill | TriggerDescription$ Text.\n\
SVar:Fill:AB$ CopyPermanent | Cost$ Sac<1/Creature.nonDemon/non-Demon creature> | Populate$ True\n\
AlternateMode:Adventure\nOracle:Text.\n\nALTERNATE\n\n\
Name:Test Valley Mist\nManaCost:0\nTypes:Sorcery Adventure\n\
A:SP$ Sacrifice | SacValid$ Creature.nonDemon | Defined$ You | RememberSacrificed$ True | SubAbility$ Make | SpellDescription$ Text.\n\
SVar:Make:DB$ Token | TokenScript$ test_valley_night | TokenOwner$ You | ConditionDefined$ RememberedLKI | ConditionPresent$ Card | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Sacrifice a non-Demon creature. If you do, create a token.";
const TOKENS: &[(&str, &str)] = &[
    (
        "test_valley_night",
        "Name:Test Valley Night\nManaCost:no cost\nColors:black\nTypes:Creature Demon\nPT:2/3\nK:Flying\nOracle:Flying",
    ),
    (
        "test_valley_plant",
        "Name:Test Valley Plant\nManaCost:no cost\nColors:green\nTypes:Creature Plant\nPT:1/1\nOracle:",
    ),
];
const GROW: &str = "Name:Test Valley Seed\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_valley_plant | SpellDescription$ Text.\nOracle:Text.";
const LEAVE: &str = "Name:Test Valley Void\nManaCost:0\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Artifact | ReplaceWith$ Away | Description$ Text.\nSVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const LOCK: &str = "Name:Test Valley Swan\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(
            &[
                BOTH,
                GROW,
                LEAVE,
                LOCK,
                "Name:Test Valley Fox\nManaCost:0\nTypes:Artifact Creature Fox\nPT:1/1\nOracle:",
                "Name:Test Valley Shadow\nManaCost:0\nTypes:Creature Demon\nPT:1/1\nOracle:",
            ],
            TOKENS,
        ),
        2804,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.card(A, Hand, FRONT);
    sc.card(A, Battlefield, DEMON);
    sc.card(B, Battlefield, FOX);
    sc
}
fn made(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| {
            s.st.object(id).is_token && chars(&s.st, id).controller == A && s.name(id) == TOKEN
        })
        .count()
}
fn offer(s: &mut Script, id: ObjectId) {
    if s.kind() == ChoiceKind::Sacrifice {
        assert!(
            s.options()
                .iter()
                .all(|o| *o == OptionDesc::Card { card: id })
        );
        s.pick("offer", |_, o| *o == OptionDesc::Card { card: id });
    }
}
#[test]
fn impossible_sacrifice_skips_the_token_but_resolves_the_adventure() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Valley Swan");
    let mut s = Script::new(sc.build());
    s.cast_face(OTHER).pass_all();
    assert_eq!(made(&s), 0);
    assert!(s.find(A, Exile, FRONT).is_some() && s.can_cast(FRONT));
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
}
#[test]
fn redirected_sacrifices_and_tokens_both_pay() {
    for token in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Valley Void");
        let id = sc.card(
            A,
            if token { Hand } else { Battlefield },
            if token { SEED } else { FOX },
        );
        let mut s = Script::new(sc.build());
        let id = if token {
            s.cast(SEED).pass_all();
            s.find(A, Battlefield, "Test Valley Plant").unwrap()
        } else {
            id
        };
        s.cast_face(OTHER);
        let spell = s.st.stack[0].id;
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(text.contains("If you do"), "{text}");
        s.pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            offer(g, id);
            assert!(!g.st.still_there(id));
            if !token {
                assert!(g.find(A, Exile, FOX).is_some());
            }
            assert_eq!(made(g), 1);
            assert!(g.can_cast(FRONT));
        }
        assert_eq!(saved.st.state_hash(), s.st.state_hash());
    }
}
#[test]
fn later_populate_copies_a_remaining_token_after_the_second_payment() {
    let mut sc = scene();
    sc.card(A, Battlefield, FOX);
    sc.card(A, Hand, SEED);
    let mut s = Script::new(sc.build());
    let fox = s.find(A, Battlefield, FOX).unwrap();
    s.cast_face(OTHER).pass_all();
    offer(&mut s, fox);
    assert_eq!(made(&s), 1);
    s.cast(FRONT).pass_all().cast(SEED).pass_all();
    let plant = s.find(A, Battlefield, "Test Valley Plant").unwrap();
    s.pass_all().pass_all();
    s.pick("pay", |_, o| *o == OptionDesc::Accept);
    offer(&mut s, plant);
    assert!(!s.st.still_there(plant));
    if s.kind() == ChoiceKind::Populate {
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(made(&s), 2);
}
#[test]
fn unrelated_payments_and_filters_remain_blocked() {
    assert!(forge_test_blockers_with_tokens(BOTH, TOKENS).is_empty());
    for bad in [
        BOTH.replace(
            "Defined$ You | RememberSacrificed",
            "Defined$ Player | RememberSacrificed",
        ),
        BOTH.replace("ConditionPresent$ Card", "ConditionPresent$ Card.Artifact"),
        BOTH.replace(" | RememberSacrificed$ True", ""),
        BOTH.replace("SacValid$ Creature", "Amount$ 2 | SacValid$ Creature"),
    ] {
        assert!(
            !forge_test_blockers_with_tokens(&bad, TOKENS).is_empty(),
            "{bad}"
        );
    }
}

//! D-842. Entry copies and events on another player's turn. Invented scripts.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Copper Mirror";
const MIRROR: &str = "Name:Test Copper Mirror\nManaCost:0\nTypes:Artifact\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self+wasCast | Origin$ Any | Destination$ Battlefield | Execute$ Share | TriggerDescription$ Text.\n\
SVar:Share:DB$ CopyPermanent | ValidTgts$ Opponent | Defined$ Self | Controller$ TargetedPlayer\n\
T:Mode$ Drawn | ValidCard$ Card.OppOwn | ValidPlayer$ Player.Opponent+Active+controlsArtifact.namedTest Copper Mirror | TriggerZones$ Battlefield | Execute$ Learn | TriggerDescription$ Text.\n\
SVar:Learn:DB$ Draw | Defined$ You | NumCards$ 1\n\
T:Mode$ LifeGained | ValidPlayer$ Player.Opponent+Active+controlsArtifact.namedTest Copper Mirror | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
SVar:Heal:DB$ GainLife | Defined$ You | LifeAmount$ X\nSVar:X:TriggerCount$LifeAmount\n\
Oracle:When Test Copper Mirror enters, if it was cast, target opponent creates a token copy of it.";
const DRAW: &str = "Name:Test Copper Learn\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Draw two cards.";
const GAIN: &str = "Name:Test Copper Medic\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:You gain 3 life.";
const DOUBLE_LIFE: &str = "Name:Test Copper Tonic\nManaCost:1\nTypes:Artifact\nR:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ X\nSVar:X:ReplaceCount$LifeGained/Twice\nOracle:Text.";
const DOUBLE_TOKENS: &str = "Name:Test Copper Twins\nManaCost:1 G\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const BREAK: &str = "Name:Test Copper Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Copper Take\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Copper Shield\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                MIRROR,
                DRAW,
                GAIN,
                DOUBLE_LIFE,
                DOUBLE_TOKENS,
                BREAK,
                TAKE,
                SHIELD,
            ],
            &[],
        ),
        842,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
#[test]
fn creator_owns_the_tokens_and_applies_their_own_replacements_even_after_departure() {
    for double in [A, B] {
        let mut sc = scene();
        sc.card(double, Battlefield, "Test Copper Twins");
        let id = sc.card(A, Hand, NAME);
        sc.card(A, Hand, "Test Copper Break");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        for phrase in [
            "target opponent creates",
            "artifact named Test Copper Mirror",
            "draws a card during their turn",
            "gains life during their turn",
        ] {
            assert!(text.contains(phrase), "{text}");
        }
        s.cast(NAME).pass_all();
        for player in [A, B, C] {
            assert_eq!(
                s.has(|_, o| *o
                    == OptionDesc::Target {
                        target: Target::Player(player)
                    }),
                player != A
            );
        }
        s.target_player(B);
        s.cast("Test Copper Break").target(NAME).pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(tokens(g).len(), if double == B { 2 } else { 1 });
            for id in tokens(g) {
                let c = chars(&g.st, id);
                assert_eq!(c.name, NAME);
                assert_eq!((g.st.object(id).owner, c.controller), (B, B));
            }
            assert!(g.st.stack.is_empty(), "the copies were not cast");
        }
        assert_eq!(&s.events[mark..], &saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn illegal_recipient_does_not_create_a_copy() {
    let mut sc = scene();
    sc.card(A, Hand, NAME);
    sc.card(B, Hand, "Test Copper Shield");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().target_player(B);
    s.pass().cast("Test Copper Shield").pass_all().pass_all();
    assert!(tokens(&s).is_empty());
    assert!(s.st.stack.is_empty());
}
#[test]
fn the_copy_observes_each_draw_and_the_replaced_life_gain_without_a_loop() {
    let mut sc = scene();
    sc.cards(A, Hand, &[NAME, "Test Copper Medic", "Test Copper Learn"]);
    sc.card(A, Battlefield, "Test Copper Tonic");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().target_player(B).pass_all();
    assert_eq!(tokens(&s).len(), 1);
    s.cast("Test Copper Medic").pass_all();
    assert_eq!(s.st.player(A).life, 46);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!((s.st.player(B).life, s.st.player(C).life), (46, 40));
    assert!(s.st.stack.is_empty());
    s.cast("Test Copper Learn").pass_all();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    for p in [A, B, C] {
        assert_eq!(
            s.st.zones.hands[p.index()].len(),
            if p == C { 0 } else { 2 }
        );
    }
}
#[test]
fn the_event_checks_control_once_regardless_of_ownership_and_matching_count() {
    for existing in [false, true] {
        let mut sc = scene();
        sc.card(B, Battlefield, NAME);
        let loan = sc.card(C, Battlefield, NAME);
        if existing {
            sc.card(A, Battlefield, NAME);
        }
        sc.cards(
            A,
            Hand,
            &["Test Copper Take", "Test Copper Medic", "Test Copper Medic"],
        );
        sc.card(C, Hand, "Test Copper Take");
        let mut s = Script::new(sc.build());
        s.cast("Test Copper Take").target_object(loan).pass_all();
        s.cast("Test Copper Medic").pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass()
            .pass()
            .cast("Test Copper Take")
            .target_object(loan)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(B).life, 43);
        assert_eq!(s.st.player(C).life, 40);
        s.cast("Test Copper Medic").pass_all();
        assert_eq!(s.st.stack.len(), if existing { 2 } else { 0 });
    }
}
#[test]
fn other_artifacts_and_events_outside_the_active_players_turn_do_not_count() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Copper Tonic");
    sc.card(B, Battlefield, NAME);
    sc.card(C, Battlefield, NAME);
    for player in [A, B] {
        sc.cards(player, Hand, &["Test Copper Medic", "Test Copper Learn"]);
    }
    let mut s = Script::new(sc.build());
    for player in [A, B] {
        for spell in ["Test Copper Medic", "Test Copper Learn"] {
            if player == B {
                s.pass();
            }
            s.cast(spell).pass_all();
            assert!(s.st.stack.is_empty());
        }
    }
    assert_eq!(s.st.player(C).life, 40);
    assert!(s.st.zones.hands[C.index()].is_empty());
}

#[test]
fn reject_different_qualifiers_and_unsupported_creators() {
    for bad in [
        MIRROR.replace("Card.OppOwn", "Card.YouOwn"),
        MIRROR.replace(
            "controlsArtifact.namedTest Copper Mirror",
            "controlsArtifact.namedCARDNAME",
        ),
        MIRROR.replace("+Active+", "+!Active+"),
        MIRROR.replace(
            "TriggerZones$ Battlefield",
            "TriggerZones$ Battlefield | Number$ 2",
        ),
        MIRROR.replace("Controller$ TargetedPlayer", "Controller$ TriggeredPlayer"),
        MIRROR.replace("ValidTgts$ Opponent", "ValidTgts$ Creature"),
        MIRROR.replace("Defined$ Self", "Defined$ Self | TokenTapped$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

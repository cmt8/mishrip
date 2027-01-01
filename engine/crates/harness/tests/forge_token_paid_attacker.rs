//! D-2298. See docs/rules-notes/d2298-token-paid-attacker.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Mist Pilot";
const PILOT:&str="Name:Test Mist Pilot
ManaCost:1
Types:Artifact Creature Blood Fox
PT:2/3
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Bring | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Bring:AB$ ChangeZone | Cost$ Sac<2/Blood.token/Blood token> | Origin$ Hand | Destination$ Battlefield | ChangeType$ Fox | Tapped$ True | Attacking$ True | RememberChanged$ True | SubAbility$ Grant
SVar:Grant:DB$ Pump | Defined$ Remembered | KW$ Indestructible | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:You may sacrifice two Blood tokens. If you do, you may put a Fox card from your hand into play tapped and attacking. It gains indestructible until end of turn.";
const RED: &str = "Name:Test Red Gem\nManaCost:0\nTypes:Artifact Blood\nOracle:";
const SAFE: &str = "Name:Test Safe Gem\nManaCost:1\nTypes:Artifact Blood\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Description$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Mist Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/4\nOracle:";
const DEN: &str = "Name:Test Fox Den\nManaCost:1\nTypes:Kindred Enchantment Fox\nOracle:";
const CALL: &str = "Name:Test Fox Call\nManaCost:1\nTypes:Kindred Instant Fox\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const AURA: &str = "Name:Test Fox Paint\nManaCost:1\nTypes:Kindred Enchantment Aura Fox\nK:Enchant:Land\nOracle:Enchant land";
const BAN: &str = "Name:Test Empty Room\nManaCost:3\nTypes:Artifact\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Battlefield | ValidCard$ Creature.!token+!wasCast | ReplaceWith$ Out | Description$ Text.\nSVar:Out:DB$ ChangeZone | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | Hidden$ True\nOracle:Text.";

fn attack(count: usize, replace: bool) -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[PILOT, RED, SAFE, FOX, DEN, CALL, AURA, BAN], &[]),
        2298,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Island", 7);
    }
    let attacker = sc.card(A, Battlefield, NAME);
    let mut tokens = Vec::new();
    for _ in 0..count {
        let id = sc.card(A, Battlefield, "Test Red Gem");
        sc.st.objects.get_mut(&id).unwrap().is_token = true;
        tokens.push(id);
    }
    let safe = sc.card(A, Battlefield, "Test Safe Gem");
    sc.st.objects.get_mut(&safe).unwrap().is_token = true;
    let theft = sc.card(B, Battlefield, "Test Red Gem");
    sc.st.objects.get_mut(&theft).unwrap().is_token = true;
    if replace {
        sc.card(B, Battlefield, "Test Empty Room");
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Mist Fox",
            "Test Fox Den",
            "Test Fox Call",
            "Test Fox Paint",
            "Forest",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("Blood")
            && text.contains("tapped and attacking")
            && text.contains("indestructible"),
        "{text}"
    );
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    (s, tokens)
}

fn pay(replace: bool) -> Script {
    let (mut s, tokens) = attack(2, replace);
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    assert_eq!(
        s.options(),
        tokens
            .iter()
            .map(|&card| OptionDesc::Card { card })
            .collect::<Vec<_>>()
    );
    s.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert!(tokens.iter().all(|&id| !s.st.still_there(id)));
    let cards = ["Test Mist Fox", "Test Fox Den"].map(|name| OptionDesc::Card {
        card: s.find(A, Hand, name).unwrap(),
    });
    assert_eq!(s.options(), cards);
    for p in [B, C] {
        assert!(player_view(&s.st, p).decision.is_none());
    }
    s
}

#[test]
fn payment_is_optional_and_does_not_force_a_hand_entry() {
    let (s, tokens) = attack(1, false);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.still_there(tokens[0]));
    let (mut s, tokens) = attack(2, false);
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(tokens.iter().all(|&id| s.st.still_there(id)));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    let mut s = pay(false);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.zones.hands[A.index()].len(), 5);
}

#[test]
fn a_matching_kindred_permanent_enters_tapped_but_only_creatures_attack() {
    for (index, name) in [(0, "Test Mist Fox"), (1, "Test Fox Den")] {
        let mut s = pay(false);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![index]));
            let card = g.find(A, Battlefield, name).unwrap();
            if index == 0 {
                g.pick("attack another player", |_, o| {
                    *o == OptionDesc::Attack {
                        attacker: card,
                        defender: C,
                    }
                });
            }
            assert_eq!(
                g.st.combat.as_ref().unwrap().attackers.len(),
                if index == 0 { 2 } else { 1 }
            );
            assert!(g.st.object(card).tapped);
            assert!(chars(&g.st, card).has(Keyword::Indestructible));
            assert!(
                !chars(&g.st, g.find(A, Battlefield, NAME).unwrap()).has(Keyword::Indestructible)
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        for _ in 0..24 {
            if s.st.turn.active == B {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass_all(),
                ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
                other => panic!("{other:?}"),
            };
        }
        assert_eq!(s.st.turn.active, B);
        let card = s.find(A, Battlefield, name).unwrap();
        assert!(!chars(&s.st, card).has(Keyword::Indestructible));
    }
}
#[test]
fn a_replaced_move_cannot_grant_indestructible_to_a_different_permanent() {
    let mut s = pay(true);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Exile, "Test Mist Fox").is_some());
    assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .all(|&id| !chars(&s.st, id).has(Keyword::Indestructible))
    );
}

#[test]
fn reject_non_token_and_mismatched_grants() {
    assert!(
        forge_test_blockers(PILOT).is_empty(),
        "{:?}",
        forge_test_blockers(PILOT)
    );
    for bad in [
        PILOT.replace("Blood.token", "Blood"),
        PILOT.replace("Sac<2/", "Sac<1/"),
        PILOT.replace("Defined$ Remembered", "Defined$ Self"),
        PILOT.replace("Attacking$ True", "Attacking$ TriggeredDefender"),
        PILOT.replace(
            "KW$ Indestructible",
            "KW$ Indestructible | Duration$ Permanent",
        ),
        PILOT.replace(" | OptionalDecider$ You", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_end_step_counts_players_once_each_including_life_already_gained_back() {
    let source=PILOT.replace("T:Mode$ Attacks", "T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Create | TriggerDescription$ Text.
SVar:Create:DB$ Token | TokenAmount$ X | TokenScript$ test_rose
SVar:X:PlayerCountPlayers$HasPropertyLostLifeThisTurn
T:Mode$ Attacks");
    const TOKEN: &str = "Name:Test Rose\nManaCost:no cost\nTypes:Artifact Blood\nOracle:";
    const TOLL: &str = "Name:Test Rose Toll\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 2\nOracle:Text.";
    const HEAL: &str = "Name:Test Rose Bloom\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[source.as_str(), TOLL, HEAL], &[("test_rose", TOKEN)]),
        2298,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
    }
    sc.card(A, Battlefield, NAME);
    sc.cards(
        A,
        Hand,
        &[
            "Test Rose Toll",
            "Test Rose Toll",
            "Test Rose Toll",
            "Test Rose Bloom",
        ],
    );
    let mut s = Script::new(sc.build());
    for player in [A, B, B] {
        s.cast("Test Rose Toll").target_player(player).pass_all();
    }
    s.cast("Test Rose Bloom").pass_all();
    assert_eq!(s.st.player(A).life, 40);
    s.pass_all().pass_all();
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).is_token && s.name(id) == "Test Rose")
            .count(),
        2
    );
}

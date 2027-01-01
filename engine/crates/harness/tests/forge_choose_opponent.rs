//! D-374. Choosing an opponent on resolution. See docs/rules-notes/d374-opponent-resolves.md.
use card_model::{CounterKind, CounterName, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BOX: &str = "Name:Test Loan Box\nManaCost:0\nTypes:Artifact\nK:etbCounter:WISH:3\n\
 A:AB$ ChangeZone | Cost$ 1 T SubCounter<1/WISH> | Origin$ Library | Destination$ Hand | ChangeType$ Card | ChangeNum$ 1 | SubAbility$ Offer | PlayerTurn$ True | SpellDescription$ Text.\n\
 SVar:Offer:DB$ ChoosePlayer | Choices$ Player.Opponent | SubAbility$ Give\n\
 SVar:Give:DB$ GainControl | Defined$ Self | NewController$ ChosenPlayer | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearChosenPlayer$ True\nOracle:Text.";
const HOST: &str = "Name:Test Migrant\nManaCost:0\nTypes:Creature Elk\nPT:1/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Select | TriggerDescription$ Text.\n\
 SVar:Select:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | ChoiceTitle$ Choose one | SubAbility$ Give\n\
 SVar:Give:DB$ GainControl | Defined$ Self | NewController$ Player.Chosen\nOracle:Text.";
const FOLD: &str = "Name:Test Autumn Letters\nManaCost:0\nTypes:Creature Bird\nPT:1/1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Take | TriggerDescription$ Text.\n\
 SVar:Take:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card.YouCtrl | SubAbility$ Select\n\
 SVar:Select:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | SubAbility$ Other\n\
 SVar:Other:DB$ ChangeZone | Hidden$ True | Mandatory$ True | ChangeType$ Card.ChosenCtrl | SelectPrompt$ Pick one | DefinedPlayer$ ChosenPlayer | Chooser$ ChosenPlayer | ChangeNum$ 1 | Origin$ Graveyard | Destination$ Hand | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearChosenPlayer$ True\nOracle:Text.";
const SHIELD: &str = "Name:Test Opaque Shell\nManaCost:5\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Empty Chest\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Artifact | Origin$ Battlefield | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const ERASE: &str = "Name:Test Lost Letter\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";

fn scene(n: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(n),
        forge_test_catalog(&[BOX, HOST, FOLD, SHIELD, REMOVE, ERASE], &[]),
        374,
    );
    for p in 0..n {
        sc.library(PlayerId(p), "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn opponent(s: &mut Script, choice: PlayerId) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChoosePlayer, A));
    assert_eq!(s.options().len(), 2);
    assert!(!s.has(|_, o| matches!(o, OptionDesc::Player { player: A })));
    s.pick(
        "opponent",
        |_, o| matches!(o,OptionDesc::Player{player} if *player==choice),
    );
}
#[test]
fn complete_the_search_first_then_choose_an_opponent_despite_hexproof() {
    let mut sc = scene(3);
    sc.card(A, Battlefield, "Island");
    sc.card(A, Hand, "Test Loan Box");
    sc.card(C, Battlefield, "Test Opaque Shell");
    let mut s = Script::new(sc.build());
    s.cast("Test Loan Box").pass_all();
    let id = s.find(A, Battlefield, "Test Loan Box").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("opponent gains control of this artifact")
            && text.contains("only during your turn"),
        "{text}"
    );
    let kind = CounterKind::Named(CounterName::new("wish").unwrap());
    assert_eq!(s.st.object(id).counters_of(kind), 3);
    s.activate("Test Loan Box").pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert!(s.find(A, Hand, "Forest").is_some());
    assert_eq!(chars(&s.st, id).controller, A);
    s.st = load_json(&save_json(&s.st)).unwrap();
    opponent(&mut s, C);
    assert_eq!(chars(&s.st, id).controller, C);
    assert_eq!(s.st.object(id).owner, A);
    assert_eq!(s.st.object(id).counters_of(kind), 2);
    assert!(s.st.object(id).tapped);
    s.st = load_json(&save_json(&s.st)).unwrap();
    for _ in 0..60 {
        if s.st.turn.active == B {
            break;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    assert_eq!(chars(&s.st, id).controller, C);
}
#[test]
fn entry_trigger_gives_control_to_the_only_opponent() {
    let mut sc = scene(2);
    sc.card(A, Hand, "Test Migrant");
    let mut s = Script::new(sc.build());
    s.cast("Test Migrant").pass_all().pass_all();
    let host = s.find(A, Battlefield, "Test Migrant").unwrap();
    assert_eq!(chars(&s.st, host).controller, B);
    assert_eq!(s.st.object(host).owner, A);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn a_departed_source_does_not_prevent_the_search_or_change_control_in_exile() {
    let mut sc = scene(2);
    sc.card(A, Battlefield, "Island");
    sc.card(A, Hand, "Test Loan Box");
    sc.card(B, Hand, "Test Empty Chest");
    let mut s = Script::new(sc.build());
    s.cast("Test Loan Box").pass_all();
    let id = s.find(A, Battlefield, "Test Loan Box").unwrap();
    s.activate("Test Loan Box")
        .pay()
        .pass()
        .cast("Test Empty Chest")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Hand, "Forest").is_some());
    let new = s.find(A, Exile, "Test Loan Box").unwrap();
    assert_ne!(id, new);
    assert_eq!(chars(&s.st, new).controller, A);
}
#[test]
fn the_opponent_makes_the_second_choice_even_if_their_graveyard_is_empty() {
    for choice in [B, C] {
        let mut sc = scene(3);
        sc.card(A, Hand, "Test Autumn Letters");
        let card = sc.card(A, Graveyard, "Island");
        let b = sc.card(B, Graveyard, "Swamp");
        sc.card(B, Graveyard, "Mountain");
        let mut s = Script::new(sc.build());
        s.cast("Test Autumn Letters")
            .pass_all()
            .target_object(card)
            .pass_all();
        assert!(s.find(A, Hand, "Island").is_some());
        opponent(&mut s, choice);
        if choice == B {
            assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, B));
            assert_eq!(s.options().len(), 2);
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.pick(
                "retrieve",
                |_, o| matches!(o,OptionDesc::Card{card} if *card==b),
            );
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.find(B, Hand, "Swamp").is_some(), choice == B);
        assert!(s.find(B, Graveyard, "Mountain").is_some());
    }
}
#[test]
fn losing_the_only_target_stops_the_entire_instruction() {
    let mut sc = scene(3);
    sc.card(A, Hand, "Test Autumn Letters");
    let card = sc.card(A, Graveyard, "Island");
    sc.card(B, Hand, "Test Lost Letter");
    sc.card(B, Graveyard, "Swamp");
    let mut s = Script::new(sc.build());
    s.cast("Test Autumn Letters")
        .pass_all()
        .target_object(card)
        .pass()
        .cast("Test Lost Letter")
        .target_object(card)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Exile, "Island").is_some());
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_other_players_optional_moves_and_unsupported_continuations() {
    assert!(
        forge_test_blockers(BOX).is_empty(),
        "{:?}",
        forge_test_blockers(BOX)
    );
    for (src, from, to) in [
        (BOX, "Choices$ Player.Opponent", "Choices$ Player"),
        (BOX, "ClearChosenPlayer$ True", "ClearChosenPlayer$ False"),
        (BOX, "Defined$ Self", "Defined$ Targeted"),
        (
            BOX,
            "NewController$ ChosenPlayer",
            "NewController$ ChosenPlayer | LoseControl$ EOT",
        ),
        (HOST, "Defined$ You", "Defined$ Targeted"),
        (FOLD, "Mandatory$ True", "Mandatory$ False"),
        (FOLD, "Chooser$ ChosenPlayer", "Chooser$ You"),
        (FOLD, "ChangeNum$ 1", "ChangeNum$ 2"),
    ] {
        assert!(
            !forge_test_blockers(&src.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}

// D-2628. CR 601.2c, 602.2b, 608.2b–d, 613.1b.
const TRADE:&str="Name:Test Pewter Broker
ManaCost:1
Types:Creature Human
PT:2/3
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Mint | CheckSVar$ Their | SVarCompare$ GTMine
SVar:Mint:DB$ Token | TokenScript$ test_new_coin
SVar:Mine:Count$Valid Land.YouCtrl
SVar:Their:PlayerCountOpponents$HighestValid Land.YouCtrl
A:AB$ ChoosePlayer | Cost$ W | Choices$ Player.Other | ChoiceTitle$ Seat | SubAbility$ Transfer
SVar:Transfer:DB$ GainControl | NewController$ Player.Chosen | ValidTgts$ Treasure.YouCtrl | SubAbility$ Read
SVar:Read:DB$ Draw
Oracle:Choose another player. That player gains control of target Treasure you control. Draw one card.";
const BROKER: &str = "Test Pewter Broker";
const COIN: &str = "Name:Treasure Token\nManaCost:no cost\nTypes:Artifact Treasure\nOracle:";
const GIFT:&str="Name:Test Pewter Exchange
ManaCost:0
Types:Sorcery
A:SP$ Pump | ValidTgts$ Artifact.YouCtrl,Creature.YouCtrl | SubAbility$ Read
SVar:Read:DB$ Draw | NumCards$ Value | SubAbility$ Pick
SVar:Pick:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | ChoiceTitle$ Seat | SubAbility$ Donate
SVar:Donate:DB$ GainControl | Defined$ Targeted | NewController$ Player.Chosen
SVar:Value:Targeted$CardManaCost
Oracle:Draw cards equal to the mana value of target artifact or creature you control. An opponent gains control of it.";
const EXCHANGE: &str = "Test Pewter Exchange";
const PEARL: &str = "Name:Test Pearl Hoard\nManaCost:3\nTypes:Artifact Treasure\nOracle:";
const HOARD: &str = "Test Pearl Hoard";
const STEAL: &str = "Name:Test Pearl Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact\nOracle:Text.";
const BOUNCE: &str = "Name:Test Bank Run\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Land | Origin$ Battlefield | Destination$ Hand\nOracle:Text.";
fn trade() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(
            &[TRADE, GIFT, PEARL, STEAL, BOUNCE, SHIELD, REMOVE],
            &[("test_new_coin", COIN)],
        ),
        2628,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, BROKER);
    sc.card(A, Battlefield, "Plains");
    sc.card(C, Battlefield, "Test Opaque Shell");
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn target_now_and_donate_to_a_hexproof_player_on_resolution_before_drawing() {
    let mut sc = trade();
    let id = sc.card(A, Battlefield, HOARD);
    let other = sc.card(B, Battlefield, HOARD);
    let mut s = Script::new(sc.build());
    let broker = s.find(A, Battlefield, BROKER).unwrap();
    let text = rules_text(s.st.card_def(broker)).join(" ");
    assert!(
        text.contains("target Treasure you control") && text.contains("another player"),
        "{text}"
    );
    s.activate(BROKER);
    for illegal in [broker, other] {
        assert!(!s.has(|_,o|matches!(o,OptionDesc::Target{target:engine_core::stack::Target::Object(x)} if *x==illegal)));
    }
    s.target_object(id).pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert!(s.st.zones.hands[A.index()].is_empty());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        opponent(g, C);
        assert_eq!(chars(&g.st, id).controller, C);
        assert_eq!(g.st.object(id).owner, A);
        assert_eq!(g.st.zones.hands[A.index()].len(), 1);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn draw_the_targets_mana_value_before_deciding_who_gets_it() {
    for (name, amount) in [(HOARD, 3), (BROKER, 1)] {
        let mut sc = trade();
        sc.card(A, Battlefield, HOARD);
        let gift = sc.card(A, Hand, EXCHANGE);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(gift)).join(" ");
        assert!(
            text.contains("mana value of target artifact or creature you control")
                && text.contains("gains control of that permanent"),
            "{text}"
        );
        let id = s.find(A, Battlefield, name).unwrap();
        s.cast(EXCHANGE).target_object(id).pass_all();
        assert_eq!(s.st.zones.hands[A.index()].len(), amount);
        assert_eq!(chars(&s.st, id).controller, A);
        opponent(&mut s, B);
        assert_eq!(chars(&s.st, id).controller, B);
    }
}
#[test]
fn a_departed_or_stolen_target_prevents_the_draw_and_the_choice() {
    for gift in [true, false] {
        for response in ["Test Pearl Theft", "Test Empty Chest"] {
            let mut sc = trade();
            let id = sc.card(A, Battlefield, HOARD);
            sc.card(B, Hand, response);
            if gift {
                sc.card(A, Hand, EXCHANGE);
            }
            let mut s = Script::new(sc.build());
            if gift {
                s.cast(EXCHANGE).target_object(id);
            } else {
                s.activate(BROKER).target_object(id).pay();
            }
            s.pass()
                .cast(response)
                .target_object(id)
                .pass_all()
                .pass_all();
            assert!(s.st.zones.hands[A.index()].is_empty());
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.st.stack.is_empty());
        }
    }
}
#[test]
fn the_highest_opposing_land_count_is_checked_twice_without_combining_players() {
    for (cities, bounce) in [(1, false), (2, false), (2, true)] {
        let mut sc = trade();
        sc.turn(C, Step::End);
        sc.card(B, Battlefield, "Island");
        let land = sc.cards(C, Battlefield, &vec!["Swamp"; cities])[0];
        sc.card(A, Hand, "Test Bank Run");
        let mut s = Script::new(sc.build());
        for _ in 0..12 {
            if s.st.turn.active == A && s.st.turn.step == Step::Upkeep {
                break;
            }
            s.pass();
        }
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert_eq!(s.st.stack.len(), usize::from(cities > 1));
        if bounce {
            s.cast("Test Bank Run").target_object(land).pass_all();
        }
        if cities > 1 {
            s.pass_all();
        }
        let coins =
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).is_token)
                .count();
        assert_eq!(coins, usize::from(cities > 1 && !bounce));
    }
}
#[test]
fn closed_control_choices_reject_other_recipients_timing_and_payoffs() {
    let broker = TRADE
        .lines()
        .filter(|l| !l.starts_with("T:") && !l.starts_with("SVar:Mint"))
        .collect::<Vec<_>>()
        .join("\n")
        .replace("Treasure.YouCtrl", "Artifact.YouCtrl");
    assert!(forge_test_blockers(&broker).is_empty());
    assert!(forge_test_blockers(GIFT).is_empty());
    for bad in [
        broker.replace("Player.Other", "Player"),
        broker.replace("Player.Chosen", "You"),
        broker.replace("ValidTgts$ Artifact.YouCtrl", "ValidTgts$ Artifact.OppCtrl"),
        broker.replace("DB$ Draw", "DB$ Draw | Defined$ ChosenPlayer"),
        broker.replace(
            "NewController$ Player.Chosen",
            "NewController$ Player.Chosen | LoseControl$ EOT",
        ),
        GIFT.replace("Targeted$CardManaCost", "Targeted$CardPower"),
        GIFT.replace("Defined$ Targeted", "Defined$ Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
